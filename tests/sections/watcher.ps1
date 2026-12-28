# tests/sections/watcher.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'jobs and the watcher'
function Lock-Queue([scriptblock]$Do) {
    # a held lock is what a running watcher looks like: chatq queues, starts none
    New-ChatqDir $script:ChatqData
    $lk = [System.IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
    try { & $Do } finally { $lk.Dispose() }
}
function New-TestJob([string]$Target, [string]$PromptText, [switch]$Continue, [string]$Cwd) {
    # the real chatq command, with the watcher kept from starting. -Cwd runs it
    # from that folder, as typing chatq there does
    if ($Cwd) { Push-Location -LiteralPath $Cwd }
    # the job that was not there before: numbers restart once nothing is
    # open (New-ChatqSeq), so the highest is not always the newest
    $had = @{}; foreach ($x in @(Get-ChatqJobs)) { $had[[string]$x.id] = $true }
    Lock-Queue { if ($Continue) { chatq $Target -Continue *> $null } else { chatq $Target -Prompt $PromptText *> $null } }
    $made = @(Get-ChatqJobs | Where-Object { -not $had[[string]$_.id] })[-1]
    if ($Cwd) { Pop-Location }
    return $made
}
$j = New-TestJob 'card redesign' (U 'level the heights \uC120\uD0DD')
Check 'chatq queues with the chat''s cwd and mode' ($j.sessionId -eq $idCard -and $j.cwd -eq $projA -and $j.modeAtQueue -eq 'acceptEdits') "$($j.sessionId) $($j.cwd) $($j.modeAtQueue)"
Check 'prompt kept in its own .md' ((Read-ChatqPrompt $j) -eq (U 'level the heights \uC120\uD0DD')) (Read-ChatqPrompt $j)
Check 'the prompt file is named after the chat' ($j.promptFile -like "#$($j.seq) $tSel card UI redesign.md") $j.promptFile

$W = New-ChatqWatchState
$env:FAKE_RECORD = $rec
Invoke-ChatqJob $W (Find-ChatqJob $j.id)
$j = Find-ChatqJob $j.id
Check 'a plain run ends done' ($j.state -eq 'done') "$($j.state) $($j.result.reason)"
$argv = [System.IO.File]::ReadAllText((Join-Path $rec 'argv.txt'))
Check 'resumed with the chat''s own mode, prompts denied' ($argv -match '--resume\s+' + $idCard -and $argv -match 'acceptEdits' -and $argv -match 'none') ($argv -replace "`n", ' ')
$alerts = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'alerts.log'), $utf8)
Check 'started and done alerts logged' ($alerts -match "`tstarted`t" -and $alerts -match "`tdone`t")

# chatqrun -Stop mid-run (data/stop): the run ends as chatqcancel's does -
# failed, cancelled, and no failed alert - not as a run that broke
$j = New-TestJob 'card redesign' 'stop me midway'
$alertsLog = Join-Path $script:ChatqLogDir 'alerts.log'
$alertsAt = $alerts.Length
$env:FAKE_SLEEP = '20'
Save-ChatqText $script:ChatqStopPath 'stop'
$stopSw = [System.Diagnostics.Stopwatch]::StartNew()
try { Invoke-ChatqJob $W (Find-ChatqJob $j.id) }
finally { Remove-Item env:FAKE_SLEEP; Remove-Item -LiteralPath $script:ChatqStopPath -Force -EA SilentlyContinue }
$stopSw.Stop()
$j = Find-ChatqJob $j.id
$stopAlerts = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Substring($alertsAt)
Check 'chatqrun -Stop mid-run: the run cut short, the job failed as cancelled, and no failed alert - as chatqcancel''s' (
    $j.state -eq 'failed' -and $j.result.reason -eq 'cancelled' -and $stopSw.Elapsed.TotalSeconds -lt 15 -and $stopAlerts -notmatch "`tfailed`t") "$($j.state) $($j.result.reason) $([int]$stopSw.Elapsed.TotalSeconds) s | $stopAlerts"

# a limit mid-run, after the prompt reached the chat: back in the queue, as a
# "continue", and the provider blocked until the reset the run reported
$j = New-TestJob 'Parser rewrite and plugin unification' 'second half please'
$env:FAKE_SCENARIO = Join-Path $here 'fixtures\stream\rejected.jsonl'
$env:FAKE_LAND = $pFw
Invoke-ChatqJob $W (Find-ChatqJob $j.id)
$j = Find-ChatqJob $j.id
Check 'limited mid-run -> queued again' ($j.state -eq 'queued') $j.state
Check 'landed prompt retries as continue' ($j.retryAs -eq 'continue') $j.retryAs
$laneA = Get-ChatqLane $j
Check 'provider blocked until the reset' ($W.blocked[$laneA] -and $W.blocked[$laneA].Until -gt (Get-Date).AddMinutes(90)) $W.blocked[$laneA]
Remove-Item env:FAKE_SCENARIO, env:FAKE_LAND

# denied -> needs-input, parked
$env:FAKE_SCENARIO = Join-Path $here 'fixtures\stream\denied.jsonl'
$j = New-TestJob 'Old chat about gitignore rules' 'write them'
Invoke-ChatqJob $W (Find-ChatqJob $j.id)
$j = Find-ChatqJob $j.id
Check 'denied -> needs-input' ($j.state -eq 'needs-input') "$($j.state) $($j.result.reason)"
Remove-Item env:FAKE_SCENARIO

# -Continue on a chat that has moved on is dropped, not sent - judged by
# its last turn alone: the mode and model reads, up to 64 MB back on a long
# chat, are not made
$j = New-TestJob $titleCard -Continue
$ftsFn = ${function:Find-ChatqTailString}
$ftmFn = ${function:Find-ChatqTailMatch}
$tailReads = @{ n = 0 }
${function:Find-ChatqTailString} = { $tailReads.n++; & $ftsFn @args }
${function:Find-ChatqTailMatch} = { $tailReads.n++; & $ftmFn @args }
Invoke-ChatqJob $W (Find-ChatqJob $j.id)
${function:Find-ChatqTailString} = $ftsFn
${function:Find-ChatqTailMatch} = $ftmFn
$j = Find-ChatqJob $j.id
Check '-Continue on a chat already continued -> skipped' ($j.state -eq 'skipped') "$($j.state)"
Check 'the job''s chat is read for its last turn only, not its mode or model' ($tailReads.n -eq 0) "$($tailReads.n) reads"

# ... but a chat the limit cut off, with the line Claude Code writes when its
# tab opens after the limit record (origin.kind task-notification), has not
# moved on: the -Continue is not skipped as already continued
$idTn = '12121212-1212-4121-8121-1212121212aa'   # its own id: sandbox.ps1's $idDead has the all-12 one
$pTn = New-FakeChat $projA $idTn 'Limit then a task notification' 1 @('go on with it') -CutOff -ResetsAt $future
$tnNote = [ordered]@{ type = 'user'; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); origin = [ordered]@{ kind = 'task-notification' }; cwd = $projA; sessionId = $idTn
    message = [ordered]@{ role = 'user'; content = '<task-notification>' } } | ConvertTo-Json -Compress -Depth 6
try {
    [System.IO.File]::AppendAllText($pTn, $tnNote + "`n", $utf8)
    $null = Sync-ChatIndex
    $j = New-TestJob 'Limit then a task notification' -Continue
    $env:FAKE_SCENARIO = Join-Path $here 'fixtures\stream\rejected.jsonl'
    Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $j.id)
    $j = Find-ChatqJob $j.id
}
finally {
    Remove-Item env:FAKE_SCENARIO -EA SilentlyContinue
    Remove-Item -LiteralPath $pTn -Force -EA SilentlyContinue
    $null = Sync-ChatIndex
}
Check '-Continue on a chat cut off by the limit, a task-notification line after it -> not skipped as already continued' ($j.state -ne 'skipped' -and "$($j.result.reason)" -notmatch 'already continued') "$($j.state) $($j.result.reason)"

# busy in a live window -> deferred, not run
$env:FAKE_AGENTS = '[{"pid":1,"sessionId":"' + $idOld + '","kind":"interactive","status":"busy"}]'
$j = New-TestJob 'Old chat about gitignore rules' 'again'
Invoke-ChatqJob $W (Find-ChatqJob $j.id)
$j = Find-ChatqJob $j.id
Check 'a busy chat is deferred' ($j.state -eq 'queued' -and $j.deferUntil) "$($j.state) $($j.deferUntil)"
$env:FAKE_AGENTS = '[{"pid":1,"sessionId":"' + $idOld + '","kind":"interactive","status":"idle"}]'
Set-ChatqProp $j 'deferUntil' $null; Save-ChatqJob $j
# as a real run leaves it: the chat's transcript written this minute
(Get-Item -LiteralPath $j.path).LastWriteTime = Get-Date
Invoke-ChatqJob $W (Find-ChatqJob $j.id)
$j = Find-ChatqJob $j.id
Check 'an idle live chat runs, with a reload warning' ($j.state -eq 'done' -and $j.result.stale) "$($j.state) stale=$($j.result.stale)"
$rq = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
Check 'and a reload offer for the window that holds it' ($rq.kind -eq 'ran' -and $rq.cwd -eq $projA) "$($rq.kind) $($rq.cwd)"
# projA has chats left mid-turn by the tests above, so busy is only checked
# for being judged here; 'reload while a chat works' checks its value
Check 'saying nobody is at the PC, and whether the folder was busy' ($rq.away -eq $true -and $null -ne $rq.busy) "away=$($rq.away) busy=$($rq.busy)"
Remove-Item env:FAKE_AGENTS

# A Remove - the console's, chatqrm - while the watcher checks a job, here
# inside its look at the live sessions (claude agents, up to 30 s): what the
# watcher writes after is no longer written back. It had come back queued,
# or failed, and a continue was sent after it was removed.
$fnLive = ${function:Get-ChatqLiveSessions}
${function:Get-ChatqLiveSessions} = {
    param([string]$ConfigDir, [switch]$RegistryOnly)
    if ($script:RmMid) { $null = Remove-ChatqJob (Find-ChatqJob $script:RmMid -Exact) 'the console'; $script:RmMid = $null }
    @($script:RmLive)
}
try {
    $rmSaid = foreach ($c in @(@('busy', 'prompt'), @('idle', 'prompt'), @('none', 'prompt'), @('busy', 'continue'))) {
        $sid = if ($c[1] -eq 'continue') { $idTong } else { $idOld }
        $jr = if ($c[1] -eq 'continue') { (New-ChatqJob -Row (Get-ChatqRowById $idTong) -Kind continue -Rule continue -SendNow).Job } else { (New-ChatqJob -Row (Get-ChatqRowById $idOld) -Prompt 'drop me').Job }
        $script:RmLive = if ($c[0] -eq 'none') { @() } else { @([pscustomobject]@{ SessionId = $sid; Pid = 1; Status = $c[0]; Kind = 'interactive'; WaitingFor = $null; ProcStart = $null; StartedAt = $null; Entrypoint = 'claude-vscode' }) }
        $script:RmMid = $jr.id
        Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $jr.id -Exact)
        $back = (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir "$($jr.id).json")) -or (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir "$($jr.id).json.tmp"))
        "$($c -join '/'):$(if ($back) { 'BACK' } else { 'gone' })"
    }
}
finally { ${function:Get-ChatqLiveSessions} = $fnLive; $script:RmMid = $null; $script:RmLive = $null }
Check 'a Remove during the watcher''s checks stays a removal: busy (deferred), idle and not open (about to run), a continue sent now - nothing written back' (
    ($rmSaid -join ' ') -eq 'busy/prompt:gone idle/prompt:gone none/prompt:gone busy/continue:gone') "$rmSaid"
$ghost = (New-ChatqJob -Row (Get-ChatqRowById $idOld) -Prompt 'ghost').Job
$null = Remove-ChatqJob $ghost 'test'
$ghostSaved = Save-ChatqJob $ghost -Existing
Check 'Save-ChatqJob -Existing makes no file for a job removed, and leaves no copy aside' (
    $ghostSaved -eq $false -and -not (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir "$($ghost.id).json")) -and
    -not (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir "$($ghost.id).json.tmp"))) "$ghostSaved"

