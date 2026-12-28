# tests/vectors/jobs-remove.ps1: native/vectors/jobs-remove.json - what
# Remove-ChatqJob (src/commands.ps1) does to the files of a job it is given:
# the job found again by its id (Get-ChatqJobsById), the twin refusal, the
# running refusal, the job file in its 3 tries, then the prompt, data/logs/
# <id>.jsonl, data/run-settings/<id>.json and the job's folder, and the line
# in jobs.log (Write-ChatqJobLog). Rust: chatq-core's jobstore::remove_job,
# read by native/crates/chatq-core/tests/jobs_remove_vectors.rs.
#
# An input is a call: the data/ it starts with - files {path, text,
# readOnly}, a path under data/ with "/" between its names (the folders on
# the way are made), written as UTF-8; dirs, empty folders (made first);
# hold, paths of files the call finds open in another process with no
# sharing, for the whole call: a held job file stays through its 3 tries
# (and 300 ms) - then job, the copy the caller holds {id, seq, state, title,
# promptFile}, a key it does not have being no property, and by (-By; none
# given, the default 'chatqrm'). The clock is input.now, in Korea Standard
# Time, for jobs.log's stamps.
#
# The answer is {removed, left, log}. removed is Remove-ChatqJob's bool.
# left is everything in data/ afterwards but jobs.log, as paths from data/,
# a folder with a "/" after it, sorted ordinally. log is jobs.log's lines
# with the stamp (a time and two spaces) cut off, none where no line was
# written.
#
# "<data>" in a file's text is the case's data/ folder, "/" between its names,
# so a job's path can name a transcript of the case. marks, where a marker is
# left, is each auto/*.json as it reads, by its name.
#
# What the vector leaves out: a job read from a file by a caller whose copy
# names that file (the Rust caller has no such copy, and takes <id>.json).

function New-NvJobsRemoveFile([string]$Path, [string]$Text, [switch]$ReadOnly) {
    $f = [ordered]@{ path = $Path; text = $Text }
    if ($ReadOnly) { $f['readOnly'] = $true }
    return $f
}

function New-NvJobsRemoveJobData {
    # a job as the file and the caller's copy hold it; $PromptFile '<none>'
    # leaves the key out, '<null>' makes it null
    param([string]$Id, [string]$State = 'done', $Seq = 4, [string]$Title = 'Fix the build', [string]$PromptFile = '#4 Fix the build.md')
    $j = [ordered]@{ id = $Id; seq = $Seq; state = $State; title = $Title }
    if ($PromptFile -eq '<null>') { $j['promptFile'] = $null }
    elseif ($PromptFile -ne '<none>') { $j['promptFile'] = $PromptFile }
    return $j
}

function New-NvJobsRemoveJobFile([string]$Name, $Data, [switch]$ReadOnly) {
    return (New-NvJobsRemoveFile "queue/$Name" (ConvertTo-NvJson $Data -Compress) -ReadOnly:$ReadOnly)
}

function Get-NvJobsRemoveStock {
    # the files of a job that has everything; a switch leaves one kind out
    param([string]$Id = '20261019-203015-0c0c', [string]$State = 'done', [string]$PromptFile = '#4 Fix the build.md',
        [switch]$NoJob, [switch]$NoPrompt, [switch]$NoLog, [switch]$NoSettings, [switch]$NoAttach)
    $out = @()
    if (-not $NoJob) { $out += , (New-NvJobsRemoveJobFile "$Id.json" (New-NvJobsRemoveJobData -Id $Id -State $State -PromptFile $PromptFile)) }
    if (-not $NoPrompt -and $PromptFile -notin '<none>', '<null>', '') { $out += , (New-NvJobsRemoveFile "queue/$PromptFile" 'Fix it.') }
    if (-not $NoLog) { $out += , (New-NvJobsRemoveFile "logs/$Id.jsonl" '{"type":"result"}') }
    if (-not $NoSettings) { $out += , (New-NvJobsRemoveFile "run-settings/$Id.json" '{"model":"x"}') }
    if (-not $NoAttach) {
        $out += , (New-NvJobsRemoveFile "queue/$Id/shot.png" 'png')
        $out += , (New-NvJobsRemoveFile "queue/$Id/notes/b.txt" 'b')
    }
    return $out
}

