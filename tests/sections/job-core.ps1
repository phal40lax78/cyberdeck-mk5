# tests/sections/job-core.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'the job core'
# what chatq writes is what it always wrote, plus sendNow, the Codex
# chat's effort (effortAtQueue) and its unknown sandbox word at the end
$jc = New-TestJob 'card redesign' 'field order'
$fields = ($jc.PSObject.Properties | ForEach-Object Name) -join ','
$want = 'v,id,seq,provider,sessionId,title,group,path,cwd,home,chatWhen,typed,rule,score,runnerUp,kind,promptFile,mode,modeAtQueue,model,runModel,first,sandbox,network,notBefore,state,attempts,retryAs,autoContinue,auto,cutUuid,deferUntil,deferWhy,deferredSince,busyAlerted,createdAt,startedAt,endedAt,runnerPid,result,history,sendNow,effortAtQueue,sandboxUnknown'
Check 'a job made by chatq has the fields it always had, in order, then sendNow, effortAtQueue and sandboxUnknown' ($fields -eq $want -and $jc.sendNow -eq $false -and $null -eq $jc.effortAtQueue -and $null -eq $jc.sandboxUnknown) $fields
$null = Remove-ChatqJob $jc 'test'
$rowCard = Get-ChatqRowById $idCard
$rowUpper = Get-ChatqRowById $idCard.ToUpperInvariant()
Check 'a row by its id - exact, any case, nothing fuzzy' ($rowCard.Id -eq $idCard -and $rowUpper.Id -eq $idCard -and -not (Get-ChatqRowById 'facade') -and -not (Get-ChatqRowById $idCard.Substring(0, 8))) "$($rowCard.Title)"
$before = @(Get-ChildItem -LiteralPath $script:ChatqQueueDir).Count
$nEmpty = New-ChatqJob -Row $rowCard -Prompt '   '
$nCopilot = New-ChatqJob -Row ([pscustomobject]@{ Provider = 'copilot'; Id = 'x'; Title = 'c' }) -Prompt 'hi'
$nKind = New-ChatqJob -Row $rowCard -Kind continue -Sources @{ Files = @($pFw) }
$nInfo = New-ChatqJob -Row ([pscustomobject]@{ Provider = 'claude'; Id = 'deadbeef-0000'; Title = 'gone'; Path = (Join-Path $sb 'no-such.jsonl'); Group = 'x' }) -Prompt 'hi'
$nCopy = New-ChatqJob -Row $rowCard -Prompt 'with a file' -Sources @{ Files = @($pFw, (Join-Path $sb 'no-such-file.png')) }
$after = @(Get-ChildItem -LiteralPath $script:ChatqQueueDir).Count
Check 'New-ChatqJob says why and leaves nothing: empty, Copilot, continue with files, a chat gone, a file gone' (
    $nEmpty.Code -eq 'empty' -and $nEmpty.Error -eq 'empty prompt - nothing queued' -and $nCopilot.Code -eq 'provider' -and $nKind.Code -eq 'kind' -and
    $nInfo.Code -eq 'info' -and $nCopy.Code -eq 'copy' -and $nCopy.Error -like 'a file could not be copied - nothing queued*' -and $after -eq $before -and -not $nCopy.Job) "$($nEmpty.Code) $($nCopilot.Code) $($nKind.Code) $($nInfo.Code) $($nCopy.Code) $before/$after"
# the console's own staged copy moves in; two jobs in one second get two ids
$stage = Join-Path $sb 'stage'
$null = New-Item -ItemType Directory -Path $stage -Force
$staged = Join-Path $stage 'shot 1.png'
[System.IO.File]::WriteAllBytes($staged, [byte[]](1, 2, 3))
$at = (Get-Date).AddHours(3)
$n1 = New-ChatqJob -Row $rowCard -Prompt 'first of two' -First -SendNow -Model 'sonnet' -NotBefore $at -Sources @{ Files = @($staged); Images = @(@{ Name = 'clip.png'; Bytes = [byte[]](9, 9) }) } -MoveSources -Rule 'picked'
$n2 = New-ChatqJob -Row $rowCard -Prompt 'second of two' -Rule 'picked'
$f1 = @($n1.Files | ForEach-Object Name | Sort-Object) -join ','
Check 'New-ChatqJob: first, send now, a model, not before, a staged file moved in and a pasted image' (
    $n1.Job -and $n1.Job.first -and $n1.Job.sendNow -and $n1.Job.runModel -eq 'sonnet' -and $n1.Job.rule -eq 'picked' -and
    [math]::Abs(((ConvertTo-ChatqDate $n1.Job.notBefore) - $at).TotalSeconds) -lt 2 -and $f1 -eq 'clip.png,shot-1.png' -and -not (Test-Path -LiteralPath $staged) -and
    (Read-ChatqPrompt $n1.Job) -eq 'first of two') "$f1 $($n1.Job.notBefore)"