# a 529 mid-run, after the prompt reached the chat: queued again as an
# automatic "continue", its lane waiting on status.claude.com
$j = New-TestJob 'Overloaded mid task' 'finish the parser refactor'
$env:FAKE_SCENARIO = Join-Path $here 'fixtures\stream\overloaded.jsonl'
$env:FAKE_LAND = $pOver
Set-FakeStatus 'major_outage'
Invoke-ChatqJob $W (Find-ChatqJob $j.id)
$j = Find-ChatqJob $j.id
Check '529 mid-run -> queued again, not failed' ($j.state -eq 'queued') "$($j.state) $($j.result.reason)"
Check 'landed prompt retries as an automatic continue' ($j.retryAs -eq 'continue' -and $j.autoContinue) "$($j.retryAs) $($j.autoContinue)"
Check 'its lane waits on the status page' ($null -ne $W.outage[(Get-ChatqLane $j)])
Check 'the watcher will not pick it before the next check' ($null -ne (Get-ChatqDueTime $W $j (Get-Date)))
Remove-Item env:FAKE_SCENARIO, env:FAKE_LAND
# Claude writes the 529 turn into the chat as well. While it is the chat's
# last word the continue goes out; once the chat has moved on it is dropped.
$rec529 = [ordered]@{ type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o')
    message = [ordered]@{ model = '<synthetic>'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'API Error: 529 Overloaded.' }) }
    error = 'server_error'; isApiErrorMessage = $true; apiErrorStatus = 529; sessionId = $idOver } | ConvertTo-Json -Compress -Depth 6
[System.IO.File]::AppendAllText($pOver, $rec529 + "`n", $utf8)
Set-FakeStatus 'operational'
$W.outage = @{}
Invoke-ChatqJob $W (Find-ChatqJob $j.id)
$j = Find-ChatqJob $j.id
Check 'chat still stopped by the 529 -> the continue is sent' ($j.state -eq 'done') "$($j.state) $($j.result.reason)"
$moved = [ordered]@{ type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o')
    message = [ordered]@{ model = 'claude-opus-5'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'all done' }); stop_reason = 'end_turn' }
    sessionId = $idOver } | ConvertTo-Json -Compress -Depth 6
[System.IO.File]::AppendAllText($pOver, $moved + "`n", $utf8)
Set-ChatqProp $j 'retryAs' 'continue'; Set-ChatqProp $j 'autoContinue' $true; Set-ChatqJobState $j 'queued' 'test'
Invoke-ChatqJob $W (Find-ChatqJob $j.id)
$j = Find-ChatqJob $j.id
Check 'an automatic continue into a chat that moved on is dropped' ($j.state -eq 'skipped') "$($j.state)"

