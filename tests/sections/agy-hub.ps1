# tests/sections/agy-hub.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'antigravity: the sidebar store, and its hub (src/agyhub.ps1)'
# The sidebar's chats are antigravity\brain\<id> beside the CLI's (sandbox.ps1
# has the one chat of it that is listed, $agHub, and Start-FakeAgyHub, a hub of
# made-up token fake-csrf-0000 on a loopback port). Every run here is a chat of
# its own that is deleted at the end, so the sections after this one count the
# sandbox's Antigravity chats as they always did. The fake CLI records each run
# in a fresh FAKE_RECORD folder: no argv.txt there means agy was never run.
$hbRec = Join-Path $sb 'agy-hub-rec'
$hbMade = [System.Collections.Generic.List[object]]::new()
function New-HbChat([string]$Tag) {
    $id = [guid]::NewGuid().ToString()
    $path = New-FakeAgy $id @((Get-AgUser 0 "hub throwaway $Tag" 0)) 4 -Root $agSide
    $o = [pscustomobject]@{
        Id = $id; Path = $path; Brain = (Join-Path $agSide "brain\$id"); Db = (Join-Path $agSide "conversations\$id.db")
        Lock = (Join-Path $agSide "presence\$id.lock"); Title = "hub throwaway $Tag"
    }
    $null = New-Item -ItemType Directory -Path (Join-Path $agSide 'presence') -Force
    [System.IO.File]::WriteAllText($o.Db, 'the sidebar chat', $utf8)
    [System.IO.File]::WriteAllText($o.Lock, '', $utf8)
    # a job needs the folder it runs in: the sidebar's db names it
    $h = [ChatTestSqlite]::Open((Join-Path $agSide 'conversation_summaries.db'))
    try { [ChatTestSqlite]::Exec($h, (Get-AgRowSql $id $o.Title "hub throwaway $Tag" 4 @($projA) -AppDir 'antigravity')) } finally { [ChatTestSqlite]::Close($h) }
    $hbMade.Add($o)
    return $o
}
function Set-HbRec([string]$Name) { $env:FAKE_RECORD = Join-Path $hbRec $Name; return $env:FAKE_RECORD }
function Get-HbRow($Chat) { $null = Sync-ChatIndex -Provider antigravity; @(Get-ChatIndex | Where-Object { $_.Id -eq $Chat.Id })[0] }
function Invoke-HbJob($Chat, [string]$Prompt, $Mode) {
    # one queued prompt into the chat, run by the watcher's own entry; the job as it ends
    $row = Get-HbRow $Chat
    $q = if ($Mode) { New-ChatqJob -Row $row -Prompt $Prompt -Mode $Mode } else { New-ChatqJob -Row $row -Prompt $Prompt }
    if (-not $q.Job) { return [pscustomobject]@{ state = 'queue-refused'; result = [pscustomobject]@{ reason = $q.Error } } }
    Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $q.Job.id)
    return (Find-ChatqJob $q.Job.id -Exact)
}
function Get-HbSeen($Hub, $Chat) { @($Hub.Seen.ToArray() | Where-Object { $_.body -like "*$($Chat.Id)*" }) }
$hbA = New-HbChat 'A'
$hbErr = New-HbChat 'Err'
$hbBusy = New-HbChat 'Busy'
$hbHeld = New-HbChat 'Held'
$hbNoCli = New-HbChat 'NoCli'
$hbDel = New-HbChat 'Del'
$hbKeep = New-HbChat 'Keep'
$hbBridge = New-HbChat 'Bridge'
$hbNoStart = New-HbChat 'NoStart'
$hbMode = New-HbChat 'Mode'
$hbOut = New-HbChat 'Out'
$hbDead = New-HbChat 'Dead'
$hbCli = New-HbChat 'Cli'
$hbCliDel = New-HbChat 'CliDel'
$hub = Start-FakeAgyHub -AgyHome $agSide -Chats @{
    $hbA.Id = @{}; $hbErr.Id = @{ ShortError = 'quota exceeded for fake-model' }; $hbBusy.Id = @{ BusyFirst = 2 }
    $hbHeld.Id = @{}; $hbNoCli.Id = @{}; $hbDel.Id = @{}; $hbKeep.Id = @{ FailDelete = $true }
    $hbBridge.Id = @{}; $hbNoStart.Id = @{ NoStart = $true }; $hbMode.Id = @{}; $hbOut.Id = @{}
}
$hbAgyAt = ([string](Read-TestFile $alertsLog)).Length
try {
    # --- finding the hub: the newest live hub file of the home ---------------
    $hbFound = Get-ChatAgyHub $agSide
    Check 'a hub is the newest hub_<port>.json that is a hub with a port and a pid that runs and began before the file was written - stale files beside it are none' (
        $hbFound -and $hbFound.Port -eq $hub.Port -and $hbFound.Pid -eq $PID -and $hbFound.File -eq $hub.File -and -not (Get-ChatAgyHub $agRoot)) "$($hbFound | ConvertTo-Json -Compress)"
    Check 'the CLI''s own store is never a hub''s: no hub for the antigravity-cli home, and the sandbox''s sidebar chats have the store {Home, Id, AppDataDir antigravity}' (
        (Get-ChatAgyStore $hbA.Path).AppDataDir -eq 'antigravity' -and (Get-ChatAgyStore $hbA.Path).Home -eq $agSide -and -not (Get-ChatAgyStore $agPathB).AppDataDir) ''

    # --- a run through the hub -----------------------------------------------
    $r = Set-HbRec 'run-a'
    $hbJ = Invoke-HbJob $hbA 'hub first prompt'
    $hbSeen = Get-HbSeen $hub $hbA
    $hbSends = @($hbSeen | Where-Object { $_.method -eq 'SendUserCascadeMessage' })
    $hbBody = if ($hbSends.Count -eq 1) { $hbSends[0].body | ConvertFrom-Json } else { $null }
    Check 'a sidebar chat while its hub runs: the job is done and the sidebar''s answer is the chat''s; agy is not run' (
        $hbJ.state -eq 'done' -and -not (Test-Path -LiteralPath (Join-Path $r 'argv.txt')) -and
        (Read-TestFile $hbA.Path) -like '*fake reply: hub first prompt*') "$($hbJ.state) $($hbJ.result.reason)"
    Check 'and the hub is asked the status first, then sent the prompt once - as items[0].text, no cascadeConfig - and each call carried the token' (
        $hbSeen[0].method -eq 'GetCascadeTrajectory' -and $hbSends.Count -eq 1 -and $hbBody.cascadeId -eq $hbA.Id -and $hbBody.items[0].text -eq 'hub first prompt' -and
        $hbSends[0].body -notlike '*cascadeConfig*' -and @($hbSeen | Where-Object { -not $_.tokenOk }).Count -eq 0) (($hbSeen | ForEach-Object method) -join ',')
    $hbAl = ([string](Read-TestFile $alertsLog)).Substring($hbAgyAt)
    Check 'and the alerts are the run''s: started, then done' ($hbAl.IndexOf("`tstarted`t") -ge 0 -and $hbAl.IndexOf("`tstarted`t") -lt $hbAl.IndexOf("`tdone`t")) $hbAl

    # the sidebar takes no mode, no model, no effort: queued with one, the run fails at once
    $r = Set-HbRec 'mode'
    $hbJm = Invoke-HbJob $hbMode 'plan it' 'plan'
    Check 'a sidebar chat run in plan mode fails with the sidebar''s words, nothing sent, agy not run' (
        $hbJm.state -eq 'failed' -and $hbJm.result.reason -like '*the Antigravity sidebar runs this chat - chatq sends it no mode, model or effort*' -and
        (Get-HbSeen $hub $hbMode).Count -eq 0 -and -not (Test-Path -LiteralPath (Join-Path $r 'argv.txt'))) "$($hbJm.state) $($hbJm.result.reason) $($hbJm.mode) $($hbJm.modeAtQueue)"

    # --- outcomes ---------------------------------------------------------------
    $r = Set-HbRec 'err'
    $hbJe = Invoke-HbJob $hbErr 'this will fail'
    Check 'a turn the sidebar ends with an error step fails the job, with the short error as the reason' (
        $hbJe.state -eq 'failed' -and $hbJe.result.reason -like '*quota exceeded for fake-model*') "$($hbJe.state) $($hbJe.result.reason)"
    $r = Set-HbRec 'busy'
    $hbJb = Invoke-HbJob $hbBusy 'after the busy turn'
    $hbBs = @(Get-HbSeen $hub $hbBusy | ForEach-Object method)
    Check 'a chat the sidebar is busy with: the prompt is sent only after the status was idle - two looks that said running came first' (
        $hbJb.state -eq 'done' -and [array]::IndexOf($hbBs, 'SendUserCascadeMessage') -eq 3 -and $hbBs[0] -eq 'GetCascadeTrajectory' -and ($hbBs | Where-Object { $_ -eq 'SendUserCascadeMessage' }).Count -eq 1) ($hbBs -join ',')

    # --- the hold: the sidebar's own lock is not looked at while its hub runs -----
    $r = Set-HbRec 'held'
    $hbFs = [System.IO.File]::Open($hbHeld.Lock, 'Open', 'ReadWrite', 'None')
    try { $hbJh = Invoke-HbJob $hbHeld 'while the lock is held' } finally { $hbFs.Dispose() }
    Check 'a sidebar chat whose presence lock is held runs through the live hub: done, not deferred as antigravity-held' (
        $hbJh.state -eq 'done' -and -not $hbJh.deferWhy -and @(Get-HbSeen $hub $hbHeld | Where-Object { $_.method -eq 'SendUserCascadeMessage' }).Count -eq 1) "$($hbJh.state) $($hbJh.deferWhy) $($hbJh.result.reason)"

    # --- a sidebar chat needs no CLI while its hub runs ---------------------------
    $hbWasExe = $env:CHATQ_ANTIGRAVITY
    $hbWasFind = ${function:Find-ChatqExe}
    try {
        Set-Item function:Find-ChatqExe { param([string]$Provider) $null }
        $r = Set-HbRec 'nocli'
        $hbJn = Invoke-HbJob $hbNoCli 'no CLI at all'
    }
    finally { Set-Item function:Find-ChatqExe $hbWasFind; if ($null -eq $hbWasExe) { Remove-Item env:CHATQ_ANTIGRAVITY -EA SilentlyContinue } else { $env:CHATQ_ANTIGRAVITY = $hbWasExe } }
    Check 'no antigravity CLI found and the hub up: a sidebar chat still runs, through the hub' (
        $hbJn.state -eq 'done' -and @(Get-HbSeen $hub $hbNoCli | Where-Object { $_.method -eq 'SendUserCascadeMessage' }).Count -eq 1) "$($hbJn.state) $($hbJn.result.reason)"

    # --- a new chat is the CLI's, hub or not --------------------------------------
    $hbNewId = '7a8b9c0d-7777-4a77-8a77-aaaaaaaaaa07'
    $r = Set-HbRec 'new'
    $env:FAKE_AGY_NEW = $hbNewId
    $hbSeenAt = $hub.Seen.Count
    try {
        $hbNew = (New-ChatqJob -Kind new -Provider antigravity -Cwd $projA -Prompt 'a new chat with a hub up').Job
        Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $hbNew.id)
    }
    finally { Remove-Item env:FAKE_AGY_NEW -EA SilentlyContinue }
    $hbNew = Find-ChatqJob $hbNew.id -Exact
    Check 'a new chat with a hub up is still agy''s own run, in the CLI''s store: no hub call, the chat in antigravity-cli\brain' (
        $hbNew.state -eq 'done' -and (Test-Path -LiteralPath (Join-Path $r 'argv.txt')) -and $hub.Seen.Count -eq $hbSeenAt -and
        [string]$hbNew.path -like "$agRoot\brain\*" -and ((Read-TestFile (Join-Path $r 'argv.txt')) -split "`n") -notcontains '--conversation') "$($hbNew.state) $($hbNew.path) $($hub.Seen.Count) $hbSeenAt"
    Remove-Item -LiteralPath (Join-Path $agRoot "brain\$hbNewId") -Recurse -Force -EA SilentlyContinue

    # --- chatrm: the hub deletes its chat -------------------------------------------
    $hbSeenAt = $hub.Seen.Count
    $r = Set-HbRec 'rm-hub'
    $null = Get-HbRow $hbDel
    $hbOut1 = ((chatrm $hbDel.Id -NoWait *>&1 | Out-String) -replace '\r?\n', '')
    $hbDelSeen = @($hub.Seen.ToArray() | Where-Object { $_.method -eq 'DeleteCascadeTrajectory' -and $_.body -like "*$($hbDel.Id)*" })
    $hbTomb = if (Test-Path -LiteralPath $script:ChatTombPath) { [System.IO.File]::ReadAllText($script:ChatTombPath, $utf8) } else { '' }
    Check 'chatrm of a sidebar chat while its hub runs: the hub is asked DeleteCascadeTrajectory with the id, agy is not run, the files are gone, the row dropped, a tombstone kept' (
        $hbDelSeen.Count -eq 1 -and $hbDelSeen[0].tokenOk -and $hbOut1 -like "*deleted*$($hbDel.Title)*" -and -not (Test-Path -LiteralPath (Join-Path $r 'argv.txt')) -and
        -not (Test-Path -LiteralPath $hbDel.Brain) -and -not (Test-Path -LiteralPath $hbDel.Db) -and -not (Test-Path -LiteralPath $hbDel.Lock) -and
        -not @(Get-ChatIndex | Where-Object { $_.Id -eq $hbDel.Id }).Count -and $hbTomb.Contains($hbDel.Path)) $hbOut1
    $r = Set-HbRec 'rm-keep'
    $null = Get-HbRow $hbKeep
    $hbOut2 = ((chatrm $hbKeep.Id -NoWait *>&1 | Out-String) -replace '\r?\n', '')
    Check 'and a hub that answers 500 keeps the chat whole, with the sidebar''s fixed words and nothing else' (
        $hbOut2 -like '*KEPT*' -and $hbOut2 -like '*the Antigravity sidebar did not delete it*nothing deleted*' -and (Test-Path -LiteralPath $hbKeep.Path) -and (Test-Path -LiteralPath $hbKeep.Db) -and
        @(Get-ChatIndex | Where-Object { $_.Id -eq $hbKeep.Id }).Count -eq 1 -and -not (Test-Path -LiteralPath (Join-Path $r 'argv.txt'))) $hbOut2

    # --- the bridge itself: agy's stream-json lines, whole, in order ---------------
    $hbWasPoll = $script:ChatAgyHubPollSec; $hbWasStart = $script:ChatAgyHubStartSec
    $script:ChatAgyHubPollSec = 0.2
    $script:ChatAgyHubStartSec = 1
    try {
        $hbLines = [System.Collections.Generic.List[string]]::new()
        $hbCode = Invoke-ChatAgyHubRun -AgyHome $agSide -Port $hub.Port -Id $hbBridge.Id -Prompt 'bridge prompt' -Emit { param($L) $hbLines.Add($L) }
        $hbObjs = @($hbLines | ForEach-Object { $_ | ConvertFrom-Json })
        Check 'the bridge writes agy''s lines: init, a step_update with the reply, then a SUCCESS result carrying it - and exits 0' (
            $hbCode -eq 0 -and $hbObjs.Count -eq 3 -and $hbObjs[0].event -eq 'init' -and $hbObjs[0].conversation_id -eq $hbBridge.Id -and
            $hbObjs[1].event -eq 'step_update' -and $hbObjs[1].step_update.text_delta -eq 'fake reply: bridge prompt' -and $hbObjs[1].step_update.step_type -eq 'agent_response' -and
            $hbObjs[2].event -eq 'result' -and $hbObjs[2].result.status -eq 'SUCCESS' -and $hbObjs[2].result.response -eq 'fake reply: bridge prompt') ($hbLines -join ' | ')
        $hbLines.Clear()
        $hbCode2 = Invoke-ChatAgyHubRun -AgyHome $agSide -Port $hub.Port -Id $hbNoStart.Id -Prompt 'never started' -Emit { param($L) $hbLines.Add($L) }
        $hbLast = $hbLines[$hbLines.Count - 1] | ConvertFrom-Json
        Check 'a hub that never starts the turn: an ERROR result "did not start the turn" after the start window, exit 1' (
            $hbCode2 -eq 1 -and $hbLast.result.status -eq 'ERROR' -and $hbLast.result.error -eq 'the Antigravity sidebar did not start the turn') ($hbLines -join ' | ')
        $hbLines.Clear()
        $hbCode3 = Invoke-ChatAgyHubRun -AgyHome $agSide -Port ($hub.Port + 1) -Id $hbBridge.Id -Prompt 'wrong port' -Emit { param($L) $hbLines.Add($L) }
        $hbLast = $hbLines[$hbLines.Count - 1] | ConvertFrom-Json
        Check 'a port that is not the live hub''s: "closed before the prompt was sent", no init line, nothing sent' (
            $hbCode3 -eq 1 -and $hbLines.Count -eq 1 -and $hbLast.result.error -eq 'the Antigravity sidebar closed before the prompt was sent') ($hbLines -join ' | ')
    }
    finally { $script:ChatAgyHubPollSec = $hbWasPoll; $script:ChatAgyHubStartSec = $hbWasStart }

    # --- a cancel: the killed bridge cannot end the turn, whoever killed it does ------
    $hbBr = Get-ChatqAgyHubBridge
    $hbBrArgs = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $hbBr.Script, '-AgyHome', $agSide, '-Port', [string]$hub.Port, '-Id', $hbBridge.Id)
    $null = Invoke-ChatAgyHub (Get-ChatAgyHub $agSide) 'SendUserCascadeMessage' @{ cascadeId = $hbBridge.Id; items = @(@{ text = 'long turn' }) }
    # a bridge still waiting out the user's own turn has sent nothing: its kill cancels nothing
    $hbCanAt = $hub.Seen.Count
    Remove-Item -LiteralPath (Get-ChatAgyHubSentPath $hbBridge.Id) -Force -EA SilentlyContinue
    $null = Stop-ChatAgyHubRun $hbBrArgs
    Check 'a killed bridge that had not sent its prompt: the hub is sent no cancel - the turn running is the user''s' ($hub.Seen.Count -eq $hbCanAt) ''
    $null = New-Item -ItemType Directory -Path $script:ChatAgyHubSentDir -Force
    [IO.File]::WriteAllText((Get-ChatAgyHubSentPath $hbBridge.Id), '')
    $hbCanAt = $hub.Seen.Count
    $hbStopped = Stop-ChatAgyHubRun $hbBrArgs
    $hbCan = @($hub.Seen.ToArray() | Select-Object -Skip $hbCanAt | Where-Object { $_.method -eq 'CancelCascadeInvocation' })
    $hbTj = Invoke-ChatAgyHub (Get-ChatAgyHub $agSide) 'GetCascadeTrajectory' @{ cascadeId = $hbBridge.Id }
    Check 'a hub run''s killed bridge: the watcher sends the hub CancelCascadeInvocation {cascadeId} with the token, and the turn is canceled and the chat idle' (
        $hbStopped -and $hbCan.Count -eq 1 -and $hbCan[0].tokenOk -and ($hbCan[0].body | ConvertFrom-Json).cascadeId -eq $hbBridge.Id -and
        $hbTj.status -eq 'CASCADE_RUN_STATUS_IDLE' -and [string]$hbTj.trajectory.steps[-1].status -eq 'CORTEX_STEP_STATUS_CANCELED') "$hbStopped $($hbCan.Count) $($hbTj.status)"
    $hbCanAt = $hub.Seen.Count
    $null = Stop-ChatAgyHubRun @('-p', 'hi', '--output-format', 'stream-json')
    Check 'and the argument list of any other run sends nothing' ($hub.Seen.Count -eq $hbCanAt) ''
    $hbCanAt = $hub.Seen.Count
    [IO.File]::WriteAllText((Get-ChatAgyHubSentPath $hbBridge.Id), '')
    $null = Invoke-ChatqProcess -Exe $hbBr.Exe -ArgList ($hbBrArgs + '-Cancel') -StdIn '' -TimeoutSec 60
    $hbCan2 = @($hub.Seen.ToArray() | Select-Object -Skip $hbCanAt)
    Check 'and the bridge''s -Cancel (chatqd''s way) sends the same cancel and runs no turn: one request, the cancel, with the token' (
        $hbCan2.Count -eq 1 -and $hbCan2[0].method -eq 'CancelCascadeInvocation' -and $hbCan2[0].tokenOk -and ($hbCan2[0].body | ConvertFrom-Json).cascadeId -eq $hbBridge.Id) (($hbCan2 | ForEach-Object method) -join ',')

    # --- the token is a secret: in no file chatq wrote and in no output ---------------
    $hbTok = $script:FakeHubToken
    $hbLeaks = @(Get-ChildItem -LiteralPath $script:ChatqData -Recurse -File -EA SilentlyContinue | Where-Object {
            try { [System.IO.File]::ReadAllText($_.FullName, $utf8).Contains($hbTok) } catch { $false }
        })
    Check 'the hub''s token is in no file under data\ - no log, job, alert or history - and in no command output above' (
        $hbLeaks.Count -eq 0 -and -not $hbOut1.Contains($hbTok) -and -not $hbOut2.Contains($hbTok) -and -not $hbAl.Contains($hbTok) -and
        -not (($hbObjs | ConvertTo-Json -Depth 8).Contains($hbTok))) (($hbLeaks | ForEach-Object FullName) -join ', ')
}
finally { Stop-FakeAgyHub $hub }