Check 'two jobs for one chat inside a second get ids of their own' ($n2.Job -and $n2.Job.id -ne $n1.Job.id -and (Get-ChatqAttachDir $n2.Job) -ne (Get-ChatqAttachDir $n1.Job)) "$($n1.Job.id) $($n2.Job.id)"
Check 'and the first one sorts ahead of the queue' ((@(Get-ChatqJobs | Where-Object { $_.state -eq 'queued' })[0]).id -eq $n1.Job.id)
# an id and the same id with -2 after it: the whole id finds the first, not
# nothing - the watcher looks each job up by id before it runs it
$twins = @([pscustomobject]@{ id = '20260924-101010-abcd'; seq = 1 }, [pscustomobject]@{ id = '20260924-101010-abcd-2'; seq = 2 })
Check 'a job is found by its whole id even when another id starts with it' (
    (Find-ChatqJob '20260924-101010-abcd' $twins).seq -eq 1 -and (Find-ChatqJob '20260924-101010-abcd-2' $twins).seq -eq 2 -and
    -not (Find-ChatqJob '20260924-101010' $twins))
$noAdd = Add-ChatqJobFiles ([pscustomobject]@{ seq = 9; state = 'done'; kind = 'prompt' }) @{ Files = @($pFw) }
Check 'files go only to a job still waiting' ($noAdd.Error -eq '#9 is done - files added now would go nowhere')
$null = Remove-ChatqJob $n1.Job 'test'
$null = Remove-ChatqJob $n2.Job 'test'
Check 'Remove-ChatqJob takes its prompt and files too' (-not (Test-Path -LiteralPath (Get-ChatqAttachDir $n1.Job)) -and -not (Test-Path -LiteralPath (Get-ChatqPromptPath $n1.Job)))
# Remove-ChatqJob goes by the job's file: one the watcher started since the
# caller read it is kept, and no removal is logged
$rr = (New-ChatqJob -Row $rowCard -Prompt 'started meanwhile').Job
$rrDisk = Find-ChatqJob $rr.id -Exact
Set-ChatqJobState $rrDisk 'running' 'attempt 1'
$jl = Join-Path $script:ChatqLogDir 'jobs.log'
$jl0 = [System.IO.File]::ReadAllText($jl, $utf8).Length
$rrKept = -not (Remove-ChatqJob $rr 'the console') -and [bool](Find-ChatqJob $rr.id -Exact)
$jlNew = [System.IO.File]::ReadAllText($jl, $utf8).Substring($jl0)
Check 'Remove-ChatqJob refuses a job running on disk though the caller''s copy says queued, and logs no removal' ($rrKept -and $jlNew -notmatch 'removed by') "$rrKept [$jlNew]"
Set-ChatqJobState $rrDisk 'failed' 'test'
$null = Remove-ChatqJob $rrDisk 'test'
# a job in a file not named <id>.json: an edit goes into that file with no
# stray <id>.json, a remove takes that file; an id two files hold is no
# one job, and is neither edited nor removed
$mn = (New-ChatqJob -Row $rowCard -Prompt 'in a misnamed file').Job
$mnStrayPath = Join-Path $script:ChatqQueueDir "$($mn.id).json"
$mnOwn = Join-Path $script:ChatqQueueDir 'copy-of-mn.json'
Move-Item -LiteralPath $mnStrayPath -Destination $mnOwn
$mnSay = Set-ChatqJobRunAs $mn 'mode' 'acceptEdits'
$mnEdited = (Read-ChatqJson $mnOwn).mode -eq 'acceptEdits' -and -not (Test-Path -LiteralPath $mnStrayPath)
$mnTwin = Join-Path $script:ChatqQueueDir 'twin-of-mn.json'
Copy-Item -LiteralPath $mnOwn -Destination $mnTwin
$mnDupSay = Set-ChatqJobRunAs $mn 'mode' 'plan'
$mnDupRm = Remove-ChatqJob $mn 'test'
$mnDupKept = -not $mnDupRm -and $mnDupSay -like '*2 job files*' -and (Test-Path -LiteralPath $mnOwn) -and (Test-Path -LiteralPath $mnTwin) -and
    (Read-ChatqJson $mnOwn).mode -eq 'acceptEdits' -and -not (Test-Path -LiteralPath $mnStrayPath)