# a job left running by a dead watcher - even when its old pid is alive
# again as some other process
$j = New-TestJob 'Mode far back' 'x'
$other = (Get-Process | Where-Object { $_.Id -ne $PID -and $_.Id -gt 4 } | Select-Object -First 1).Id
Set-ChatqProp $j 'runnerPid' $other; Set-ChatqProp $j 'startedAt' (Get-ChatqStamp); Set-ChatqJobState $j 'running' 'test'
Repair-ChatqInterrupted
$j = Find-ChatqJob $j.id
Check 'interrupted run -> failed, never resent on its own' ($j.state -eq 'failed' -and $j.result.reason -like 'interrupted*') "$($j.state)"
Set-ChatqJobState $j 'running' 'test'
chatqrm $j.seq -Force *> $null
$j = Find-ChatqJob $j.id
Check 'chatqrm -Force with no watcher fails it at once, leaves no cancel file' ($j.state -eq 'failed' -and -not (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir "$($j.id).cancel"))) $j.state
$lk = [System.IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
$null = Start-ChatqWatcher -Wake 'now'
$lk.Dispose()
Check '-Now reaches a running watcher intact' ((Get-Content -LiteralPath $script:ChatqWakePath -Raw).Trim() -eq 'now')

# the whole loop, once. The sandbox holds a chat cut off with a reset two
# hours out, so a plain start would wait for it - chatqrun -Now is the way
# past, and after it the watcher runs the queue (the limited job above too)
# and exits
$j = New-TestJob 'plugin' 'loop test'
# an image pasted into a prompt tab that was cancelled two days ago: swept
# as the loop starts (Clear-ChatqStrayFiles)
$wlStray = Join-Path $script:ChatqQueueDir 'loop-stray-shot.png'
[System.IO.File]::WriteAllBytes($wlStray, [byte[]]@(1, 2, 3))
(Get-Item -LiteralPath $wlStray).CreationTime = (Get-Date).AddDays(-2)
(Get-Item -LiteralPath $wlStray).LastWriteTime = (Get-Date).AddDays(-2)
$wlLogP = Join-Path $script:ChatqLogDir 'watcher.log'
$wlLog0 = if (Test-Path -LiteralPath $wlLogP) { @([System.IO.File]::ReadAllLines($wlLogP, $utf8)).Count } else { 0 }
Send-ChatqWake 'now'
Invoke-ChatqWatchLoop -Foreground *> $null
$j = Find-ChatqJob $j.id
Check 'watcher loop runs the queue and exits' ($j.state -eq 'done' -and -not (Test-ChatqWatcherAlive)) "$($j.state)"
$wlSwept = @([System.IO.File]::ReadAllLines($wlLogP, $utf8) | Select-Object -Skip $wlLog0 | Where-Object { $_ -like '*stray file(s) and folder(s) from data/queue*' })
Check 'and sweeps data/queue/ of a day-old file no prompt links to as it starts, once, saying so in watcher.log' (
    -not (Test-Path -LiteralPath $wlStray) -and $wlSwept.Count -eq 1) "$(Test-Path -LiteralPath $wlStray) $($wlSwept -join ' | ')"
$lk = [System.IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
$t0 = Get-Date
Invoke-ChatqWatchLoop -Foreground *> $null
Check 'a second watcher will not start' (((Get-Date) - $t0).TotalSeconds -lt 5)
$lk.Dispose()
Remove-Item env:FAKE_RECORD

# the launch: its own -ExecutionPolicy Bypass loads the script where the
# process's policy would refuse it - a 5.1 whose policy was only ever set in
# pwsh 7 - and the policy goes again before the loop, so the jobs run under
# yours. A stand-in script says what it saw, in a child handed Restricted as
# a process policy is handed on; off Windows there is no policy to refuse.
$wlStub = Join-Path $sb 'watcher-stub.ps1'
[IO.File]::WriteAllText($wlStub, @'
$global:WlLoad = [string]$env:PSExecutionPolicyPreference
function Invoke-ChatqWatchLoop { [Console]::Out.WriteLine("load=$($global:WlLoad) after=$env:PSExecutionPolicyPreference watcher=$env:CHATQ_WATCHER") }
'@, $utf8)
$wlL = Get-ChatqWatcherLaunch $wlStub
$wlDec = [System.Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($wlL.Args[-1]))
$wlOut = New-Object System.Collections.Generic.List[string]
$wlRun = Invoke-ChatqProcess -Exe $wlL.Exe -ArgList $wlL.Args -StdIn '' -SetEnv @{ PSExecutionPolicyPreference = 'Restricted' } -OnLine { param($l) $wlOut.Add($l) } -TimeoutSec 60
$wlSaw = @($wlOut | Where-Object { $_ -like 'load=*' }) | Select-Object -Last 1
Check 'the watcher''s launch: no profile, Bypass for the load alone, then the loop with the policy gone and CHATQ_WATCHER set' ($wlRun.ExitCode -eq 0 -and
    $wlSaw -like '* after= watcher=1' -and (-not $script:ChatqIsWindows -or $wlSaw -like 'load=Bypass *') -and $wlDec -eq $wlL.Command -and
    $wlDec -like "*CHATQ_WATCHER='1'*$wlStub*Remove-Item -LiteralPath 'env:PSExecutionPolicyPreference'*Invoke-ChatqWatchLoop" -and
    ($wlL.Args[0..4] -join ' ') -eq '-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand' -and $wlL.Exe -eq (Get-Process -Id $PID).Path) "exit $($wlRun.ExitCode): $($wlOut -join ' | ') $($wlRun.StdErr)"
$wlBad = Join-Path $sb 'watcher-stub-bad.ps1'
[IO.File]::WriteAllText($wlBad, "throw 'the stub will not load'`n", $utf8)
$wlL = Get-ChatqWatcherLaunch $wlBad
$wlRun = Invoke-ChatqProcess -Exe $wlL.Exe -ArgList $wlL.Args -StdIn '' -TimeoutSec 60
$wlLog = @([IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'watcher.log'), $utf8))[-1]
Check 'a watcher that cannot load says so in watcher.log, and exits 1' ($wlRun.ExitCode -eq 1 -and $wlLog -like '*  the watcher did not load: the stub will not load') "exit $($wlRun.ExitCode): $wlLog"
Remove-Item -LiteralPath $wlStub, $wlBad -Force -EA SilentlyContinue

# and where it starts: your home folder, never the folder of the shell that
# started it, which it would hold for as long as it runs. Started for real,
# from a folder whose [1] Windows PowerShell 5.1 reads as a wildcard, with a
# stand-in script that writes down the folder it finds itself in.
$wlCwdStub = Join-Path $sb 'watcher-stub-cwd.ps1'
[IO.File]::WriteAllText($wlCwdStub, @'
$global:WlCwdFile = Join-Path $PSScriptRoot 'watcher-cwd.txt'
function Invoke-ChatqWatchLoop { [IO.File]::WriteAllText($global:WlCwdFile, [Environment]::CurrentDirectory) }
'@, $utf8)
$wlCwdOut = Join-Path $sb 'watcher-cwd.txt'
$wlFrom = Join-Path $sb 'wd[1]'
[void][IO.Directory]::CreateDirectory($wlFrom)
$wlWas = @{ Spawn = $script:ChatqSpawn; Path = $script:ChatqScriptPath }
$script:ChatqSpawn = $null
$script:ChatqScriptPath = $wlCwdStub
Push-Location -LiteralPath $wlFrom
try { $wlOk = Start-ChatqWatcherProcess }
finally { Pop-Location; $script:ChatqSpawn = $wlWas.Spawn; $script:ChatqScriptPath = $wlWas.Path }
$wlCwd = ''
$wlUntil = (Get-Date).AddSeconds(60)
while ($wlOk -and -not $wlCwd -and (Get-Date) -lt $wlUntil) {
    Start-Sleep -Milliseconds 200
    $wlCwd = try { [IO.File]::ReadAllText($wlCwdOut) } catch { '' }
}
Check 'the watcher starts in your home folder, not the folder of the shell that started it, even one with [1] in its name' ($wlOk -and
    $wlCwd.TrimEnd('\', '/') -eq $HOME.TrimEnd('\', '/')) "started $wlOk, in '$wlCwd'"
Remove-Item -LiteralPath $wlCwdStub, $wlCwdOut, $wlFrom -Force -EA SilentlyContinue

# The respawn after 'queue empty', with the reply window asked per call:
# shut at the pass's look and at the empty recheck, open by the look after
# the lock is let go - a shell's alert in between. The sequence of looks,
# log lines and starts is the one chatqd's own replay of that exit asserts
# (native/crates/chatqd/src/watch/timers_replay.rs). Every other call the
# loop makes is stubbed, the queue is seen as empty, and no -Now is lying
# about.
$wlFnWas = @{}
foreach ($k in 'Get-ChatqJobs', 'Restore-ChatqWatchState', 'Repair-ChatqInterrupted', 'Test-ChatqHeldWaiting', 'Test-ChatqReplyOpen', 'Invoke-ChatqWatchAutoScan',
    'Clear-ChatqStrayFiles', 'Set-ChatqKeepAwake', 'Save-ChatqWatchState', 'Write-ChatqBoard', 'Write-ChatqWatchLog', 'Start-ChatqWatcherProcess') { $wlFnWas[$k] = (Get-Item "function:$k").ScriptBlock }
$wlSentWas = $script:ChatqAskSent
$wlFgWas = $script:ChatqForeground
$wlWake = Read-TestFile $script:ChatqWakePath
$script:wlSeq = New-Object System.Collections.Generic.List[string]
$script:wlOpens = 0
try {
    $script:ChatqAskSent = @{}
    Remove-Item -LiteralPath $script:ChatqStopPath, $script:ChatqWakePath -Force -EA SilentlyContinue
    Set-Item function:Get-ChatqJobs { @() }
    Set-Item function:Restore-ChatqWatchState { param($W) $false }
    Set-Item function:Repair-ChatqInterrupted { }
    Set-Item function:Test-ChatqHeldWaiting { $false }
    Set-Item function:Test-ChatqReplyOpen { param($Cfg) $script:wlOpens++; $o = $script:wlOpens -ge 3; $script:wlSeq.Add("reply open: $o"); $o }
    Set-Item function:Invoke-ChatqWatchAutoScan { param($W) 0 }
    Set-Item function:Clear-ChatqStrayFiles { @() }
    Set-Item function:Set-ChatqKeepAwake { param([bool]$On) }
    Set-Item function:Save-ChatqWatchState { param($W) }
    Set-Item function:Write-ChatqBoard { }
    Set-Item function:Write-ChatqWatchLog { param([string]$Text) $script:wlSeq.Add("log: $Text") }
    Set-Item function:Start-ChatqWatcherProcess { $script:wlSeq.Add('start a watcher'); $true }
    Invoke-ChatqWatchLoop -Foreground *> $null
}
finally {
    foreach ($k in $wlFnWas.Keys) { Set-Item "function:$k" $wlFnWas[$k] }
    $script:ChatqAskSent = $wlSentWas
    $script:ChatqForeground = $wlFgWas
    Restore-TestFile $script:ChatqWakePath $wlWake
}
$wlWant = "log: watcher $PID started ($script:ChatVersion)", 'reply open: False', 'reply open: False', 'log: queue empty', "log: watcher $PID stopped",
    'reply open: True', 'log: a phone alert went out as this watcher left - starting another to listen', 'start a watcher'
Check 'the respawn after queue empty, the window asked per call: shut at the pass and the recheck, open after the lock is let go - one watcher started, in that order' (
    ($script:wlSeq -join ' | ') -ceq ($wlWant -join ' | ')) ($script:wlSeq -join ' | ')

# A queued job its own id does not find: two files holding one id (a copy
# made by hand) and a blank id. The pick would look for it, find nothing and
# return, and the loop used to pick it again at once, every pass with no
# wait. Now it is passed over, named once in watcher.log, its files left as
# they are, and the job after it runs. Three scripted passes, as
# tests/vectors/timers.ps1 scripts them: the pass marker writes data/stop on
# the last. The pick finds the job again as Invoke-ChatqJob does. chatqd's
# replay of the same queue asserts the same lines
# (native/crates/chatqd/src/watch/timers_replay.rs).
$wlLostDir = Join-Path $sb 'lost-queue'
$null = New-Item -ItemType Directory -Path $wlLostDir -Force
$wlLostFiles = [ordered]@{ 'a.json' = @('d', 1); 'b.json' = @('d', 2); 'blank.json' = @(' ', 3); 'g.json' = @('g', 4) }
foreach ($k in $wlLostFiles.Keys) {
    $wlL = $wlLostFiles[$k]
    $wlJ = [ordered]@{ id = $wlL[0]; seq = $wlL[1]; state = 'queued'; kind = 'prompt'; title = "chat $($wlL[1])"; createdAt = "2026-10-15T08:0$($wlL[1]):00.0000000Z"; provider = 'claude'; history = @() }
    [System.IO.File]::WriteAllText((Join-Path $wlLostDir $k), ($wlJ | ConvertTo-Json -Depth 4), $utf8)
}
$wlLostBefore = @{}
foreach ($k in 'a.json', 'b.json', 'blank.json') { $wlLostBefore[$k] = [System.IO.File]::ReadAllText((Join-Path $wlLostDir $k), $utf8) }
$wlFnWas = @{}
foreach ($k in 'Restore-ChatqWatchState', 'Repair-ChatqInterrupted', 'Test-ChatqHeldWaiting', 'Test-ChatqReplyOpen', 'Invoke-ChatqWatchAutoScan', 'Clear-ChatqStrayFiles', 'Update-ChatqBlock',
    'Invoke-ChatqPick', 'Send-ChatqUsageSoon', 'Set-ChatqKeepAwake', 'Save-ChatqWatchState', 'Write-ChatqBoard', 'Write-ChatqWatchLog', 'Wait-ChatqUntil') { $wlFnWas[$k] = (Get-Item "function:$k").ScriptBlock }
$wlQueueWas = $script:ChatqQueueDir
$wlSentWas = $script:ChatqAskSent
$wlFgWas = $script:ChatqForeground
$wlWake = Read-TestFile $script:ChatqWakePath
$script:wlSeq = New-Object System.Collections.Generic.List[string]
$script:wlPass = 0
try {
    $script:ChatqQueueDir = $wlLostDir
    $script:ChatqAskSent = @{}
    Remove-Item -LiteralPath $script:ChatqStopPath, $script:ChatqWakePath -Force -EA SilentlyContinue
    Set-Item function:Restore-ChatqWatchState { param($W) $false }
    Set-Item function:Repair-ChatqInterrupted { }
    Set-Item function:Test-ChatqHeldWaiting {
        $script:wlPass++
        if ($script:wlPass -gt 3) { throw 'the loop went round more than 3 times' }
        $script:wlSeq.Add('pass')
        if ($script:wlPass -eq 3) { Set-Content -LiteralPath $script:ChatqStopPath -Value 'stop' -Encoding ASCII }
        $false
    }
    Set-Item function:Test-ChatqReplyOpen { param($Cfg) $false }
    Set-Item function:Invoke-ChatqWatchAutoScan { param($W) 0 }
    Set-Item function:Clear-ChatqStrayFiles { @() }
    Set-Item function:Update-ChatqBlock { param($W, $Job) $script:wlSeq.Add("block #$($Job.seq)") }
    Set-Item function:Invoke-ChatqPick {
        param($W, $Job)
        $j = Find-ChatqJob $Job.id -Exact
        if (-not $j -or $j.state -ne 'queued') { $script:wlSeq.Add("pick #$($Job.seq): not found"); return }
        $script:wlSeq.Add("run #$($j.seq)")
        Set-ChatqProp $j 'state' 'done'
        $null = Save-ChatqJob $j -Existing
    }
    Set-Item function:Send-ChatqUsageSoon { param($W, $Queued) $null }
    Set-Item function:Set-ChatqKeepAwake { param([bool]$On) }
    Set-Item function:Save-ChatqWatchState { param($W) }
    Set-Item function:Write-ChatqBoard { }
    Set-Item function:Write-ChatqWatchLog { param([string]$Text) if ($Text -notmatch '^watcher \d+ (started|stopped)') { $script:wlSeq.Add("log: $Text") } }
    Set-Item function:Wait-ChatqUntil { param([datetime]$When) $script:wlSeq.Add('wait') }
    Invoke-ChatqWatchLoop -Foreground *> $null
}
finally {
    foreach ($k in $wlFnWas.Keys) { Set-Item "function:$k" $wlFnWas[$k] }
    $script:ChatqQueueDir = $wlQueueWas
    $script:ChatqAskSent = $wlSentWas
    $script:ChatqForeground = $wlFgWas
    Remove-Item -LiteralPath $script:ChatqStopPath -Force -EA SilentlyContinue
    Restore-TestFile $script:ChatqWakePath $wlWake
}
$wlWant = 'pass', "log: a.json, b.json: the id 'd' does not find one job - left queued, not run, until that is put right",
    "log: blank.json: the id ' ' does not find one job - left queued, not run, until that is put right", 'block #4', 'run #4', 'pass', 'wait', 'pass', 'wait', 'log: stop requested'
$wlLostKept = @($wlLostBefore.Keys | Where-Object { [System.IO.File]::ReadAllText((Join-Path $wlLostDir $_), $utf8) -cne $wlLostBefore[$_] })
Check 'a queued job its own id does not find (an id two files hold, a blank id): passed over, each named once in watcher.log, its files untouched, the next job run, and the passes after wait' (
    ($script:wlSeq -join ' | ') -ceq ($wlWant -join ' | ') -and $wlLostKept.Count -eq 0) "$($script:wlSeq -join ' | ') / changed: $($wlLostKept -join ', ')"
Remove-Item -LiteralPath $wlLostDir -Recurse -Force -EA SilentlyContinue

# The -Now wake and a job's own file. Three queued jobs, each waiting out a
# deferral: two files sharing the id 'd' (a.json, d.json - d.json is the one
# <id>.json names), and a job 'm' in copy-of-m.json, which no <id>.json holds.
# The wake leaves both twins' files as they are (the id finds neither, and a
# write by id would put one over the other) and clears m's deferral in the
# file it was read from, where the pick then ends it too; no m.json is made.
# chatqd: native/crates/chatqd/src/watch/timers_replay.rs, jobs.rs.
$wnDir = Join-Path $sb 'wake-queue'
$null = New-Item -ItemType Directory -Path $wnDir -Force
$wnLater = (Get-Date).AddHours(12).ToUniversalTime().ToString('o')
$wnFiles = [ordered]@{ 'a.json' = @('d', 1); 'd.json' = @('d', 2); 'copy-of-m.json' = @('m', 3) }
foreach ($k in $wnFiles.Keys) {
    $wnL = $wnFiles[$k]
    $wnJ = [ordered]@{ id = $wnL[0]; seq = $wnL[1]; state = 'queued'; kind = 'prompt'; title = "chat $($wnL[1])"; createdAt = "2026-10-15T08:0$($wnL[1]):00.0000000Z"; provider = 'claude'; history = @(); deferUntil = $wnLater }
    [System.IO.File]::WriteAllText((Join-Path $wnDir $k), ($wnJ | ConvertTo-Json -Depth 4), $utf8)
}
$wnBefore = @{}
foreach ($k in 'a.json', 'd.json') { $wnBefore[$k] = [System.IO.File]::ReadAllText((Join-Path $wnDir $k), $utf8) }
$wlFnWas = @{}
foreach ($k in 'Restore-ChatqWatchState', 'Repair-ChatqInterrupted', 'Test-ChatqHeldWaiting', 'Test-ChatqReplyOpen', 'Invoke-ChatqWatchAutoScan', 'Clear-ChatqStrayFiles', 'Update-ChatqBlock',
    'Invoke-ChatqPick', 'Send-ChatqUsageSoon', 'Set-ChatqKeepAwake', 'Save-ChatqWatchState', 'Write-ChatqBoard', 'Write-ChatqWatchLog', 'Wait-ChatqUntil') { $wlFnWas[$k] = (Get-Item "function:$k").ScriptBlock }
$wlQueueWas = $script:ChatqQueueDir
$wlSentWas = $script:ChatqAskSent
$wlFgWas = $script:ChatqForeground
$wlWake = Read-TestFile $script:ChatqWakePath
$script:wlSeq = New-Object System.Collections.Generic.List[string]
$script:wlPass = 0
try {
    $script:ChatqQueueDir = $wnDir
    $script:ChatqAskSent = @{}
    Remove-Item -LiteralPath $script:ChatqStopPath -Force -EA SilentlyContinue
    [System.IO.File]::WriteAllText($script:ChatqWakePath, 'now', $utf8)
    Set-Item function:Restore-ChatqWatchState { param($W) $false }
    Set-Item function:Repair-ChatqInterrupted { }
    Set-Item function:Test-ChatqHeldWaiting {
        $script:wlPass++
        if ($script:wlPass -gt 3) { throw 'the loop went round more than 3 times' }
        $script:wlSeq.Add('pass')
        if ($script:wlPass -eq 2) { Set-Content -LiteralPath $script:ChatqStopPath -Value 'stop' -Encoding ASCII }
        $false
    }
    Set-Item function:Test-ChatqReplyOpen { param($Cfg) $false }
    Set-Item function:Invoke-ChatqWatchAutoScan { param($W) 0 }
    Set-Item function:Clear-ChatqStrayFiles { @() }
    Set-Item function:Update-ChatqBlock { param($W, $Job) }
    Set-Item function:Invoke-ChatqPick {
        param($W, $Job)
        $j = Find-ChatqJob $Job.id -Exact
        if (-not $j -or $j.state -ne 'queued') { $script:wlSeq.Add("pick #$($Job.seq): not found"); return }
        $script:wlSeq.Add("run #$($j.seq)")
        Set-ChatqProp $j 'state' 'done'
        $null = Save-ChatqJob $j -Existing
    }
    Set-Item function:Send-ChatqUsageSoon { param($W, $Queued) $null }
    Set-Item function:Set-ChatqKeepAwake { param([bool]$On) }
    Set-Item function:Save-ChatqWatchState { param($W) }
    Set-Item function:Write-ChatqBoard { }
    Set-Item function:Write-ChatqWatchLog { param([string]$Text) if ($Text -notmatch '^watcher \d+ (started|stopped)') { $script:wlSeq.Add("log: $Text") } }
    Set-Item function:Wait-ChatqUntil { param([datetime]$When) $script:wlSeq.Add('wait') }
    Invoke-ChatqWatchLoop -Foreground *> $null
}
finally {
    foreach ($k in $wlFnWas.Keys) { Set-Item "function:$k" $wlFnWas[$k] }
    $script:ChatqQueueDir = $wlQueueWas
    $script:ChatqAskSent = $wlSentWas
    $script:ChatqForeground = $wlFgWas
    Remove-Item -LiteralPath $script:ChatqStopPath -Force -EA SilentlyContinue
    Restore-TestFile $script:ChatqWakePath $wlWake
}
$wnKept = @($wnBefore.Keys | Where-Object { [System.IO.File]::ReadAllText((Join-Path $wnDir $_), $utf8) -cne $wnBefore[$_] })
Check 'the -Now wake: a duplicated id is not written over its twin''s file - neither copy is touched' ($wnKept.Count -eq 0) "changed: $($wnKept -join ', ')"
$wnM = Get-Content -LiteralPath (Join-Path $wnDir 'copy-of-m.json') -Raw | ConvertFrom-Json
Check 'the -Now wake: a job in a file not named for it has its deferral cleared and its run saved in that file, and no <id>.json is made' (
    $null -eq $wnM.deferUntil -and $wnM.state -eq 'done' -and -not (Test-Path -LiteralPath (Join-Path $wnDir 'm.json')) -and (@($script:wlSeq | Where-Object { $_ -like 'run #*' }) -join ',') -ceq 'run #3') "$($wnM.deferUntil) $($wnM.state) / $($script:wlSeq -join ' | ')"
Remove-Item -LiteralPath $wnDir -Recurse -Force -EA SilentlyContinue

# chatq -Every: a prompt that repeats (ConvertFrom-ChatqEvery, Get-ChatqEveryNext
# and Add-ChatqRepeat, which Complete-ChatqJob calls as a repeating job ends)
Section 'recurring jobs'
$evOk = [ordered]@{
    '2h' = '2h|120'; '90M' = '90m|90'; ' 15m ' = '15m|15'; '02h' = '2h|120'; 'DAILY 9:05' = 'daily 09:05|'; 'Weekdays 09:00' = 'weekdays 09:00|'
    'thu,MON 09:00' = 'mon,thu 09:00|'; 'sat 23:59' = 'sat 23:59|'; 'mon, mon ,fri 00:00' = 'mon,fri 00:00|'
}
$evBadAccept = @(foreach ($k in $evOk.Keys) {
        $r = try { ConvertFrom-ChatqEvery $k } catch { $null }
        $want = $evOk[$k] -split '\|'
        if (-not $r -or $r.Text -ne $want[0] -or ($want[1] -and $r.Minutes -ne [int]$want[1])) { "'$k'" }
    })
Check 'the -Every grammar takes 2h, 90m, daily, weekdays and a day list - any case, normalised' ($evBadAccept.Count -eq 0) ($evBadAccept -join ' ')
$evRefused = @(foreach ($k in '', 'hourly', '10m', '14m', '0h', '2d', '2.5h', 'daily', 'daily 24:00', 'daily 09:60', 'monday 09:00', 'foo 09:00', 'mon,xyz 09:00', '09:00', 'every 2h') {
        $thrown = try { $null = ConvertFrom-ChatqEvery $k; $false } catch { $true }
        if (-not $thrown) { "'$k'" }
    })
Check 'anything else is refused: under 15 minutes, a bad time, a bad day, no time' ($evRefused.Count -eq 0) ($evRefused -join ' ')
$evMsg = try { ConvertFrom-ChatqEvery '10m' } catch { $_.Exception.Message }
$evMsgX = try { ConvertFrom-ChatqEvery 'x' } catch { $_.Exception.Message }
Check 'a refusal says what is allowed' ($evMsg -eq "-Every '10m': 15 minutes is the shortest" -and $evMsgX -like '*use 2h or 90m*weekdays 09:00*mon,thu 09:00') "$evMsg / $evMsgX"

$evFri = [datetime]::new(2026, 12, 4, 10, 0, 0)
$evNext = {
    param($s, $after)
    (Get-ChatqEveryNext (ConvertFrom-ChatqEvery $s) $after).ToString('ddd yyyy-MM-dd HH:mm', [System.Globalization.CultureInfo]::InvariantCulture)
}
$evGot = [ordered]@{
    interval = & $evNext '2h' $evFri
    intervalMinutes = & $evNext '90m' $evFri
    dailyBefore = & $evNext 'daily 11:30' $evFri
    dailyAfter = & $evNext 'daily 09:00' $evFri
    dailyAtTime = & $evNext 'daily 10:00' $evFri
    weekdaysFri = & $evNext 'weekdays 09:00' $evFri
    weekdaysFriEarly = & $evNext 'weekdays 11:00' $evFri
    weekdaysSat = & $evNext 'weekdays 09:00' $evFri.AddDays(1)
    listMonThuFromThu = & $evNext 'mon,thu 09:00' ([datetime]::new(2026, 12, 3, 10, 0, 0))
    listWrap = & $evNext 'mon,thu 09:00' ([datetime]::new(2026, 12, 7, 10, 0, 0))
    listSameDay = & $evNext 'fri 12:00' $evFri
    listWeekAhead = & $evNext 'fri 09:00' $evFri
}
$evWant = [ordered]@{
    interval = 'Fri 2026-12-04 12:00'; intervalMinutes = 'Fri 2026-12-04 11:30'; dailyBefore = 'Fri 2026-12-04 11:30'; dailyAfter = 'Sat 2026-12-05 09:00'
    dailyAtTime = 'Sat 2026-12-05 10:00'; weekdaysFri = 'Mon 2026-12-07 09:00'; weekdaysFriEarly = 'Fri 2026-12-04 11:00'; weekdaysSat = 'Mon 2026-12-07 09:00'
    listMonThuFromThu = 'Mon 2026-12-07 09:00'; listWrap = 'Thu 2026-12-10 09:00'; listSameDay = 'Fri 2026-12-04 12:00'; listWeekAhead = 'Fri 2026-12-11 09:00'
}
$evWrong = @($evWant.Keys | Where-Object { $evGot[$_] -ne $evWant[$_] } | ForEach-Object { "$_ $($evGot[$_]) (want $($evWant[$_]))" })
Check 'the next time after a fixed one: interval, daily before and after, a weekend skipped, a day list wrapping into next week' ($evWrong.Count -eq 0 -and $evFri.DayOfWeek -eq 'Friday') ($evWrong -join '; ')

# chatq -Every queues the job with every and the schedule's next time
$evHad = { $h = @{}; foreach ($x in @(Get-ChatqJobs)) { $h[[string]$x.id] = $true }; $h }
$evNewJob = { param($had) @(Get-ChatqJobs | Where-Object { -not $had[[string]$_.id] })[-1] }
$h0 = & $evHad
$evSay = Lock-Queue { chatq 'card redesign' -Prompt 'weekly digest' -Every 'Weekdays 09:00' -Mode plan -Model sonnet 6>&1 | Out-String -Width 400 }
$evAfter = Get-Date
$ev1 = & $evNewJob $h0
$ev1Fields = ($ev1.PSObject.Properties | ForEach-Object Name) -join ','
Check 'chatq -Every queues a job with every, for the next weekday 09:00, after the 44 keys it always had' (
    $ev1 -and $ev1.every -eq 'weekdays 09:00' -and $ev1Fields -like '*,sandboxUnknown,every' -and
    (ConvertTo-ChatqDate $ev1.notBefore) -eq (Get-ChatqEveryNext (ConvertFrom-ChatqEvery 'weekdays 09:00') $evAfter.AddSeconds(-5)) -and (ConvertTo-ChatqDate $ev1.notBefore) -gt $evAfter.AddSeconds(-5)) "$($ev1.every) $($ev1.notBefore) $ev1Fields"
Check 'it says so: the schedule and how to stop it' ($evSay -match "queued #$($ev1.seq)\b" -and $evSay -match "repeats weekdays 09:00 - chatqrm $($ev1.seq) or chatqrun -Stop ends the series") $evSay
$evList = (Write-ChatqList 6>&1 | Out-String -Width 400)
Check 'chatqlist shows the repeat under the row' ($evList -match 'repeats weekdays 09:00') $evList

$h0 = & $evHad
$null = Lock-Queue { chatq 'card redesign' -Prompt 'every two hours' -Every 2h *> $null }
$ev2 = & $evNewJob $h0
$h0 = & $evHad
$null = Lock-Queue { chatq 'card redesign' -Prompt 'in half an hour' -Every 'daily 09:00' -In 30m *> $null }
$ev3 = & $evNewJob $h0
Check 'an interval first runs one interval from now; -In or -At put the first run where they say' (
    $ev2.every -eq '2h' -and [math]::Abs(((ConvertTo-ChatqDate $ev2.notBefore) - (Get-Date).AddHours(2)).TotalSeconds) -lt 60 -and
    $ev3.every -eq 'daily 09:00' -and [math]::Abs(((ConvertTo-ChatqDate $ev3.notBefore) - (Get-Date).AddMinutes(30)).TotalSeconds) -lt 60) "$($ev2.notBefore) $($ev3.notBefore)"
foreach ($x in $ev2, $ev3) { $null = Remove-ChatqJob $x 'test' }

# refusals queue nothing
$evJobs0 = @(Get-ChatqJobs).Count
$evRef = foreach ($a in @{ New = $sb }, @{ Continue = $true }, @{ Attach = @($pFw) }, @{ Paste = $true }) {
    Lock-Queue { chatq 'card redesign' -Prompt 'x' -Every 2h @a 6>&1 | Out-String -Width 400 }
}
$evBad = Lock-Queue { chatq 'card redesign' -Prompt 'x' -Every 'sometimes' 6>&1 | Out-String -Width 400 }
# chatq <n> only opens a queued prompt: a schedule typed after it was dropped
# without a word, so it is refused, and no editor tab opens. ev1 is queued.
$evEd = ${function:Invoke-ChatqEditor}
$script:EvOpened = 0
${function:Invoke-ChatqEditor} = { param($Path, [switch]$NoWait) $script:EvOpened++ }
try { $evNum = Lock-Queue { chatq $ev1.seq -Every 2h 6>&1 | Out-String -Width 400 } } finally { ${function:Invoke-ChatqEditor} = $evEd }
Check 'chatq <n> -Every is refused, as -WhenSpare is there: said, nothing opened, the job left as it was' (
    $evNum -like "*-Every is for a job being queued - chatq $($ev1.seq) only opens one; nothing changed*" -and $script:EvOpened -eq 0 -and
    (Find-ChatqJob $ev1.id).every -eq 'weekdays 09:00' -and @(Get-ChatqJobs).Count -eq $evJobs0) "$($script:EvOpened) $evNum"
$evShort = Lock-Queue { chatq 'card redesign' -Prompt 'x' -Every '5m' 6>&1 | Out-String -Width 400 }
Check 'chatq -Every is refused with -New, -Continue, -Attach and -Paste, and for a bad schedule: said in a line, nothing queued' (
    @($evRef | Where-Object { $_ -like '*-Every repeats a prompt for an existing chat - not with -New, -Continue, -Attach or -Paste; nothing queued*' }).Count -eq 4 -and
    $evBad -like "*-Every 'sometimes': use 2h or 90m*nothing queued*" -and $evShort -like "*-Every '5m': 15 minutes is the shortest - nothing queued*" -and @(Get-ChatqJobs).Count -eq $evJobs0) "$($evRef -join ' | ') / $evBad / $evShort"

# a run ends: done queues the next copy, in the same chat with the same prompt, mode and model
$h0 = & $evHad
Complete-ChatqJob (Find-ChatqJob $ev1.id) 'done' ([pscustomobject]@{ kind = 'done' }) 'finished'
$ev1b = & $evNewJob $h0
$evLog = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'jobs.log'), $utf8)
$evDone = Find-ChatqJob $ev1.id
$evFrom = Get-Date
$evNb = ConvertTo-ChatqDate $ev1.notBefore
if ($evNb -gt $evFrom) { $evFrom = $evNb }
$evExp = Get-ChatqEveryNext (ConvertFrom-ChatqEvery 'weekdays 09:00') $evFrom
Check 'a repeating job ending done queues its next copy: same chat, prompt, mode, model, the weekday 09:00 after its own' (
    $ev1b -and $evDone.state -eq 'done' -and $ev1b.state -eq 'queued' -and $ev1b.sessionId -eq $ev1.sessionId -and (Read-ChatqPrompt $ev1b) -eq 'weekly digest' -and
    $ev1b.mode -eq 'plan' -and $ev1b.runModel -eq 'sonnet' -and $ev1b.every -eq 'weekdays 09:00' -and $ev1b.provider -eq $ev1.provider -and
    (ConvertTo-ChatqDate $ev1b.notBefore) -eq $evExp -and $evDone.repeatNext -eq $ev1b.id) "$($ev1b.notBefore) want $evExp"
Check 'and logs it in jobs.log' ($evLog -match "#$($ev1.seq) repeats: queued #$($ev1b.seq) for (\w{3} )?\d\d:\d\d") (($evLog -split "`n" | Select-Object -Last 3) -join ' | ')

# the same job ending again while its copy waits starts no second series
Add-ChatqRepeat (Find-ChatqJob $ev1.id) 'finished'
Check 'a job that ends again while its copy is still open queues no second one' (@(Get-ChatqJobs | Where-Object { $_.every -and $_.state -eq 'queued' -and $_.sessionId -eq $ev1.sessionId }).Count -eq 1)

# a missed slot runs late, once: the copy is the next one after now, not one per slot missed
$ev1c = Find-ChatqJob $ev1b.id
Set-ChatqProp $ev1c 'notBefore' ((Get-Date).AddDays(-3).ToUniversalTime().ToString('o'))
$null = Save-ChatqJob $ev1c
$h0 = & $evHad
Complete-ChatqJob $ev1c 'failed' ([pscustomobject]@{ kind = 'failed'; reason = 'boom' }) 'boom'
$ev1d = & $evNewJob $h0
$evExp2 = Get-ChatqEveryNext (ConvertFrom-ChatqEvery 'weekdays 09:00') (Get-Date)
Check 'a run three days late, ending failed, queues one copy for the next slot from now' (
    $ev1d -and $ev1d.state -eq 'queued' -and (ConvertTo-ChatqDate $ev1d.notBefore) -eq $evExp2 -and (Find-ChatqJob $ev1c.id).state -eq 'failed' -and (Find-ChatqJob $ev1c.id).repeatNext -eq $ev1d.id) "$($ev1d.notBefore) want $evExp2"

# the first run, run again by chatqrun: its own copy has ended, but a newer one waits
$h0 = & $evHad
Add-ChatqRepeat (Find-ChatqJob $ev1.id) 'finished'
Check 'an older run ending again while a newer copy of its series waits queues no second series' (-not (& $evNewJob $h0) -and
    @(Get-ChatqJobs | Where-Object { $_.every -and $_.state -eq 'queued' -and $_.sessionId -eq $ev1.sessionId }).Count -eq 1)

# cancelled ends the series; so does chatqrm on the waiting copy; and a chat that is gone
$ev1e = Find-ChatqJob $ev1d.id
$h0 = & $evHad
Complete-ChatqJob $ev1e 'failed' ([pscustomobject]@{ kind = 'failed'; reason = 'cancelled' }) 'cancelled'
Check 'a cancelled run (chatqrun -Stop) queues no copy' (-not (& $evNewJob $h0) -and (Find-ChatqJob $ev1e.id).state -eq 'failed' -and -not (Find-ChatqJob $ev1e.id).repeatNext)

# the copy a chatqd that died owed (data/native/repeat-<id>.json) is made at
# this watcher's start too; a note whose copy was made after all makes none
$evNote = Get-ChatqNativeFile "repeat-$($ev1e.id).json"
$evNativeWas = Test-Path -LiteralPath (Split-Path -Parent $evNote)
New-ChatqDir (Split-Path -Parent $evNote)
$evOwed = Find-ChatqJob $ev1e.id
Set-ChatqProp $evOwed 'result' ([pscustomobject]@{ kind = 'done' })
$null = Save-ChatqJob $evOwed
[System.IO.File]::WriteAllText($evNote, ('{"id":"' + $ev1e.id + '","why":"finished","next":""}'), $utf8)
$h0 = & $evHad
Add-ChatqRepeatOwed
$evMade = & $evNewJob $h0
$evNoteGone = -not (Test-Path -LiteralPath $evNote)
$null = Remove-ChatqJob $evMade 'test'
[System.IO.File]::WriteAllText($evNote, ('{"id":"' + $ev1e.id + '","why":"finished","next":""}'), $utf8)
$h0 = & $evHad
Add-ChatqRepeatOwed
Check 'the next copy a dead chatqd owed is made once, and a note left after it was made and removed makes no other' (
    $evMade -and $evMade.every -eq 'weekdays 09:00' -and $evNoteGone -and -not (& $evNewJob $h0) -and -not (Test-Path -LiteralPath $evNote)) "$($evMade.id) $evNoteGone"
# a tool with no chatqd has no data/native, and the launch checks count on it
if (-not $evNativeWas) { Remove-Item -LiteralPath (Split-Path -Parent $evNote) -Recurse -Force }

$h0 = & $evHad
$null = Lock-Queue { chatq 'card redesign' -Prompt 'to be removed' -Every 'daily 09:00' *> $null }
$ev4 = & $evNewJob $h0
$h0 = & $evHad
$null = Remove-ChatqJob $ev4 'test'
Check 'chatqrm on the waiting copy removes it, and nothing takes its place' (-not (Find-ChatqJob $ev4.id) -and -not (& $evNewJob $h0))
# run early from the console's When: a clock schedule skips the slot it left, an interval counts from now
$evEarly = @(foreach ($sched in 'daily 09:00', '2h') {
        $h0 = & $evHad
        $null = Lock-Queue { chatq 'card redesign' -Prompt 'run early' -Every $sched *> $null }
        $ev6 = & $evNewJob $h0
        $evSlot = ConvertTo-ChatqDate $ev6.notBefore
        $evSet = Set-ChatqJobWhen $ev6 'now'
        $h0 = & $evHad
        Complete-ChatqJob (Find-ChatqJob $ev6.id) 'done' ([pscustomobject]@{ kind = 'done' }) 'finished'
        $ev6b = & $evNewJob $h0
        $evGotNb = ConvertTo-ChatqDate $ev6b.notBefore
        $evWantNb = Get-ChatqEveryNext (ConvertFrom-ChatqEvery $sched) $(if ($sched -eq '2h') { Get-Date } else { $evSlot })
        if (-not $evSet.Dropped -or [math]::Abs(($evGotNb - $evWantNb).TotalSeconds) -gt 60) { "$sched`: $evGotNb want $evWantNb" }
        $null = Remove-ChatqJob $ev6b 'test'
    })
Check 'a repeating job run early by Now is not sent again at the slot it left' ($evEarly.Count -eq 0) ($evEarly -join ' | ')
$h0 = & $evHad
$null = Lock-Queue { chatq 'card redesign' -Prompt 'chat vanishes' -Every 'daily 09:00' *> $null }
$ev5 = & $evNewJob $h0
$ev5g = Find-ChatqJob $ev5.id
Set-ChatqProp $ev5g 'sessionId' 'deadbeef-0000-0000-0000-000000000000'
Set-ChatqProp $ev5g 'path' (Join-Path $sb 'no-such.jsonl')
$h0 = & $evHad
Complete-ChatqJob $ev5g 'done' ([pscustomobject]@{ kind = 'done' }) 'finished'
$evLog = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'jobs.log'), $utf8)
Check 'a chat that is gone ends the series, and says so' (-not (& $evNewJob $h0) -and $evLog -match "#$($ev5.seq) repeats: not queued - its chat or its prompt is gone")
$ev6 = New-TestJob 'card redesign' 'no every'
$h0 = & $evHad
Complete-ChatqJob (Find-ChatqJob $ev6.id) 'done' ([pscustomobject]@{ kind = 'done' }) 'finished'
Check 'a job with no every ends as it always did: no copy' (-not (& $evNewJob $h0))

# the end that -Existing reports: still true, and the copy goes in
$h0 = & $evHad
$null = Lock-Queue { chatq 'card redesign' -Prompt 'existing' -Every 'mon,thu 09:00' *> $null }
$ev7 = & $evNewJob $h0
$h0 = & $evHad
$evSaved = Complete-ChatqJob (Find-ChatqJob $ev7.id) 'done' ([pscustomobject]@{ kind = 'done' }) 'finished' -Existing
Check 'Complete-ChatqJob -Existing still says it ended the job, and queues the copy' ($evSaved -eq $true -and (& $evNewJob $h0).every -eq 'mon,thu 09:00') "$evSaved"

# help and the cheat sheets
$evHelp = Get-Help chatq -Parameter Every
$evSheet = (Write-ChatqCheatSheet 6>&1 | Out-String -Width 400)
$evChat = (chat 6>&1 | Out-String -Width 400)
Check 'chatq has -Every in its help, an example, and both cheat sheets' (
    $evHelp -and ($evHelp.description.Text -join ' ') -like '*weekdays*' -and ((Get-Help chatq -Examples) | Out-String) -like "*-Every 'weekdays 09:00'*" -and
    $evSheet -match '-Every 2h\|daily 09:00' -and $evChat -match '-Every 2h\|daily 09:00') $evSheet
foreach ($x in @(Get-ChatqJobs | Where-Object { $_.every -or $_.id -eq $ev6.id })) { $null = Remove-ChatqJob $x 'test' }

# The started alert's text is read from the prompt as the run sends it, its
# attachment footer and Codex's image note on the end: Invoke-ChatqJob's
# $onStart reads $prompt up the call stack, and finds Invoke-ChatqRun's
# $Prompt, not Invoke-ChatqJob's own. Only a prompt whose own lines are all
# blank shows it - its First then comes from the footer. A queued prompt is
# trimmed (Read-ChatqPrompt), so no job reaches that, and this goes straight
# at Invoke-ChatqRun with $onStart's own line.
$bpDir = Join-Path $sb 'blank-prompt-src'
$null = New-Item -ItemType Directory -Path $bpDir -Force
$bpPng = Join-Path $bpDir 'shot.png'
[System.IO.File]::WriteAllBytes($bpPng, [byte[]](0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3))
$bpTxt = Join-Path $bpDir 'notes.txt'
[System.IO.File]::WriteAllText($bpTxt, 'the notes', $utf8)
$bpBoth = @(Get-Item -LiteralPath $bpPng, $bpTxt)
$bpImg = @(Get-Item -LiteralPath $bpPng)
$bpOnStart = {
    param($st)
    $script:BpFirst.Add([string](Get-ChatqPromptStats $prompt).First)
}
$bpRun = {
    param($RunJob, $RunFiles)
    $script:BpFirst = [System.Collections.Generic.List[string]]::new()
    $prompt = 'the caller''s own'
    $o = Invoke-ChatqRun $RunJob "  `n`n   " $null $bpOnStart -Files $RunFiles -Carry ([pscustomobject]@{ Ultracode = $false; Effort = $null })
    [pscustomobject]@{ First = ($script:BpFirst -join '|'); Kind = $o.kind }
}
$env:FAKE_RECORD = $rec
$bpCl = New-TestJob 'card redesign' 'blank prompt, claude'
$bpCx = New-TestJob 'Codex gitignore thread' 'blank prompt, codex'
$bpA = & $bpRun (Find-ChatqJob $bpCl.id -Exact) $bpBoth
$bpB = & $bpRun (Find-ChatqJob $bpCl.id -Exact) @()
$env:FAKE_SCENARIO = Join-Path $here 'fixtures\stream\codex-done.jsonl'
try {
    $bpC = & $bpRun (Find-ChatqJob $bpCx.id -Exact) $bpImg
    $bpD = & $bpRun (Find-ChatqJob $bpCx.id -Exact) $bpBoth
}
finally { Remove-Item env:FAKE_SCENARIO -EA SilentlyContinue }
Check 'the started alert of an all-blank prompt: its First is the attachment footer''s first line (Claude), Codex''s image note or footer, and nothing with no files' (
    $bpA.First -eq 'Attached files - read each one:' -and $bpB.First -eq '' -and
    $bpC.First -eq '(1 image is attached to this message.)' -and $bpD.First -eq 'Attached files - read each one:' -and
    $bpA.Kind -eq 'done' -and $bpC.Kind -eq 'done' -and $bpD.Kind -eq 'done') "$($bpA | ConvertTo-Json -Compress) $($bpB | ConvertTo-Json -Compress) $($bpC | ConvertTo-Json -Compress) $($bpD | ConvertTo-Json -Compress)"
foreach ($bpJ in $bpCl, $bpCx) { $null = Remove-ChatqJob (Find-ChatqJob $bpJ.id -Exact) 'test' }

# Invoke-ChatqJob as its four functions:
# Start-ChatqJobRun, Invoke-ChatqJobProcess, Send-ChatqRunStarted and
# Complete-ChatqJobRun, called in Invoke-ChatqJob's order, end where the one
# function did - and a start that hands no plan back writes 'ended' itself.
$sjW = New-ChatqWatchState
$sjStates = [System.Collections.Generic.List[object]]::new()
$sjPhases = { @($sjStates | ForEach-Object { $_.Phase }) -join ',' }
$sjSeamWas = $script:ChatRunStateSeam
$script:ChatRunStateSeam = { param($s) $sjStates.Add([pscustomobject]@{ Phase = $s.phase; State = $s.state }) }
$env:FAKE_RECORD = $rec
$sjAt = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Length
$sjJ = New-TestJob 'card redesign' 'the four functions'
# the jobs of the cases below, made before any stub is in place
$sjJo = New-TestJob 'card redesign' 'no cli here'
$sjJc = New-TestJob 'card redesign' 'cancelled at the start'
$sjJi = New-TestJob 'card redesign' 'a tab in use'
$sjJh = New-TestJob 'card redesign' 'a held liveIdle stop'
$sjStates.Clear()
$sjPlan = Start-ChatqJobRun $sjW (Find-ChatqJob $sjJ.id)
$sjJson = ConvertTo-Json -InputObject (Find-ChatqJob $sjJ.id -Exact) -Depth 12
Check 'Start-ChatqJobRun hands back one plan: the job, the launch, the permit, the cancel path, what the started alert says, and what only the end reads' (
    @($sjPlan).Count -eq 1 -and $sjPlan.Job.id -eq $sjJ.id -and $sjPlan.Id -eq $sjJ.id -and $sjPlan.Provider -eq 'claude' -and $sjPlan.Lane -eq (Get-ChatqLane $sjJ) -and
    -not $sjPlan.Launch.Out -and $sjPlan.Launch.Exe -and $sjPlan.Launch.StdIn -eq 'the four functions' -and $sjPlan.Cancel -eq (Join-Path $script:ChatqQueueDir "$($sjJ.id).cancel") -and
    $sjPlan.Started.What -eq 'the four functions' -and $sjPlan.Started.KeepOut -eq '' -and $sjPlan.Ps.Prompt -eq 'the four functions' -and
    -not $sjPlan.Ps.SendsContinue -and -not $sjPlan.Ps.Fresh -and -not $sjPlan.Ps.WasLive -and -not $sjPlan.Ps.Stale -and
    $sjPlan.Ps.Run.OldProcess -eq 'none' -and $sjPlan.Ps.RunStart -is [datetime] -and $null -eq $sjPlan.Ps.RunLen) "$(@($sjPlan).Count) $($sjPlan | ConvertTo-Json -Depth 3 -Compress)"
# the plan's job is read back from its own JSON first: pwsh turns a timestamp read from the file into a date
# and writes it without a trailing zero, which a string saved in memory keeps
Check 'the plan''s job is the job file as saved: running, its start fields kept, nothing unsaved on it (the native post-run reads the file)' (
    $sjPlan.Job.state -eq 'running' -and [int]$sjPlan.Job.attempts -eq 1 -and (ConvertTo-Json -InputObject (ConvertTo-Json -InputObject $sjPlan.Job -Depth 12 | ConvertFrom-Json) -Depth 12) -eq $sjJson -and
    (& $sjPhases) -eq 'running') "$(& $sjPhases)"
$sjRan = Invoke-ChatqJobProcess $sjW $sjPlan
Check 'Invoke-ChatqJobProcess: one answer with the stream state, the process and no stop - the CLI was started, its init line read and the started alert sent' (
    @($sjRan).Count -eq 1 -and $sjRan.St.Init -and $sjRan.St.Started -and $sjRan.Proc.ExitCode -eq 0 -and $sjRan.ByStop -eq $false -and
    (Find-ChatqJob $sjJ.id -Exact).state -eq 'running') "$(@($sjRan).Count) $($sjRan.St.Init) $($sjRan.St.Started) $($sjRan.Proc.ExitCode)"
Complete-ChatqJobRun $sjW $sjPlan $sjRan
Write-ChatqRunEnded $sjPlan.Job $sjPlan.Ps.Run
$sjDone = Find-ChatqJob $sjJ.id -Exact
$sjAlerts = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Substring($sjAt)
Check 'Complete-ChatqJobRun and the ended write: the job done, the started alert said once with the chat and the prompt''s first line, the done alert after it, ended last' (
    $sjDone.state -eq 'done' -and $null -eq $sjDone.runnerPid -and $null -eq $sjW.current -and
    ([regex]::Matches($sjAlerts, "`tstarted`t").Count) -eq 1 -and $sjAlerts -match "`tstarted`t[^`n]*$([regex]::Escape($sjDone.title))[^`n]*the four functions" -and
    $sjAlerts.IndexOf("`tstarted`t") -lt $sjAlerts.IndexOf("`tdone`t") -and (& $sjPhases) -eq 'running,ended' -and
    $sjStates[-1].State -eq 'done') "$($sjDone.state) | $sjAlerts | $(& $sjPhases)"

# Send-ChatqRunStarted on its own: the mode the CLI said, else the run's own
# (Launch.Mode: a job queued with no -Mode runs as default, and agy's and
# Codex's init lines name none), and the plan's What and KeepOut as start
# made them
$sjFake = [pscustomobject]@{ Job = [pscustomobject]@{ title = 'Some chat' }; Launch = [pscustomobject]@{ Mode = 'default' }; Started = [pscustomobject]@{ What = 'do the thing'; KeepOut = ' | in VS Code' } }
$sjSent = [System.Collections.Generic.List[string]]::new()
$sjAlertFn = ${function:Send-ChatqAlert}
${function:Send-ChatqAlert} = { param($Kind, $Text, $Level, $Job) $sjSent.Add("$Kind|$Text|$Level|$($Job.title)") }
try { Send-ChatqRunStarted $sjFake 'acceptEdits'; Send-ChatqRunStarted $sjFake '' }
finally { ${function:Send-ChatqAlert} = $sjAlertFn }
$sjDot = $script:ChatqDot
Check 'Send-ChatqRunStarted: title, mode, what and keep-out in the one started alert - the CLI''s mode first, the run''s own (default for a job with no mode) when it said none' (
    $sjSent.Count -eq 2 -and $sjSent[0] -eq "started|Some chat $sjDot acceptEdits $sjDot do the thing | in VS Code|0|Some chat" -and
    $sjSent[1] -eq "started|Some chat $sjDot default $sjDot do the thing | in VS Code|0|Some chat") ($sjSent -join ' ## ')

# Send-ChatqRunQuiet on its own; when it is sent is the timers vector's in-run rows
$sjQuiet = [pscustomobject]@{ Job = [pscustomobject]@{ title = 'Some chat'; seq = 7 } }
$sjSent.Clear()
$sjLogFn = ${function:Write-ChatqWatchLog}
${function:Send-ChatqAlert} = { param($Kind, $Text, $Level, $Job, [switch]$Quick) $sjSent.Add("$Kind|$Text|$Level|$($Job.title)|$Quick") }
${function:Write-ChatqWatchLog} = { param($Text) $sjSent.Add($Text) }
try { Send-ChatqRunQuiet $sjQuiet }
finally { ${function:Send-ChatqAlert} = $sjAlertFn; ${function:Write-ChatqWatchLog} = $sjLogFn }
Check 'Send-ChatqRunQuiet: one waiting alert about the job, quick, and a line in the watcher''s log' (
    $sjSent.Count -eq 2 -and $sjSent[0] -eq "waiting|Some chat $sjDot quiet for 45 min, still running|1|Some chat|True" -and
    $sjSent[1] -eq '#7 quiet for 45 min, still running') ($sjSent -join ' ## ')

# A launch that refused (no CLI): nothing runs, and the end is the failure the launch named
$sjFindFn = ${function:Find-ChatqExe}
${function:Find-ChatqExe} = { param($Provider) $null }
try {
    $sjStates.Clear()
    $sjPlanO = Start-ChatqJobRun $sjW (Find-ChatqJob $sjJo.id)
    $sjRanO = Invoke-ChatqJobProcess $sjW $sjPlanO
    Complete-ChatqJobRun $sjW $sjPlanO $sjRanO
    Write-ChatqRunEnded $sjPlanO.Job $sjPlanO.Ps.Run
}
finally { ${function:Find-ChatqExe} = $sjFindFn }
$sjDoneO = Find-ChatqJob $sjJo.id -Exact
Check 'a launch the CLI finder refused: the plan holds its outcome, Invoke-ChatqJobProcess runs nothing, and the job fails with the launch''s reason' (
    $sjPlanO.Launch.Out.kind -eq 'failed' -and $null -eq $sjRanO.Proc -and $sjRanO.ByStop -eq $false -and -not $sjRanO.St.Init -and
    $sjDoneO.state -eq 'failed' -and $sjDoneO.result.reason -like 'no claude CLI found*' -and (& $sjPhases) -eq 'running,ended') "$($sjDoneO.state) $($sjDoneO.result.reason) $(& $sjPhases)"

# A start that hands no plan back writes 'ended' itself: a cancel at the start,
# a tab in use at the handover, a held liveIdle stop. Stubs where the chat's
# windows would answer; the cancel is written from inside the start, as
# chatqcancel's is by a second process.
$sjFns = 'Test-ChatqUserAway', 'Get-ChatqLiveSessions', 'Resolve-ChatqLiveAction', 'Stop-ChatIdleProcess', 'Test-ChatqHandoverOn', 'Invoke-ChatqHandover'
$sjWas = @{}
foreach ($k in $sjFns) { $sjWas[$k] = (Get-Item "function:$k").ScriptBlock }
$script:SjCancel = $null
$script:SjCancelDone = $false
$script:SjHandover = $false
$script:SjHand = $false
${function:Test-ChatqUserAway} = { param($cfg) if ($script:SjCancel -and -not $script:SjCancelDone) { $script:SjCancelDone = $true; Save-ChatqText $script:SjCancel 'cancel' }; $false }
${function:Get-ChatqLiveSessions} = { param([string]$ConfigDir, [switch]$RegistryOnly) @() }
${function:Resolve-ChatqLiveAction} = { param($Job, $Live) if ($script:SjHand) { @{ Action = 'stop'; Live = @() } } else { @{ Action = 'run'; Live = @() } } }
${function:Stop-ChatIdleProcess} = {
    param($SessionId, $Transcript, $ConfigDir, $Live, [switch]$JudgeOnly)
    if ($JudgeOnly) { [pscustomobject]@{ OldProcess = 'live'; HostPids = @(4242); Stopped = @() } }
    else { [pscustomobject]@{ OldProcess = 'held'; HostPids = @(4242); Stopped = @() } }
}
${function:Test-ChatqHandoverOn} = { param($cfg) $script:SjHandover }
${function:Invoke-ChatqHandover} = { param($Job, $Act, $Run) @{ Result = 'in-use'; Act = @{ Action = 'defer' }; Live = $null } }
$sjStart = {
    param($Made)
    $sjStates.Clear()
    $p = Start-ChatqJobRun $sjW (Find-ChatqJob $Made.id)
    [pscustomobject]@{ Count = @($p).Count; Phases = (& $sjPhases); Ended = $(if ($sjStates.Count) { $sjStates[-1].State } else { $null }); Job = (Find-ChatqJob $Made.id -Exact) }
}
try {
    $script:SjCancel = Join-Path $script:ChatqQueueDir "$($sjJc.id).cancel"
    $sjCc = & $sjStart $sjJc
    $sjCancelLeft = Test-Path -LiteralPath $script:SjCancel
    $script:SjCancel = $null
    $script:SjHand = $true
    $script:SjHandover = $true
    $sjCi = & $sjStart $sjJi
    $script:SjHandover = $false
    $sjCh = & $sjStart $sjJh
}
finally {
    foreach ($k in $sjFns) { Set-Item "function:$k" $sjWas[$k] }
    $script:SjCancel = $null; $script:SjHandover = $false; $script:SjHand = $false
}
Check 'a cancel at the start: no plan, ended written once and last as failed, the cancel file gone, the try not counted' (
    $sjCc.Count -eq 0 -and $sjCc.Phases -eq 'ended' -and $sjCc.Ended -eq 'failed' -and $sjCc.Job.state -eq 'failed' -and $sjCc.Job.result.reason -eq 'cancelled' -and
    -not $sjCancelLeft -and [int]$sjCc.Job.attempts -eq 0) "$($sjCc.Count) $($sjCc.Phases) $($sjCc.Ended) $($sjCc.Job.state) $($sjCc.Job.result.reason) $sjCancelLeft $($sjCc.Job.attempts)"
Check 'a tab in use at the handover: no plan, the job queued again with its try not counted, ended written last as queued' (
    $sjCi.Count -eq 0 -and $sjCi.Phases -eq 'ended' -and $sjCi.Ended -eq 'queued' -and $sjCi.Job.state -eq 'queued' -and [int]$sjCi.Job.attempts -eq 0 -and $sjCi.Job.deferUntil) "$($sjCi.Count) $($sjCi.Phases) $($sjCi.Ended) $($sjCi.Job.state) $($sjCi.Job.attempts)"
Check 'a liveIdle stop that finds the chat held: no plan, queued again, ended written last as queued' (
    $sjCh.Count -eq 0 -and $sjCh.Phases -eq 'ended' -and $sjCh.Ended -eq 'queued' -and $sjCh.Job.state -eq 'queued' -and [int]$sjCh.Job.attempts -eq 0 -and $sjCh.Job.deferUntil) "$($sjCh.Count) $($sjCh.Phases) $($sjCh.Ended) $($sjCh.Job.state) $($sjCh.Job.attempts)"
foreach ($sjX in $sjJ, $sjJo, $sjJc, $sjJi, $sjJh) { $null = Remove-ChatqJob (Find-ChatqJob $sjX.id -Exact) 'test' }
$script:ChatRunStateSeam = $sjSeamWas

# What the run's scriptblocks read, which are not closures: their variables are
# found up the call stack when they run, so a new local of the function that
# holds them would be read by them without a word. The free variables of the
# tick and of OnLine (variables not assigned in the block, not its parameters,
# not $script:/$global:/$env:, not automatic) are the locals named for them,
# and Send-ChatqRunStarted, a function, reads none.
function Get-TestFreeVariables($Ast) {
    $auto = 'true', 'false', 'null', '_', 'PSItem', 'args', 'input', 'PID', 'Error', 'ErrorActionPreference', 'Matches', 'PSScriptRoot', 'Host', 'MyInvocation', 'PSCmdlet', 'StackTrace', 'this', 'ExecutionContext', 'LASTEXITCODE', 'PSBoundParameters'
    $own = @{}
    foreach ($a in $Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] }, $true)) {
        $l = $a.Left
        while ($l -is [System.Management.Automation.Language.ConvertExpressionAst]) { $l = $l.Child }
        if ($l -is [System.Management.Automation.Language.VariableExpressionAst]) { $own[$l.VariablePath.UserPath.ToLowerInvariant()] = $true }
    }
    foreach ($a in $Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.ForEachStatementAst] }, $true)) { $own[$a.Variable.VariablePath.UserPath.ToLowerInvariant()] = $true }
    foreach ($a in $Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.ParameterAst] }, $true)) { $own[$a.Name.VariablePath.UserPath.ToLowerInvariant()] = $true }
    $free = @{}
    foreach ($v in $Ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.VariableExpressionAst] }, $true)) {
        $p = $v.VariablePath
        if (-not $p.IsUnscopedVariable) { continue }
        $n = $p.UserPath.ToLowerInvariant()
        if ($n -in $auto -or $own.ContainsKey($n)) { continue }
        $free[$p.UserPath] = $true
    }
    return (@($free.Keys | Sort-Object) -join ',')
}
$sjFn = (Get-Command Invoke-ChatqJobProcess).ScriptBlock.Ast
$sjBlocks = @($sjFn.FindAll({ param($n) $n -is [System.Management.Automation.Language.ScriptBlockExpressionAst] }, $true))
$sjTick = @($sjBlocks | Where-Object {
        $a = $_.Parent
        $_.Parent -is [System.Management.Automation.Language.CommandExpressionAst] -and $a.Parent -is [System.Management.Automation.Language.AssignmentStatementAst] -and $a.Parent.Left.Extent.Text -eq '$onTick' })