function New-NvJobsRemoveCut {
    # a waiting job of a chat, and the chat: its last record a limit, a 529,
    # or (none) an answer of Claude's
    param([string]$Id, [string]$Last = 'limit', [hashtable]$Set = @{}, [switch]$NoUuid)
    $j = New-NvJobsRemoveJobData -Id $Id -State 'queued'
    $j['provider'] = 'claude'; $j['kind'] = 'prompt'; $j['retryAs'] = 'continue'; $j['sessionId'] = 'aaaa-1'; $j['path'] = '<data>/chat.jsonl'
    foreach ($k in $Set.Keys) { $j[$k] = $Set[$k] }
    $u = if ($NoUuid) { '' } else { '"uuid":"u-1",' }
    $head = '{"type":"assistant",' + $u + '"timestamp":"2026-10-19T20:00:00.000Z","cwd":"C:\\w",'
    $body = switch ($Last) {
        'limit' { '"error":"rate_limit","quotaLimits":{"resetsAt":1792454400},"message":{"role":"assistant","content":[{"type":"text","text":"limit"}]}}' }
        '529' { '"isApiErrorMessage":true,"apiErrorStatus":529,"message":{"role":"assistant","content":[{"type":"text","text":"API Error: 529 overloaded"}]}}' }
        default { '"message":{"role":"assistant","content":[{"type":"text","text":"Done."}]}}' }
    }
    return @((New-NvJobsRemoveJobFile "$Id.json" $j), (New-NvJobsRemoveFile 'chat.jsonl' ($head + $body + "`n")))
}

function New-NvJobsRemoveCase {
    param([Parameter(Mandatory)][string]$Name, $Files = @(), $Dirs, $Hold, $Job, $By)
    $in = [ordered]@{ now = '2026-10-19T20:30:15.2500000Z'; files = @($Files) }
    if ($PSBoundParameters.ContainsKey('Dirs')) { $in['dirs'] = @($Dirs) }
    if ($PSBoundParameters.ContainsKey('Hold')) { $in['hold'] = @($Hold) }
    $in['job'] = $Job
    if ($PSBoundParameters.ContainsKey('By')) { $in['by'] = [string]$By }
    return [ordered]@{ name = $Name; input = $in }
}