Remove-Item -LiteralPath $mnTwin -Force
$mnRm = Remove-ChatqJob $mn 'test'
Check 'a job in a misnamed file is edited in that file, with no stray <id>.json' ($null -eq $mnSay -and $mnEdited) "[$mnSay] $mnEdited"
Check 'an id two job files hold is refused by the option setter and by Remove-ChatqJob, both files left as they were' $mnDupKept "$mnDupRm [$mnDupSay]"
Check 'Remove-ChatqJob takes a misnamed job''s own file and its prompt' (
    $mnRm -and -not (Test-Path -LiteralPath $mnOwn) -and -not (Test-Path -LiteralPath $mnStrayPath) -and -not (Test-Path -LiteralPath (Get-ChatqPromptPath $mn))) "$mnRm"
# A job's number is held from the moment its slot is taken. A chatq editor
# tab still open has its prompt file and no .json yet, and a job made then
# took the same number - and the same prompt file, over the tab's own text.
$openSlot = New-ChatqJobSlot $rowCard
$meanwhile = New-ChatqJob -Row $rowCard -Prompt 'made while a tab is open' -Rule 'picked'
Check 'a slot with no .json yet holds its number: a job made meanwhile gets the next, and a prompt file of its own' (
    $meanwhile.Job -and [int]$meanwhile.Job.seq -eq [int]$openSlot.Seq + 1 -and $meanwhile.Job.promptFile -ne $openSlot.File -and
    (Read-ChatqPrompt $meanwhile.Job) -eq 'made while a tab is open' -and [System.IO.File]::ReadAllText($openSlot.Path) -eq $openSlot.Header -and
    $meanwhile.Job.id -ne $openSlot.Id) "#$($openSlot.Seq) $($openSlot.File) $($openSlot.Id) / #$($meanwhile.Job.seq) $($meanwhile.Job.promptFile) $($meanwhile.Job.id)"
Check 'the folder that held a job''s id goes once its .json is saved, when no file went in' (
    (Test-Path -LiteralPath $openSlot.Dir) -and -not (Test-Path -LiteralPath (Get-ChatqAttachDir $meanwhile.Job)))
$null = Remove-ChatqJob $meanwhile.Job 'test'
Remove-Item -LiteralPath $openSlot.Path, $openSlot.Dir -Recurse -Force
Check 'a tab closed empty gives its number back' ((New-ChatqSeq) -eq [int]$openSlot.Seq) "$(New-ChatqSeq) for #$($openSlot.Seq)"
# a failed job holds its number while the board lists it - 12 h - and not
# after: one from weeks ago kept every new job past #20
$fsBase = New-ChatqSeq
$fsJob = (New-ChatqJob -Row $rowCard -Prompt 'fails' -Rule 'picked').Job
Set-ChatqProp $fsJob 'endedAt' (Get-ChatqStamp)
Set-ChatqJobState $fsJob 'failed' 'test'
$fsJob = Find-ChatqJob $fsJob.id -Exact
$fsFresh = New-ChatqSeq
Set-ChatqProp $fsJob 'endedAt' (Get-Date).ToUniversalTime().AddHours(-13).ToString('o')
Save-ChatqJob $fsJob
$fsOld = New-ChatqSeq
Check 'a failed job holds its number for 12 h after it ended, then the next job takes it again' (
    $fsFresh -eq $fsBase + 1 -and $fsOld -eq $fsBase) "base $fsBase fresh $fsFresh old $fsOld"