$sjLine = @($sjBlocks | Where-Object {
        $c = $_.Parent
        $c -is [System.Management.Automation.Language.CommandAst] -and $c.CommandElements.IndexOf($_) -gt 0 -and
        $c.CommandElements[$c.CommandElements.IndexOf($_) - 1] -is [System.Management.Automation.Language.CommandParameterAst] -and
        $c.CommandElements[$c.CommandElements.IndexOf($_) - 1].ParameterName -eq 'OnLine' })
$sjFreeTick = if ($sjTick.Count -eq 1) { Get-TestFreeVariables $sjTick[0].ScriptBlock } else { "found $($sjTick.Count)" }
$sjFreeLine = if ($sjLine.Count -eq 1) { Get-TestFreeVariables $sjLine[0].ScriptBlock } else { "found $($sjLine.Count)" }
$sjFreeStarted = Get-TestFreeVariables (Get-Command Send-ChatqRunStarted).ScriptBlock.Ast
Check 'the free variables of the tick, of OnLine and of Send-ChatqRunStarted are the allowed locals, nothing a function up the stack happens to hold' (
    $sjFreeTick -eq 'beat,byStop,cancel,permitRun,Plan,quiet,W' -and $sjFreeLine -eq 'Plan,quiet,st' -and $sjFreeStarted -eq '') "tick [$sjFreeTick] line [$sjFreeLine] started [$sjFreeStarted]"