# --- the hub is gone: the CLI's route, with the sidebar's folder named --------------
Check 'with the hub down no hub is found - the stale files went with the fake' (-not (Get-ChatAgyHub $agSide))
$r = Set-HbRec 'cli-held'
$hbFs = [System.IO.File]::Open($hbCli.Lock, 'Open', 'ReadWrite', 'None')
try {
    $hbQ = New-ChatqJob -Row (Get-HbRow $hbCli) -Prompt 'no hub, the lock held'
    Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $hbQ.Job.id)
    $hbJc1 = Find-ChatqJob $hbQ.Job.id -Exact
}
finally { $hbFs.Dispose() }
Check 'a sidebar chat with no hub keeps the hold: its lock held, the job waits as antigravity-held and agy is not run' (
    $hbJc1.state -eq 'queued' -and $hbJc1.deferWhy -eq 'antigravity-held' -and -not (Test-Path -LiteralPath (Join-Path $r 'argv.txt'))) "$($hbJc1.state) $($hbJc1.deferWhy)"
Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $hbQ.Job.id)
$hbJc2 = Find-ChatqJob $hbQ.Job.id -Exact
$hbArgv = if (Test-Path -LiteralPath (Join-Path $r 'argv.txt')) { @((Read-TestFile (Join-Path $r 'argv.txt')) -split "`n") } else { @() }
Check 'and once the lock is free agy runs it itself, told the sidebar''s folder right after --conversation: -p <prompt> --output-format stream-json --conversation <id> --app_data_dir=antigravity' (
    $hbJc2.state -eq 'done' -and $hbArgv[0] -eq '-p' -and $hbArgv[1] -eq 'no hub, the lock held' -and
    $hbArgv[[array]::IndexOf($hbArgv, '--conversation') + 1] -eq $hbCli.Id -and $hbArgv[[array]::IndexOf($hbArgv, '--conversation') + 2] -eq '--app_data_dir=antigravity') "$($hbJc2.state) $($hbJc2.result.reason) | $($hbArgv -join ' ')"