$null = Remove-ChatqJob $fsJob 'test'
# a done job keeps its prompt file, not its number: the next job of the same
# chat takes that number, and a file of its own beside the old one. A slot
# renamed (chatq's re-pick, a new chat's first line) keeps off it too.
$rnOld = (New-ChatqJob -Row $rowCard -Prompt 'the first words' -Rule 'picked').Job
Set-ChatqJobState $rnOld 'done' 'test'
$rnNew = (New-ChatqJob -Row $rowCard -Prompt 'the second words' -Rule 'picked').Job
Check 'a done job''s number goes to the next job of the same chat, each with a prompt file of its own' (
    [int]$rnNew.seq -eq [int]$rnOld.seq -and $rnNew.promptFile -eq ($rnOld.promptFile -replace '\.md$', ' (2).md') -and
    (Read-ChatqPrompt $rnOld) -eq 'the first words' -and (Read-ChatqPrompt $rnNew) -eq 'the second words') "$($rnOld.promptFile) / $($rnNew.promptFile)"
Check 'a slot renamed to a taken name gets the next (n), and its own name is no clash' (
    (Get-ChatqPromptFileName $rnOld.seq $rowCard.Title) -eq ($rnOld.promptFile -replace '\.md$', ' (3).md') -and
    (Get-ChatqPromptFileName $rnOld.seq $rowCard.Title $rnNew.promptFile) -eq $rnNew.promptFile)