# --- Antigravity: a run, and the hold on a chat another session has open --------
# The fake CLI takes `-p <prompt> --conversation <id>` (tests/fake-agent.ps1) and
# records its argv, its folder and the API keys it was given. The presence lock
# is held here with a real FileShare.None handle, as Antigravity holds it.
$agRec = Join-Path $sb 'agy-rec'
$agJ = New-TestJob 'Agy beta title' 'agy plain prompt'
Check 'chatq queues an Antigravity chat with its folder and no home of its own' ($agJ.provider -eq 'antigravity' -and $agJ.sessionId -eq $agB -and $agJ.cwd -and -not $agJ.home) "$($agJ.provider) $($agJ.sessionId) $($agJ.cwd) $($agJ.home)"
$agW = New-ChatqWatchState
$agAt = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Length
$env:FAKE_RECORD = $agRec
$env:GEMINI_API_KEY = 'gemini-key-not-for-agy'
$env:GOOGLE_API_KEY = 'google-key-not-for-agy'
try { Invoke-ChatqJob $agW (Find-ChatqJob $agJ.id) }
finally { Remove-Item env:GEMINI_API_KEY, env:GOOGLE_API_KEY, env:FAKE_RECORD -EA SilentlyContinue }
$agJ = Find-ChatqJob $agJ.id -Exact
$agArgv = @([System.IO.File]::ReadAllText((Join-Path $agRec 'argv.txt')) -split "`n")
$agEnv = [System.IO.File]::ReadAllText((Join-Path $agRec 'env.txt'))
$agAlerts = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Substring($agAt)
Check 'an Antigravity run: done, agy''s own argv with the prompt in it, the chat''s folder, the Gemini and Google keys scrubbed' (
    $agJ.state -eq 'done' -and $agArgv[0] -eq '-p' -and $agArgv[1] -eq 'agy plain prompt' -and $agArgv -contains '--output-format' -and $agArgv[[array]::IndexOf($agArgv, '--output-format') + 1] -eq 'stream-json' -and
    $agArgv[[array]::IndexOf($agArgv, '--conversation') + 1] -eq $agB -and $agArgv -notcontains '--mode' -and $agArgv -notcontains '--resume' -and $agArgv -notcontains '--permission-mode' -and
    [System.IO.File]::ReadAllText((Join-Path $agRec 'cwd.txt')) -eq $agJ.cwd -and $agEnv -match '(?m)^GEMINI_API_KEY=\s*$' -and $agEnv -match '(?m)^GOOGLE_API_KEY=\s*$') "$($agJ.state) $($agJ.result.reason) | $($agArgv -join ' ') | $agEnv"