$hbWasFind = ${function:Find-ChatqExe}
try {
    Set-Item function:Find-ChatqExe { param([string]$Provider) $null }
    $hbJx = Invoke-HbJob $hbOut 'nothing to run it with'
}
finally { Set-Item function:Find-ChatqExe $hbWasFind }
Check 'no CLI and no hub: the sidebar chat fails "no antigravity CLI found", as any chat of the CLI''s does' (
    $hbJx.state -eq 'failed' -and $hbJx.result.reason -like 'no antigravity CLI found*') "$($hbJx.state) $($hbJx.result.reason)"

# a hub file whose port nobody listens on: the sidebar is not answering - the run fails and sends nothing
$hbProbe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
$hbProbe.Start()
$hbDeadPort = $hbProbe.LocalEndpoint.Port
$hbProbe.Stop()
$null = New-Item -ItemType Directory -Path (Join-Path $agSide 'daemon') -Force
[System.IO.File]::WriteAllText((Join-Path $agSide "daemon\hub_$hbDeadPort.json"), (([ordered]@{ pid = $PID; httpPort = $hbDeadPort; csrfToken = 'fake-csrf-0000'; subclientType = 'hub' }) | ConvertTo-Json -Compress), $utf8)
try {
    $r = Set-HbRec 'dead'
    $hbJd = Invoke-HbJob $hbDead 'into a closed port'
    Check 'a hub file whose port has no listener: the run fails "did not answer", agy is not run' (
        $hbJd.state -eq 'failed' -and $hbJd.result.reason -like '*the Antigravity sidebar did not answer*' -and -not (Test-Path -LiteralPath (Join-Path $r 'argv.txt'))) "$($hbJd.state) $($hbJd.result.reason)"
    # chatrm with that dead hub: kept, and the words say so
    $hbDeadOut = ((chatrm $hbDead.Id -NoWait *>&1 | Out-String) -replace '\r?\n', '')
    Check 'and chatrm of a chat then keeps it whole - the hub is the one that can delete it - with the fixed words' (
        $hbDeadOut -like '*KEPT*' -and $hbDeadOut -like '*the Antigravity sidebar did not delete it*' -and (Test-Path -LiteralPath $hbDead.Path)) $hbDeadOut
}
finally { Remove-Item -LiteralPath (Join-Path $agSide 'daemon') -Recurse -Force -EA SilentlyContinue }