$null = Remove-ChatqJob $rnNew 'test'
$null = Remove-ChatqJob $rnOld 'test'
# job-numbers.lock held by someone else past its 3 s: the job is made anyway
$seqLock = [System.IO.File]::Open($script:ChatqSeqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { $unlocked = New-ChatqJob -Row $rowCard -Prompt 'the lock held elsewhere' -Rule 'picked' } finally { $seqLock.Dispose() }
Check 'job-numbers.lock held by another process: the job is made all the same' (
    $unlocked.Job -and -not $unlocked.Error -and (Read-ChatqPrompt $unlocked.Job) -eq 'the lock held elsewhere') "$($unlocked.Error)"
$null = Remove-ChatqJob $unlocked.Job 'test'
# Two processes making jobs for one chat at once - a shell's chatq and the
# overlay's console, say - never take one number, one id or one prompt file
$raceGo = Join-Path $sb 'seq-race.go'
$raceOut = Join-Path $sb 'seq-race.out'
$raceFile = Join-Path $sb 'seq-race.ps1'
[System.IO.File]::WriteAllText($raceFile, @"
`$ErrorActionPreference = 'Stop'
. '$(Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')'
`$row = Get-ChatqRowById '$idCard' 'claude' '$($rowCard.Path)'
[System.IO.File]::WriteAllText('$raceGo', 'go')
`$got = foreach (`$i in 1..12) { (New-ChatqJob -Row `$row -Prompt "child `$i" -Rule 'picked').Job.seq }
[System.IO.File]::WriteAllText('$raceOut', (`$got -join ','))
"@, [System.Text.UTF8Encoding]::new($true))
$racePsi = New-Object System.Diagnostics.ProcessStartInfo
$racePsi.FileName = (Get-Process -Id $PID).Path
$racePsi.Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$raceFile`""
$racePsi.UseShellExecute = $false
$racePsi.CreateNoWindow = $true
$racer = [System.Diagnostics.Process]::Start($racePsi)
$raceUntil = (Get-Date).AddSeconds(90)
while (-not (Test-Path -LiteralPath $raceGo) -and -not $racer.HasExited -and (Get-Date) -lt $raceUntil) { Start-Sleep -Milliseconds 10 }
$raceMine = @(foreach ($i in 1..12) { (New-ChatqJob -Row $rowCard -Prompt "parent $i" -Rule 'picked').Job.seq })
$null = $racer.WaitForExit(90000)
$raceTheirs = @(if (Test-Path -LiteralPath $raceOut) { ([System.IO.File]::ReadAllText($raceOut)).Trim() -split ',' | Where-Object { $_ } })
$raceJobs = @(Get-ChatqJobs | Where-Object { $_.sessionId -eq $idCard -and (Read-ChatqPrompt $_) -match '^(parent|child) \d+$' })
Check 'two processes making jobs for one chat at once: no number, id or prompt file taken twice, none lost' (
    $raceMine.Count -eq 12 -and $raceTheirs.Count -eq 12 -and @(@($raceMine) + @($raceTheirs) | ForEach-Object { [int]$_ } | Sort-Object -Unique).Count -eq 24 -and
    $raceJobs.Count -eq 24 -and @($raceJobs | ForEach-Object { $_.id } | Sort-Object -Unique).Count -eq 24 -and
    @($raceJobs | ForEach-Object { $_.promptFile } | Sort-Object -Unique).Count -eq 24 -and
    @($raceJobs | ForEach-Object { Read-ChatqPrompt $_ } | Sort-Object -Unique).Count -eq 24) "mine $($raceMine -join ',') / theirs $($raceTheirs -join ',') / $($raceJobs.Count) jobs"
foreach ($x in $raceJobs) { $null = Remove-ChatqJob $x 'test' }
Remove-Item -LiteralPath $raceGo, $raceOut, $raceFile -Force -EA SilentlyContinue
# what a run did, from its log - the plain run above
$ran = @(Get-ChatqJobs | Where-Object { $_.state -eq 'done' -and (Test-Path -LiteralPath (Join-Path $script:ChatqLogDir "$($_.id).jsonl")) })[0]
$ents = @(Get-ChatqLogEntries $ran)
$tail = @(Get-ChatqLogEntries $ran -MaxBytes 200)
Check 'a run''s log read as entries: its start, the reply, how it ended; a tail read reads less' (
    @($ents | Where-Object Type -eq 'init').Count -and @($ents | Where-Object Type -eq 'result').Count -and $tail.Count -lt $ents.Count) "$(($ents | ForEach-Object Type) -join ',') / $($tail.Count)"
# a running job's log is held open for writing by its run
$held = [System.IO.File]::Open((Join-Path $script:ChatqLogDir "$($ran.id).jsonl"), 'Open', 'ReadWrite', 'ReadWrite')
try { $entsHeld = @(Get-ChatqLogEntries $ran) } finally { $held.Dispose() }
Check 'and read while a run still holds it open to write' ($entsHeld.Count -eq $ents.Count) "$($entsHeld.Count) of $($ents.Count)"
Check 'Stop-ChatqJobRun leaves a job that already ended as it ended' ((Stop-ChatqJobRun $ran) -eq 'not running' -and (Find-ChatqJob $ran.id).state -eq 'done')
# the watcher asked for without a wait: the wake goes, a process only when none runs
$spawnWas = $script:ChatqSpawn
$script:ChatqSpawns = 0
$script:ChatqSpawn = { $script:ChatqSpawns++; $true }
$lk = [System.IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$rq1 = Request-ChatqWatcher -Wake now
$ms1 = $sw.ElapsedMilliseconds
$sp1 = $rq1.Spawned
$st1 = Test-ChatqWatcherRequest $rq1 $true
$lk.Dispose()
$rq2 = Request-ChatqWatcher
$st2 = Test-ChatqWatcherRequest $rq2 $true
$rq2.At = (Get-Date).AddSeconds(-11)
$st3 = Test-ChatqWatcherRequest $rq2 $true
# one running when poked that has gone since, with jobs waiting: started again, once
$st4 = Test-ChatqWatcherRequest $rq1 $true
$st5 = Test-ChatqWatcherRequest $rq1 $false
$script:ChatqSpawn = $spawnWas
Check 'Request-ChatqWatcher never waits: a running watcher gets the wake, none gets a start' (
    $rq1.Alive -and -not $sp1 -and $ms1 -lt 500 -and $st1 -eq 'up' -and (Get-Content -LiteralPath $script:ChatqWakePath -Raw).Trim() -eq 'poke' -and
    $rq2.Spawned -and $st2 -eq 'waiting' -and $st3 -eq 'failed' -and $st4 -eq 'waiting' -and $rq1.Respawned -and $st5 -eq 'up' -and $script:ChatqSpawns -eq 2) "$ms1 ms $st1 $st2 $st3 $st4 $st5 spawns=$($script:ChatqSpawns)"