Check 'and its started alert says the prompt''s first line (the prompt rides in argv, stdin empty), then done' (
    $agAlerts -match "`tstarted`t[^`n]*agy plain prompt" -and $agAlerts.IndexOf("`tstarted`t") -lt $agAlerts.IndexOf("`tdone`t")) $agAlerts

# the lock path: from the chat's own transcript, else the home chatq reads chats from
$agLock = Get-ChatqAgyLockPath $agJ
$agOdd = [pscustomobject]@{ sessionId = 'odd-chat'; path = (Join-Path $sb 'elsewhere\transcript.jsonl') }
$agNoPath = [pscustomobject]@{ sessionId = 'no-path-chat'; path = $null }
Check 'the presence lock is <home>\presence\<id>.lock of the home the transcript lives under, else of the home chatq reads' (
    $agLock -eq (Join-Path $agRoot "presence\$agB.lock") -and (Get-ChatqAgyLockPath $agOdd) -eq (Join-Path $script:ChatAgyHome 'presence\odd-chat.lock') -and
    (Get-ChatqAgyLockPath $agNoPath) -eq (Join-Path $script:ChatAgyHome 'presence\no-path-chat.lock')) "$agLock"

# Test-ChatqAgyPresence: no file or folder is free, a handle that shares nothing
# is held, any other refusal (a folder where the file should be) is unsure, and
# its own open is let go at once
$null = New-Item -ItemType Directory -Path (Split-Path $agLock -Parent) -Force
$agFree1 = Test-ChatqAgyPresence $agLock
$agFree2 = Test-ChatqAgyPresence (Join-Path $sb 'no-such-presence-dir\x.lock')
[System.IO.File]::WriteAllText($agLock, '', $utf8)
$agHold = [System.IO.File]::Open($agLock, 'Open', 'ReadWrite', 'None')
try { $agHeld = Test-ChatqAgyPresence $agLock }
finally { $agHold.Dispose() }
$agAfter = Test-ChatqAgyPresence $agLock
$agDirLock = Join-Path $sb 'presence-is-a-folder.lock'
$null = New-Item -ItemType Directory -Path $agDirLock -Force
$agUnsure = Test-ChatqAgyPresence $agDirLock
Check 'Test-ChatqAgyPresence: free with no lock file or no folder, held while another handle shares nothing, free after, unsure on any other refusal' (
    $agFree1 -eq 'free' -and $agFree2 -eq 'free' -and $agHeld -eq 'held' -and $agAfter -eq 'free' -and $agUnsure -eq 'unsure') "$agFree1 $agFree2 $agHeld $agAfter $agUnsure"