# no hub: agy cleans the sidebar's chat itself, told its folder first
$r = Set-HbRec 'rm-cli'
$null = Get-HbRow $hbCliDel
$hbOut3 = ((chatrm $hbCliDel.Id -NoWait *>&1 | Out-String) -replace '\r?\n', '')
Check 'chatrm of a sidebar chat with no hub: agy --app_data_dir=antigravity conversations clean --yes <id>, and the chat is deleted' (
    (Read-TestFile (Join-Path $r 'argv.txt')) -eq "--app_data_dir=antigravity`nconversations`nclean`n--yes`n$($hbCliDel.Id)" -and
    $hbOut3 -like "*deleted*$($hbCliDel.Title)*" -and -not (Test-Path -LiteralPath $hbCliDel.Brain) -and -not (Test-Path -LiteralPath $hbCliDel.Db) -and
    -not @(Get-ChatIndex | Where-Object { $_.Id -eq $hbCliDel.Id }).Count) $hbOut3

# --- what the sections after this one count ---------------------------------------------
Remove-Item env:FAKE_RECORD -EA SilentlyContinue
foreach ($c in $hbMade) {
    Remove-Item -LiteralPath $c.Brain -Recurse -Force -EA SilentlyContinue
    Remove-Item -LiteralPath $c.Db, $c.Lock -Force -EA SilentlyContinue
}
foreach ($j in @(Get-ChatqJobs | Where-Object { $_.provider -eq 'antigravity' -and $_.sessionId -in @($hbMade | ForEach-Object Id) })) { Remove-ChatqJob $j | Out-Null }
$h = [ChatTestSqlite]::Open((Join-Path $agSide 'conversation_summaries.db'))
try { foreach ($c in $hbMade) { [ChatTestSqlite]::Exec($h, "DELETE FROM conversation_summaries WHERE conversation_id = '$($c.Id)';") } } finally { [ChatTestSqlite]::Close($h) }
$null = Sync-ChatIndex -Provider antigravity
Check 'the sandbox''s Antigravity chats are as they were: the CLI''s three and the sidebar''s one' (
    @(Get-ChatIndex | Where-Object { $_.Provider -eq 'antigravity' }).Count -eq 4) "$(@(Get-ChatIndex | Where-Object { $_.Provider -eq 'antigravity' }).Count)"