Register-NvVector -Name 'jobs-remove' -About 'Remove-ChatqJob (src/commands.ps1) over a data/ folder: the job found again by its id (Get-ChatqJobsById), the twin and running refusals, the job file in 3 tries 100 ms apart, then its prompt, data/logs/<id>.jsonl, data/run-settings/<id>.json (files only) and its folder, and the jobs.log line. input: now, files {path under data/, text, readOnly}, dirs, hold (paths held open with no sharing for the call), job (the caller''s copy {id, seq, state, title, promptFile}) and by. expect: {removed: the bool; left: every path left in data/ but jobs.log, a folder with a slash after it, sorted ordinally; log: jobs.log''s lines, the stamp cut off}. Rust: jobstore::remove_job' -Cases {
    $id = '20261019-203015-0c0c'
    $id2 = '20261019-203016-0c0d'
    $me = New-NvJobsRemoveJobData -Id $id
    $hangul = -join @([char]0xD55C, [char]0xAE00)

    # the state of the job: only its words differ
    foreach ($s in 'queued', 'done', 'failed', 'needs-input', 'skipped', 'cancelling') {
        New-NvJobsRemoveCase "a $s job with everything it has" -Files (Get-NvJobsRemoveStock -State $s) -Job (New-NvJobsRemoveJobData -Id $id -State $s)
    }
    New-NvJobsRemoveCase 'a running job is refused' -Files (Get-NvJobsRemoveStock -State 'running') -Job (New-NvJobsRemoveJobData -Id $id -State 'running')
    New-NvJobsRemoveCase 'a running job in another case is refused' -Files (Get-NvJobsRemoveStock -State 'Running') -Job (New-NvJobsRemoveJobData -Id $id -State 'Running')
    New-NvJobsRemoveCase 'the file says running, the caller says queued' -Files (Get-NvJobsRemoveStock -State 'running') -Job (New-NvJobsRemoveJobData -Id $id -State 'queued')
    New-NvJobsRemoveCase 'the file says queued, the caller says running' -Files (Get-NvJobsRemoveStock -State 'queued') -Job (New-NvJobsRemoveJobData -Id $id -State 'running')
    New-NvJobsRemoveCase 'the file says done, the caller says queued' -Files (Get-NvJobsRemoveStock -State 'done') -Job (New-NvJobsRemoveJobData -Id $id -State 'queued')

    # what the job has, and what it has not
    New-NvJobsRemoveCase 'a job file alone' -Files (Get-NvJobsRemoveStock -NoPrompt -NoLog -NoSettings -NoAttach) -Job $me
    New-NvJobsRemoveCase 'no prompt file' -Files (Get-NvJobsRemoveStock -NoPrompt) -Job $me
    New-NvJobsRemoveCase 'no log' -Files (Get-NvJobsRemoveStock -NoLog) -Job $me
    New-NvJobsRemoveCase 'no run settings' -Files (Get-NvJobsRemoveStock -NoSettings) -Job $me
    New-NvJobsRemoveCase 'no folder' -Files (Get-NvJobsRemoveStock -NoAttach) -Job $me
    New-NvJobsRemoveCase 'an empty folder' -Files (Get-NvJobsRemoveStock -NoAttach) -Dirs @("queue/$id") -Job $me
    New-NvJobsRemoveCase 'other jobs'' files are left' -Job $me -Files (@(Get-NvJobsRemoveStock) + @(Get-NvJobsRemoveStock -Id $id2 -PromptFile '#5 Another.md') + @(
            (New-NvJobsRemoveFile 'queue/#9 orphan.md' 'x'), (New-NvJobsRemoveFile 'logs/jobs.log.1' 'old'), (New-NvJobsRemoveFile 'logs/watcher.log' 'w'),
            (New-NvJobsRemoveFile 'config.json' '{}')))

    # the prompt: a file only
    New-NvJobsRemoveCase 'a job naming no prompt file' -Files (@(Get-NvJobsRemoveStock -PromptFile '<none>') + @((New-NvJobsRemoveFile 'queue/#9 orphan.md' 'x'))) `
        -Job (New-NvJobsRemoveJobData -Id $id -PromptFile '<none>')
    New-NvJobsRemoveCase 'a job whose prompt file is null' -Files (@(Get-NvJobsRemoveStock -PromptFile '<null>') + @((New-NvJobsRemoveFile 'queue/#9 orphan.md' 'x'))) `
        -Job (New-NvJobsRemoveJobData -Id $id -PromptFile '<null>')
    New-NvJobsRemoveCase 'a job whose prompt file is empty' -Files (@(Get-NvJobsRemoveStock -PromptFile '') + @((New-NvJobsRemoveFile 'queue/#9 orphan.md' 'x'))) `
        -Job (New-NvJobsRemoveJobData -Id $id -PromptFile '')
    New-NvJobsRemoveCase 'a prompt file that is a folder' -Files (@(Get-NvJobsRemoveStock -PromptFile 'notes' -NoPrompt) + @((New-NvJobsRemoveFile 'queue/notes/keep.txt' 'x'))) `
        -Job (New-NvJobsRemoveJobData -Id $id -PromptFile 'notes')
    New-NvJobsRemoveCase 'a log and run settings that are folders' -Job $me -Files (Get-NvJobsRemoveStock -NoLog -NoSettings) -Dirs @("logs/$id.jsonl", "run-settings/$id.json")
    New-NvJobsRemoveCase 'the prompt file, the caller''s copy names another' -Files (Get-NvJobsRemoveStock) -Job (New-NvJobsRemoveJobData -Id $id -PromptFile '#7 Not it.md')
    New-NvJobsRemoveCase 'a prompt file with a Korean name' -Files (Get-NvJobsRemoveStock -PromptFile "#4 $hangul.md") -Job (New-NvJobsRemoveJobData -Id $id -PromptFile "#4 $hangul.md" -Title "$hangul title")
    New-NvJobsRemoveCase 'a folder that is a file' -Files (@(Get-NvJobsRemoveStock -NoAttach) + @((New-NvJobsRemoveFile "queue/$id" 'not a folder'))) -Job $me

    # read-only files go too (Remove-Item -Force)
    New-NvJobsRemoveCase 'read-only files' -Job $me -Files @(
        (New-NvJobsRemoveJobFile "$id.json" $me -ReadOnly),
        (New-NvJobsRemoveFile 'queue/#4 Fix the build.md' 'Fix it.' -ReadOnly),
        (New-NvJobsRemoveFile "logs/$id.jsonl" 'x' -ReadOnly),
        (New-NvJobsRemoveFile "run-settings/$id.json" 'x' -ReadOnly),
        (New-NvJobsRemoveFile "queue/$id/shot.png" 'png' -ReadOnly),
        (New-NvJobsRemoveFile "queue/$id/notes/b.txt" 'b' -ReadOnly))

    # twins: an id two job files hold is no one job
    $copy = New-NvJobsRemoveJobFile 'copy of the job.json' $me
    New-NvJobsRemoveCase 'two job files hold the id' -Files (@(Get-NvJobsRemoveStock) + @($copy)) -Job (New-NvJobsRemoveJobData -Id $id -Seq 7 -Title 'The caller''s title')
    New-NvJobsRemoveCase 'two job files hold the id, one running' -Files (@(Get-NvJobsRemoveStock -State 'running') + @($copy)) -Job $me
    New-NvJobsRemoveCase 'three job files hold the id' -Files (@(Get-NvJobsRemoveStock) + @($copy, (New-NvJobsRemoveJobFile 'another copy.json' $me))) -Job $me
    New-NvJobsRemoveCase 'two job files hold the id in two cases' -Files (@(Get-NvJobsRemoveStock) + @((New-NvJobsRemoveJobFile 'upper.json' (New-NvJobsRemoveJobData -Id $id.ToUpper())))) -Job $me
    New-NvJobsRemoveCase 'two job files, the caller''s copy is gone from both' -Files @($copy, (New-NvJobsRemoveJobFile 'other copy.json' $me)) -Job $me
    New-NvJobsRemoveCase 'another job with a like id is no twin' -Files (@(Get-NvJobsRemoveStock) + @((New-NvJobsRemoveJobFile "$id-2.json" (New-NvJobsRemoveJobData -Id "$id-2")))) -Job $me
    New-NvJobsRemoveCase 'a twin with a Korean title' -Files (@(Get-NvJobsRemoveStock) + @($copy)) -Job (New-NvJobsRemoveJobData -Id $id -Seq '12' -Title "$hangul`n2")

    # the job's own file, whatever it is named
    New-NvJobsRemoveCase 'a job file named otherwise' -Files (@(Get-NvJobsRemoveStock -NoJob) + @((New-NvJobsRemoveJobFile 'misnamed.json' $me))) -Job $me
    New-NvJobsRemoveCase 'the id''s own name holds another job' -Files (@(Get-NvJobsRemoveStock -NoJob) + @(
            (New-NvJobsRemoveJobFile "$id.json" (New-NvJobsRemoveJobData -Id $id2 -Title 'the other')), (New-NvJobsRemoveJobFile 'mine.json' $me))) -Job $me
    New-NvJobsRemoveCase 'a job file that is a list of one job' -Files (@(Get-NvJobsRemoveStock -NoJob) + @((New-NvJobsRemoveFile "queue/$id.json" ('[' + (ConvertTo-NvJson $me -Compress) + ']')))) -Job $me
    New-NvJobsRemoveCase 'a job file that is a list of two jobs' -Files (@(Get-NvJobsRemoveStock -NoJob) + @(
            (New-NvJobsRemoveFile 'queue/list.json' ('[' + (ConvertTo-NvJson $me -Compress) + ',' + (ConvertTo-NvJson (New-NvJobsRemoveJobData -Id $id2) -Compress) + ']')))) -Job $me
    New-NvJobsRemoveCase 'a file that is no job in the queue' -Files (@(Get-NvJobsRemoveStock) + @((New-NvJobsRemoveFile 'queue/broken.json' '{"id":"x"'), (New-NvJobsRemoveFile 'queue/note.txt' 'x'))) -Job $me

    # a job the queue no longer holds
    New-NvJobsRemoveCase 'a job gone from the queue, its files left' -Files (Get-NvJobsRemoveStock -NoJob) -Job $me
    New-NvJobsRemoveCase 'a job gone from the queue, nothing left' -Files @() -Job $me
    New-NvJobsRemoveCase 'a job gone from the queue, the caller says running' -Files (Get-NvJobsRemoveStock -NoJob) -Job (New-NvJobsRemoveJobData -Id $id -State 'running')

    # who removed it
    New-NvJobsRemoveCase 'removed by the chip' -Files (Get-NvJobsRemoveStock -State 'queued') -Job (New-NvJobsRemoveJobData -Id $id -State 'queued') -By 'chip'
    New-NvJobsRemoveCase 'removed by the console' -Files (Get-NvJobsRemoveStock) -Job $me -By 'the console'
    New-NvJobsRemoveCase 'removed by nobody named' -Files (Get-NvJobsRemoveStock) -Job $me -By ''
    New-NvJobsRemoveCase 'a seq that is a string, a Korean title' -Files (@(Get-NvJobsRemoveStock -NoJob) + @((New-NvJobsRemoveJobFile "$id.json" (New-NvJobsRemoveJobData -Id $id -Seq '12' -Title "$hangul $([char]0xB7) title")))) -Job $me -By 'chip'

    # a waiting continue: its cut-off is marked, so auto-continue does not
    # queue it again
    $wait = New-NvJobsRemoveJobData -Id $id -State 'queued'
    New-NvJobsRemoveCase 'a prompt a run left at the limit' -Files (New-NvJobsRemoveCut $id) -Job $wait -By 'the console'
    New-NvJobsRemoveCase 'a prompt a run left at a 529' -Files (New-NvJobsRemoveCut $id -Last '529') -Job $wait
    New-NvJobsRemoveCase 'a continue you queued' -Files (New-NvJobsRemoveCut $id -Set @{ kind = 'continue'; retryAs = $null }) -Job $wait
    New-NvJobsRemoveCase 'a limit record with no uuid' -Files (New-NvJobsRemoveCut $id -NoUuid) -Job $wait
    New-NvJobsRemoveCase 'a continue whose cut-off is marked already' -Files (@(New-NvJobsRemoveCut $id) + @((New-NvJobsRemoveFile 'auto/aaaa-1_u-1.json' '{"answer":"continue","source":"overlay"}'))) -Job $wait
    New-NvJobsRemoveCase 'a prompt never sent marks nothing' -Files (New-NvJobsRemoveCut $id -Set @{ retryAs = $null }) -Job $wait
    New-NvJobsRemoveCase 'a chat that went on marks nothing' -Files (New-NvJobsRemoveCut $id -Last 'none') -Job $wait
    New-NvJobsRemoveCase 'a done continue marks nothing' -Files (New-NvJobsRemoveCut $id -Set @{ state = 'done' }) -Job $wait
    New-NvJobsRemoveCase 'another provider''s continue marks nothing' -Files (New-NvJobsRemoveCut $id -Set @{ provider = 'codex' }) -Job $wait
    New-NvJobsRemoveCase 'a chat that is gone marks nothing' -Files @(@(New-NvJobsRemoveCut $id)[0]) -Job $wait
    New-NvJobsRemoveCase 'a continue held open leaves no mark' -Files (New-NvJobsRemoveCut $id) -Hold @("queue/$id.json") -Job $wait

    # a file another process holds open: waited out, then let be
    New-NvJobsRemoveCase 'the job file is held open' -Files (Get-NvJobsRemoveStock) -Hold @("queue/$id.json") -Job $me -By 'chip'
    New-NvJobsRemoveCase 'the job file is held open, the job queued' -Files (Get-NvJobsRemoveStock -State 'queued') -Hold @("queue/$id.json") -Job (New-NvJobsRemoveJobData -Id $id -State 'queued')
    New-NvJobsRemoveCase 'the prompt file is held open' -Files (Get-NvJobsRemoveStock) -Hold @('queue/#4 Fix the build.md') -Job $me
    New-NvJobsRemoveCase 'the log is held open' -Files (Get-NvJobsRemoveStock) -Hold @("logs/$id.jsonl") -Job $me
    New-NvJobsRemoveCase 'the run settings are held open' -Files (Get-NvJobsRemoveStock) -Hold @("run-settings/$id.json") -Job $me
    New-NvJobsRemoveCase 'a file in the job''s folder is held open' -Files (Get-NvJobsRemoveStock) -Hold @("queue/$id/shot.png") -Job $me
    New-NvJobsRemoveCase 'a file in the job''s folder is held open, a deeper one is not' -Files (Get-NvJobsRemoveStock) -Hold @("queue/$id/notes/b.txt") -Job $me
    New-NvJobsRemoveCase 'a twin''s file is held open' -Files (@(Get-NvJobsRemoveStock) + @($copy)) -Hold @('queue/copy of the job.json') -Job $me
} -Expect {
    param($In, $Name)
    $d = Enter-NvData $Name
    $sep = [IO.Path]::DirectorySeparatorChar
    foreach ($x in @($In.dirs)) { if ($x) { $null = New-Item -ItemType Directory -Path (Join-Path $d ([string]$x).Replace('/', $sep)) -Force } }
    foreach ($f in @($In.files)) {
        $fp = Join-Path $d ([string]$f.path).Replace('/', $sep)
        $null = New-Item -ItemType Directory -Path (Split-Path $fp -Parent) -Force
        [IO.File]::WriteAllBytes($fp, [byte[]]$script:NvUtf8.GetBytes(([string]$f.text).Replace('<data>', $d.Replace('\', '/'))))
        if ($f.readOnly) { [IO.File]::SetAttributes($fp, [IO.FileAttributes]::ReadOnly) }
    }
    $held = @()
    $call = @{ Job = $In.job }
    if (Get-NvHas $In 'by') { $call['By'] = [string]$In.by }
    try {
        foreach ($h in @($In.hold)) { if ($h) { $held += [System.IO.File]::Open((Join-Path $d ([string]$h).Replace('/', $sep)), 'Open', 'Read', 'None') } }
        $removed = Use-NvClock ([string]$In.now) { @(Remove-ChatqJob @call)[-1] }
    }
    finally { foreach ($h in $held) { $h.Dispose() } }

    $names = [string[]]@(Get-ChildItem -LiteralPath $d -Recurse -Force -EA SilentlyContinue | ForEach-Object {
            $rel = $_.FullName.Substring($d.Length + 1).Replace($sep, '/')
            if ($rel -ne 'logs/jobs.log') { if ($_.PSIsContainer) { $rel + '/' } else { $rel } }
        })
    [Array]::Sort($names, [StringComparer]::Ordinal)
    $res = [ordered]@{ removed = [bool]$removed; left = @($names); log = @() }
    $marks = [ordered]@{}
    foreach ($n in $names) {
        if ($n -notlike 'auto/*.json') { continue }
        $m = [IO.File]::ReadAllText((Join-Path $d $n.Replace('/', $sep)), $script:NvUtf8) | ConvertFrom-Json
        # pwsh reads a stamp as a DateTime: back to the text it was
        foreach ($q in @($m.PSObject.Properties)) { if ($q.Value -is [datetime]) { $q.Value = $q.Value.ToUniversalTime().ToString('o') } }
        $marks[$n] = $m
    }
    if ($marks.Count) { $res['marks'] = $marks }
    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
    if (Test-Path -LiteralPath $lp) {
        $parts = [IO.File]::ReadAllText($lp, $script:NvUtf8).Split("`n")
        if ($parts[$parts.Count - 1] -eq '') { $parts = $parts[0..($parts.Count - 2)] }
        $res.log = @(foreach ($line in $parts) { [regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') })
    }
    return $res
}