Remove-Item -LiteralPath $agDirLock -Force -EA SilentlyContinue

# the hold: a job into a chat another session has open waits, with one alert
# and no run, each look counted - and runs once the session lets go
$agJ2 = New-TestJob 'Agy beta title' 'agy after the session'
$agAt = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Length
$env:FAKE_RECORD = $agRec
Remove-Item -LiteralPath (Join-Path $agRec 'argv.txt') -Force
$agHold = [System.IO.File]::Open($agLock, 'Open', 'ReadWrite', 'None')
try {
    Invoke-ChatqJob $agW (Find-ChatqJob $agJ2.id)
    $agH1 = Find-ChatqJob $agJ2.id -Exact
    Invoke-ChatqJob $agW (Find-ChatqJob $agJ2.id)
    $agH2 = Find-ChatqJob $agJ2.id -Exact
    $agRan = Test-Path -LiteralPath (Join-Path $agRec 'argv.txt')
}
finally { $agHold.Dispose() }
$agHoldAlerts = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Substring($agAt)
$agEta = (Get-ChatqEta @($agH2) @{})[$agH2.id]
Check 'a chat another Antigravity session holds: queued as antigravity-held, looked at again in 60 then 120 s, never run, its try not counted' (
    $agH1.state -eq 'queued' -and $agH1.deferWhy -eq 'antigravity-held' -and [int]$agH1.deferTries -eq 1 -and [int]$agH1.attempts -eq 0 -and
    $agH2.state -eq 'queued' -and $agH2.deferWhy -eq 'antigravity-held' -and [int]$agH2.deferTries -eq 2 -and [int]$agH2.attempts -eq 0 -and -not $agRan -and
    [Math]::Abs(((ConvertTo-ChatqDate $agH1.deferUntil) - (Get-Date)).TotalSeconds - 60) -lt 15 -and [Math]::Abs(((ConvertTo-ChatqDate $agH2.deferUntil) - (Get-Date)).TotalSeconds - 120) -lt 15) "$($agH1.state) $($agH1.deferWhy) $($agH1.deferTries) $($agH2.deferTries) $($agH2.deferUntil) ran=$agRan"
Check 'and says so once - the waiting alert as the hold begins, not at the second look - in words that name the open session' (
    ([regex]::Matches($agHoldAlerts, "`twaiting`t")).Count -eq 1 -and $agHoldAlerts -like '*open in another Antigravity session*' -and $agEta -like '*Antigravity*') "$agHoldAlerts | $agEta"
Invoke-ChatqJob $agW (Find-ChatqJob $agJ2.id)
Remove-Item env:FAKE_RECORD -EA SilentlyContinue
$agJ2 = Find-ChatqJob $agJ2.id -Exact
Check 'once the session lets go the job runs: done, and what it waited for forgotten' (
    $agJ2.state -eq 'done' -and -not $agJ2.deferWhy -and (Test-Path -LiteralPath (Join-Path $agRec 'argv.txt'))) "$($agJ2.state) $($agJ2.deferWhy) $($agJ2.result.reason)"

# a NEW Antigravity chat: its first run has no --conversation, and the id comes
# only from the init line. The job takes it there - not at the end - so a run
# that is cut after init still has the chat it made; the run's own transcript
# is where the chat's path points. FAKE_AGY_NEW is the id the fake run makes.
$agNewId = '6f708192-6666-4f66-8f66-ffffffffff06'
$agNewJob = (New-ChatqJob -Kind new -Provider antigravity -Cwd $agJ.cwd -Prompt 'agy a new chat').Job
Check 'a new Antigravity chat queues with no id and no path yet, its folder the one given, named by its prompt' (
    $agNewJob.kind -eq 'new' -and $agNewJob.provider -eq 'antigravity' -and -not $agNewJob.sessionId -and -not $agNewJob.path -and $agNewJob.cwd -eq $agJ.cwd -and $agNewJob.title -eq 'agy a new chat') ($agNewJob | ConvertTo-Json -Compress)
$agNewRec = Join-Path $sb 'agy-new-rec'
$env:FAKE_RECORD = $agNewRec
$env:FAKE_AGY_NEW = $agNewId
try { Invoke-ChatqJob $agW (Find-ChatqJob $agNewJob.id) }
finally { Remove-Item env:FAKE_RECORD, env:FAKE_AGY_NEW -EA SilentlyContinue }
$agNewJob = Find-ChatqJob $agNewJob.id -Exact
$agNewArgv = @([System.IO.File]::ReadAllText((Join-Path $agNewRec 'argv.txt')) -split "`n")
$agNewPath = Join-Path $agRoot "brain\$agNewId\.system_generated\logs\transcript.jsonl"
Check 'its first run is agy -p without --conversation; the job adopts the id the init line gave and the transcript path under agy''s brain' (
    $agNewJob.state -eq 'done' -and $agNewArgv[0] -eq '-p' -and $agNewArgv -notcontains '--conversation' -and $agNewArgv -notcontains '--session-id' -and
    $agNewJob.sessionId -eq $agNewId -and $agNewJob.path -eq $agNewPath -and (Test-Path -LiteralPath $agNewPath)) "$($agNewJob.state) $($agNewJob.result.reason) | $($agNewArgv -join ' ') | $($agNewJob.sessionId) $($agNewJob.path)"

# the same chat, asked again: it has an id now, so it is a resume - and the
# presence lock is looked at, as for any Antigravity chat
# (a job for the chat as it now stands: the id and the path the first run left)
$agNew2Job = New-TestJob 'Agy beta title' 'and the next one'
Set-ChatqProp $agNew2Job 'sessionId' $agNewId
Set-ChatqProp $agNew2Job 'path' $agNewPath
Save-ChatqJob $agNew2Job
Remove-Item -LiteralPath (Join-Path $agNewRec 'argv.txt') -Force
$agNewLock = Get-ChatqAgyLockPath $agNew2Job
$null = New-Item -ItemType Directory -Path (Split-Path $agNewLock -Parent) -Force
[System.IO.File]::WriteAllText($agNewLock, '', $utf8)
$agNewHold = [System.IO.File]::Open($agNewLock, 'Open', 'ReadWrite', 'None')
$env:FAKE_RECORD = $agNewRec
try {
    Invoke-ChatqJob $agW (Find-ChatqJob $agNew2Job.id)
    $agNewHeld = Find-ChatqJob $agNew2Job.id -Exact
    $agNewRan = Test-Path -LiteralPath (Join-Path $agNewRec 'argv.txt')
}
finally { $agNewHold.Dispose() }
Invoke-ChatqJob $agW (Find-ChatqJob $agNew2Job.id)
Remove-Item env:FAKE_RECORD -EA SilentlyContinue
$agNew2Job = Find-ChatqJob $agNew2Job.id -Exact
$agNew2Argv = @([System.IO.File]::ReadAllText((Join-Path $agNewRec 'argv.txt')) -split "`n")
Check 'asked again it is a resume: held while another session has the chat open, then agy -p --conversation <the id it made>' (
    $agNewHeld.deferWhy -eq 'antigravity-held' -and -not $agNewRan -and $agNew2Job.state -eq 'done' -and
    $agNew2Argv[[array]::IndexOf($agNew2Argv, '--conversation') + 1] -eq $agNewId) "$($agNewHeld.deferWhy) $agNewRan $($agNew2Job.state) $($agNew2Job.result.reason) | $($agNew2Argv -join ' ')"
# the chat the fake made is gone again: later sections count the sandbox's
# Antigravity chats, and know only the three made above
Remove-Item -LiteralPath (Join-Path $agRoot "brain\$agNewId") -Recurse -Force

# a hold of a day gives up, as codex-held does, and says what held it
$agJ3 = New-TestJob 'Agy beta title' 'agy held for a day'
Set-ChatqProp $agJ3 'deferWhy' 'antigravity-held'
Set-ChatqProp $agJ3 'deferTries' 3
Set-ChatqProp $agJ3 'deferredSince' (Get-Date).ToUniversalTime().AddHours(-25).ToString('o')
Save-ChatqJob $agJ3
$agAt = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Length
$agHold = [System.IO.File]::Open($agLock, 'Open', 'ReadWrite', 'None')
try { Invoke-ChatqJob $agW (Find-ChatqJob $agJ3.id) }
finally { $agHold.Dispose() }
$agJ3 = Find-ChatqJob $agJ3.id -Exact
$agGiveAlerts = ([System.IO.File]::ReadAllText($alertsLog, $utf8)).Substring($agAt)
Check 'a hold of 24 h: the job fails "an open Antigravity session held it for 24 h", one failed alert and no waiting one' (
    $agJ3.state -eq 'failed' -and $agJ3.result.reason -eq 'an open Antigravity session held it for 24 h' -and
    $agGiveAlerts -like '*an open Antigravity session held it for 24 h, gave up*' -and ([regex]::Matches($agGiveAlerts, "`twaiting`t")).Count -eq 0) "$($agJ3.state) $($agJ3.result.reason) | $agGiveAlerts"

# a look that cannot tell runs, and says so in watcher.log; no limit is read for
# Antigravity, so its lane is never blocked by a Claude limit
$agJ4 = New-TestJob 'Agy beta title' 'agy unsure lock'
$agPresenceFn = ${function:Test-ChatqAgyPresence}
${function:Test-ChatqAgyPresence} = { param([string]$Lock) 'unsure' }
$agLogAt = $(if (Test-Path -LiteralPath (Join-Path $script:ChatqLogDir 'watcher.log')) { ([System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'watcher.log'), $utf8)).Length } else { 0 })
$env:FAKE_RECORD = $agRec
try { Invoke-ChatqJob $agW (Find-ChatqJob $agJ4.id) }
finally { ${function:Test-ChatqAgyPresence} = $agPresenceFn; Remove-Item env:FAKE_RECORD -EA SilentlyContinue }
$agJ4 = Find-ChatqJob $agJ4.id -Exact
$agWl = ([System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'watcher.log'), $utf8)).Substring($agLogAt)
Check 'a presence look that cannot tell is run as free, and logged' ($agJ4.state -eq 'done' -and $agWl -like '*could not tell whether an Antigravity session holds the chat*') "$($agJ4.state) $agWl"
$agBlockW = New-ChatqWatchState
Update-ChatqBlock $agBlockW (Find-ChatqJob $agJ4.id -Exact)
Check 'Update-ChatqBlock for an Antigravity job notes the look and reads no limit' ($agBlockW.scannedAt[(Get-ChatqLane $agJ4)] -and -not $agBlockW.blocked.Count) "$($agBlockW.blocked.Count)"
$agLogin = [System.Collections.Generic.List[string]]::new()
$agAlertFn = ${function:Send-ChatqAlert}
${function:Send-ChatqAlert} = { param($Kind, $Text, $Level, $Job, [switch]$Loud) $agLogin.Add("$Kind|$Text") }
try { Block-ChatqLogin (New-ChatqWatchState) $agJ4 'login refused' '' }
finally { ${function:Send-ChatqAlert} = $agAlertFn }
Check 'Block-ChatqLogin names Antigravity''s sign-in, not claude''s /login' ($agLogin.Count -eq 1 -and $agLogin[0] -like '*Antigravity*' -and $agLogin[0] -notlike '*/login*') ($agLogin -join ' | ')
foreach ($agX in $agJ, $agJ2, $agJ3, $agJ4) { $null = Remove-ChatqJob (Find-ChatqJob $agX.id -Exact) 'test' }
Remove-Item -LiteralPath $agLock -Force -EA SilentlyContinue
Remove-Item -LiteralPath $agRec -Recurse -Force -EA SilentlyContinue
# off Windows the background watcher takes a session of its own (SPEC 2.7)
$ssWin = $script:ChatqIsWindows
$ssEnv = $env:CHATQ_WATCHER
$ssSeen = [System.Collections.Generic.List[string]]::new()
$script:ChatqSetSidSeam = { $ssSeen.Add("$($script:ChatqIsWindows)/$env:CHATQ_WATCHER") }
try {
    foreach ($ssCase in @($false, '1'), @($false, $null), @($true, '1')) {
        $script:ChatqIsWindows = $ssCase[0]
        $env:CHATQ_WATCHER = $ssCase[1]
        Set-ChatqOwnSession
    }
}
finally { $script:ChatqIsWindows = $ssWin; $env:CHATQ_WATCHER = $ssEnv; $script:ChatqSetSidSeam = $null }
Check 'only the background watcher off Windows takes a session of its own' (($ssSeen -join ' ') -eq 'False/1') ($ssSeen -join ' ')
Check 'the watch loop takes it as it starts' ((Get-Command Invoke-ChatqWatchLoop).Definition -match '(?m)^\s*Set-ChatqOwnSession\s*$') ''
