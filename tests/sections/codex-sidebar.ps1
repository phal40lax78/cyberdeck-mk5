# tests/sections/codex-sidebar.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'codex: the sidebar as a delivery target (src/codex-appserver.ps1, src/codex-sidebar-run.ps1)'
# A thread the sidebar has loaded is one whose rollout is held open for writing
# while an extension's app-server runs. Start-FakeCodexSidebar (sandbox.ps1)
# holds a rollout the same way and works a fake queue (FAKE_CODEX_QUEUE, which
# the fake app-server of fake-agent.ps1 also reads and writes); the process
# rule's stand-in is ChatProcessTableSeam. The watcher runs the bridge as a
# child, which reads its waits from the CHATQ_NATIVE_SEAMS file (codexTakeSec
# and the like). Every case has a fresh FAKE_RECORD folder: no prompt in its
# stdin.bin means codex exec was never run (Test-CsExecRan).
$csRec = Join-Path $sb 'codex-sidebar-rec'
$csQueue = Join-Path $sb 'codex-queue.json'
$csSeams = Join-Path $sb 'codex-seams.json'
$csMade = [System.Collections.Generic.List[object]]::new()
function New-CsThread([string]$Tag) {
    $id = [guid]::NewGuid().ToString()
    $o = [pscustomobject]@{ Id = $id; Title = "sidebar throwaway $Tag"; Path = (Join-Path $cxDir "rollout-2026-09-20T11-00-00-$id.jsonl") }
    $ts = $now.AddHours(-1).ToString('o')
    $lines = @(
        ([ordered]@{ timestamp = $ts; type = 'session_meta'; payload = [ordered]@{ session_id = $id; id = $id; cwd = $projA; originator = 'codex_vscode' } } | ConvertTo-Json -Compress -Depth 6)
        ([ordered]@{ timestamp = $ts; type = 'response_item'; payload = [ordered]@{ type = 'message'; role = 'user'; content = @([ordered]@{ type = 'input_text'; text = "first prompt of $Tag" }) } } | ConvertTo-Json -Compress -Depth 6)
    )
    [System.IO.File]::WriteAllText($o.Path, ($lines -join "`n") + "`n", $utf8)
    [System.IO.File]::AppendAllText((Join-Path $codexHome 'session_index.jsonl'), ([ordered]@{ id = $id; thread_name = $o.Title; updated_at = $now.ToString('o') } | ConvertTo-Json -Compress) + "`n", $utf8)
    $csMade.Add($o)
    return $o
}
function Use-CsQueue([scriptblock]$Do) {
    # the queue file under its lock, as the fake sidebar and the fake
    # app-server take it: touched past it, a sharing violation can end the
    # sidebar, and every case after that finds no thread held
    $l = $null
    for ($i = 0; $i -lt 400 -and -not $l; $i++) {
        try { $l = [System.IO.File]::Open("$csQueue.lock", 'OpenOrCreate', 'ReadWrite', 'None') } catch { Start-Sleep -Milliseconds 25 }
    }
    if (-not $l) { throw "the fake queue's lock was never free" }
    try { & $Do } finally { $l.Dispose() }
}
function Set-CsCase([string]$Name, [hashtable]$Seams = @{}) {
    # a fresh record folder and an empty queue; the bridge's waits down to seconds
    $env:FAKE_RECORD = Join-Path $csRec $Name
    Remove-Item -LiteralPath $env:FAKE_RECORD -Recurse -Force -EA SilentlyContinue
    $null = New-Item -ItemType Directory -Path $env:FAKE_RECORD -Force
    Remove-Item -LiteralPath "$csQueue.race" -Force -EA SilentlyContinue
    Use-CsQueue { [System.IO.File]::WriteAllText($csQueue, '[]', $utf8) }
    $s = [ordered]@{ codexTakeSec = 3; codexPollSec = 0.5; codexGoneSec = 2; codexRpcSec = 4 }
    foreach ($k in $Seams.Keys) { $s[$k] = $Seams[$k] }
    [System.IO.File]::WriteAllText($csSeams, ($s | ConvertTo-Json), $utf8)
    return $env:FAKE_RECORD
}
function Invoke-CsJob($Thread, [string]$Prompt) {
    $q = New-TestJob $Thread.Title $Prompt
    Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $q.id)
    return (Find-ChatqJob $q.id -Exact)
}
function Get-CsRpc([string]$Rec) {
    $p = Join-Path $Rec 'appserver.jsonl'
    if (-not (Test-Path -LiteralPath $p)) { return @() }
    return @([System.IO.File]::ReadAllLines($p, $utf8) | Where-Object { $_.Trim() } | ForEach-Object { $_ | ConvertFrom-Json })
}
function Test-CsExecRan([string]$Rec) {
    # codex exec ran: it was given a prompt on stdin (a --version run leaves an empty stdin.bin)
    $p = Join-Path $Rec 'stdin.bin'
    return ((Test-Path -LiteralPath $p) -and (Get-Item -LiteralPath $p).Length -gt 0)
}
function Get-CsLog($Job) { [string](Read-TestFile (Join-Path $script:ChatqLogDir "$($Job.id).jsonl")) }
function Get-CsQueue { $t = ([string](Use-CsQueue { [System.IO.File]::ReadAllText($csQueue, $utf8) })).Trim(); $r = if ($t) { ConvertFrom-Json $t }; if ($null -ne $r) { $r } }

$csA = New-CsThread 'A'; $csB = New-CsThread 'B'; $csC = New-CsThread 'C'; $csD = New-CsThread 'D'; $csE = New-CsThread 'E'
$csF = New-CsThread 'F'; $csG = New-CsThread 'G'; $csH = New-CsThread 'H'; $csI = New-CsThread 'I'; $csJ = New-CsThread 'J'
$csK = New-CsThread 'K'; $csU = New-CsThread 'U'; $csR = New-CsThread 'R'
# R holds an earlier, finished turn whose user message is the prompt the bridge will queue
$csRts = $now.AddMinutes(-30).ToString('o')
[System.IO.File]::AppendAllText($csR.Path, ((
            ([ordered]@{ timestamp = $csRts; type = 'event_msg'; payload = [ordered]@{ type = 'task_started'; turn_id = 't-old' } } | ConvertTo-Json -Compress -Depth 6),
            ([ordered]@{ timestamp = $csRts; type = 'response_item'; payload = [ordered]@{ type = 'message'; role = 'user'; content = @([ordered]@{ type = 'input_text'; text = 'replayed prompt' }) } } | ConvertTo-Json -Compress -Depth 6),
            ([ordered]@{ timestamp = $csRts; type = 'event_msg'; payload = [ordered]@{ type = 'task_complete'; turn_id = 't-old'; last_agent_message = 'old reply' } } | ConvertTo-Json -Compress -Depth 6)
        ) -join "`n") + "`n", $utf8)
$null = Sync-ChatIndex -Provider codex
$csWas = @{}
foreach ($n in 'FAKE_RECORD', 'FAKE_SCENARIO', 'FAKE_SLEEP', 'FAKE_VERSION', 'FAKE_CODEX_QUEUE', 'FAKE_CODEX_QUEUE_RACE', 'FAKE_APPSERVER_NOMETHOD', 'FAKE_APPSERVER_SLEEP_METHOD', 'CHATQ_NATIVE_SEAMS') { $csWas[$n] = [Environment]::GetEnvironmentVariable($n) }
$csTableWas = $script:ChatProcessTableSeam
$csTable = { param($Parent) @([pscustomobject]@{ ProcessId = 10; ParentProcessId = 1; Name = 'Code.exe'; CreationDate = $null }, [pscustomobject]@{ ProcessId = 11; ParentProcessId = 10; Name = $Parent; CreationDate = $null }) }
$script:ChatProcessTableSeam = { & $csTable 'codex.exe' }
$env:FAKE_CODEX_QUEUE = $csQueue
$env:FAKE_VERSION = 'codex-cli 0.159.2'
$env:FAKE_SCENARIO = Join-Path $here 'fixtures\stream\codex-done.jsonl'
Remove-Item env:FAKE_SLEEP, env:FAKE_CODEX_QUEUE_RACE, env:FAKE_APPSERVER_NOMETHOD, env:FAKE_APPSERVER_SLEEP_METHOD -EA SilentlyContinue
$csLimit = "You've hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro) or try again at Sep 21st, 2026 8:37 AM."
$csSide = Start-FakeCodexSidebar -Queue $csQueue -Threads @{
    $csA.Id = @{ Rollout = $csA.Path; Take = $true }
    $csB.Id = @{ Rollout = $csB.Path }
    $csC.Id = @{ Rollout = $csC.Path; Take = $true; BusyFirstSec = 3 }
    $csD.Id = @{ Rollout = $csD.Path; Take = $true; Error = $csLimit }
    $csE.Id = @{ Rollout = $csE.Path; Take = $true; Abort = $true }
    $csF.Id = @{ Rollout = $csF.Path; Take = $true; Drop = $true }
    $csG.Id = @{ Rollout = $csG.Path; Take = $true; DeleteFalse = $true }
    $csH.Id = @{ Rollout = $csH.Path }
    $csI.Id = @{ Rollout = $csI.Path }
    $csJ.Id = @{ Rollout = $csJ.Path }
    $csR.Id = @{ Rollout = $csR.Path; Take = $true }
}
Start-Sleep -Milliseconds 600
try {
    # --- the route: held and an extension's app-server --------------------------
    $csCarry = [pscustomobject]@{ Ultracode = $false; Effort = $null }
    function Get-CsLaunch($Thread, $Mut, $Files = @()) {
        $q = New-TestJob $Thread.Title 'route look'
        $jb = Find-ChatqJob $q.id -Exact
        Set-ChatqProp $jb 'attempts' 1
        if ($Mut) { & $Mut $jb }
        New-ChatqRunLaunch $jb 'route look' $Files $null $csCarry
    }
    $csL = Get-CsLaunch $csA $null
    $csSent = if ($csL.Args.Count -ge 7 -and $csL.Args[4] -eq '-File') { [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($csL.Args[$csL.Args.Count - 1])) } else { '' }
    Check 'a thread whose rollout is held and an extension''s codex runs: the bridge is started in codex''s place - its entry, the thread, rollout, queue id and the codex exe, the headless line as one base64 token' (
        $csL.Exe -eq (Get-ChatqCodexSidebarBridge).Exe -and $csL.Args[5] -like '*codex-sidebar-run.ps1' -and $csL.Args[6] -eq '-Thread' -and $csL.Args[7] -eq $csA.Id -and
        $csL.Args[9] -eq $csA.Path -and $csL.Args[11] -like 'chatq-*-1' -and $csL.Args[12] -eq '-Exe' -and $csL.Args[13] -eq (Find-ChatqExe codex) -and
        $csSent -like 'exec resume --json --skip-git-repo-check -c sandbox_mode=*' -and $csSent -like "* $($csA.Id) -") "$($csL.Args -join ' ') // $csSent"
    Check 'and its stdin, environment and log are exec''s: the prompt, CODEX_HOME' ($csL.StdIn -eq 'route look' -and $csL.SetEnv.Contains('CODEX_HOME')) "$($csL.StdIn)"
    $csL = Get-CsLaunch $csK $null
    Check 'a thread nobody holds runs headless as before: codex exec resume' ($csL.Args[0] -eq 'exec' -and $csL.Exe -eq (Find-ChatqExe codex)) "$($csL.Args -join ' ')"
    $script:ChatProcessTableSeam = { & $csTable 'powershell.exe' }
    $csL = Get-CsLaunch $csA $null
    Check 'held, but the codex is a terminal''s (its parent is no Code): headless' ($csL.Args[0] -eq 'exec') "$($csL.Args -join ' ')"
    $script:ChatProcessTableSeam = { & $csTable 'codex.exe' }
    $csL = Get-CsLaunch $csA $null @([pscustomobject]@{ FullName = 'C:\x\a.png'; Extension = '.png' })
    Check 'held, with an image: headless (the queue carries none)' ($csL.Args[0] -eq 'exec' -and $csL.Args -contains '-i') "$($csL.Args -join ' ')"
    $csL = Get-CsLaunch $csA { param($jb) $jb.runModel = 'gpt-x' }
    Check 'held, with a run model: headless (the sidebar runs the thread on its own settings)' ($csL.Args[0] -eq 'exec' -and $csL.Args -contains '-m') "$($csL.Args -join ' ')"
    $csL = Get-CsLaunch $csA { param($jb) $jb.mode = 'read-only' }
    Check 'held, with a sandbox pick: headless' ($csL.Args[0] -eq 'exec') "$($csL.Args -join ' ')"

    # --- taken: the sidebar runs the queued prompt ------------------------------
    $r = Set-CsCase 'taken'
    $csJa = Invoke-CsJob $csA 'sidebar first prompt'
    $csRpc = Get-CsRpc $r
    $csAdd = @($csRpc | Where-Object { $_.method -eq 'thread/queue/add' })
    $csInit = @($csRpc | Where-Object { $_.method -eq 'initialize' })
    Check 'a taken prompt: the job is done, the sidebar''s reply is its excerpt, codex exec never ran, the queue is empty' (
        $csJa.state -eq 'done' -and $csJa.result.excerpt -like '*fake sidebar reply: sidebar first prompt*' -and -not (Test-CsExecRan $r) -and @(Get-CsQueue).Count -eq 0) "$($csJa.state) $($csJa.result.reason) $($csJa.result.excerpt)"
    Check 'and the app-server was asked for the experimental API, then for one thread/queue/add - the thread, chatq-<job>-1, the prompt as one text input' (
        $csInit.Count -ge 1 -and $csInit[0].params.capabilities.experimentalApi -eq $true -and $csAdd.Count -eq 1 -and $csAdd[0].params.threadId -eq $csA.Id -and
        $csAdd[0].params.clientUserMessageId -eq "chatq-$($csJa.id)-1" -and $csAdd[0].params.input[0].type -eq 'text' -and $csAdd[0].params.input[0].text -eq 'sidebar first prompt') "$($csAdd | ConvertTo-Json -Compress -Depth 6)"
    $csLog = Get-CsLog $csJa
    Check 'and the run log tells the route: chatq.sidebar sidebar, in a stream of codex''s own kind' ($csLog -like '*"type":"chatq.sidebar","route":"sidebar"*' -and $csLog -like '*"type":"turn.completed"*') $csLog

    # --- not taken: taken back, and run headless --------------------------------
    $r = Set-CsCase 'not-taken' @{ codexTakeSec = 1 }
    $csJb = Invoke-CsJob $csB 'nobody takes this'
    $csRpc = Get-CsRpc $r
    $csStdin = if (Test-CsExecRan $r) { [System.IO.File]::ReadAllText((Join-Path $r 'stdin.bin'), $utf8) } else { '' }
    Check 'a prompt the sidebar does not take: listed, deleted, the queue empty - then codex exec ran with the prompt on stdin, the job done as ever' (
        $csJb.state -eq 'done' -and @($csRpc | Where-Object { $_.method -eq 'thread/queue/list' }).Count -eq 1 -and @($csRpc | Where-Object { $_.method -eq 'thread/queue/delete' }).Count -eq 1 -and
        @(Get-CsQueue).Count -eq 0 -and $csStdin -eq 'nobody takes this') "$($csJb.state) $($csJb.result.reason) [$csStdin]"
    Check 'and the run log says why: chatq.sidebar headless, not taken' ((Get-CsLog $csJb) -like '*"type":"chatq.sidebar","route":"headless","why":"not taken"*') (Get-CsLog $csJb)

    # --- busy first -------------------------------------------------------------
    $r = Set-CsCase 'busy'
    $csJc = Invoke-CsJob $csC 'after the user''s own turn'
    $csTook = @($csSide.Took | Where-Object { $_.Thread -eq $csC.Id })
    Check 'the user''s own turn open in the sidebar: the prompt is queued only after it closed, then taken' (
        $csJc.state -eq 'done' -and $csTook.Count -eq 1 -and $csSide.Ctl.OwnClosedAt -and $csTook[0].At -ge $csSide.Ctl.OwnClosedAt) "$($csJc.state) $($csJc.result.reason)"

    # --- outcomes ---------------------------------------------------------------
    $r = Set-CsCase 'limit'
    $csJd = Invoke-CsJob $csD 'this hits the limit'
    Check 'a turn that ends in a usage-limit error with no reply: read as the limit, with its reset (as a codex exec one is)' (
        $csJd.state -ne 'done' -and "$($csJd.result.kind)$($csJd.state)" -match 'limit' -and -not (Test-CsExecRan $r)) "$($csJd.state) $($csJd.result | ConvertTo-Json -Compress -Depth 4)"
    $r = Set-CsCase 'abort'
    $csJe = Invoke-CsJob $csE 'this is stopped'
    Check 'a turn the sidebar''s user stopped: failed, saying so' ($csJe.state -eq 'failed' -and $csJe.result.reason -like '*stopped in the Codex sidebar*') "$($csJe.state) $($csJe.result.reason)"
    $r = Set-CsCase 'drop'
    $csJf = Invoke-CsJob $csF 'the sidebar lets go'
    Check 'a sidebar that lets the rollout go with the turn open: failed, closed mid-turn' ($csJf.state -eq 'failed' -and $csJf.result.reason -like '*closed mid-turn*') "$($csJf.state) $($csJf.result.reason)"
    $r = Set-CsCase 'race' @{ codexTakeSec = 1 }
    $env:FAKE_CODEX_QUEUE_RACE = '1'
    try { $csJg = Invoke-CsJob $csG 'taken as it is deleted' } finally { Remove-Item env:FAKE_CODEX_QUEUE_RACE -EA SilentlyContinue }
    Check 'an item the sidebar takes as it is deleted (the delete says false): followed to its end, done - and codex exec never ran' (
        $csJg.state -eq 'done' -and -not (Test-CsExecRan $r) -and $csJg.result.excerpt -like '*fake sidebar reply: taken as it is deleted*') "$($csJg.state) $($csJg.result.reason)"

    # --- an older codex, a queue that does not answer ---------------------------
    $r = Set-CsCase 'older'
    $env:FAKE_APPSERVER_NOMETHOD = 'thread/queue/add'
    try { $csJh = Invoke-CsJob $csH 'an older codex' } finally { Remove-Item env:FAKE_APPSERVER_NOMETHOD -EA SilentlyContinue }
    Check 'an app-server that knows no thread/queue/add: headless at once, nothing deleted or listed' (
        $csJh.state -eq 'done' -and (Test-CsExecRan $r) -and @(Get-CsRpc $r | Where-Object { $_.method -in 'thread/queue/list', 'thread/queue/delete' }).Count -eq 0 -and
        (Get-CsLog $csJh) -like '*"why":"nothing queued"*') "$($csJh.state) $($csJh.result.reason)"
    $r = Set-CsCase 'hang' @{ codexTakeSec = 1; codexRpcSec = 2 }
    $env:FAKE_SLEEP = '30'; $env:FAKE_APPSERVER_SLEEP_METHOD = 'thread/queue/delete'
    try { $csJi = Invoke-CsJob $csI 'the delete never answers' } finally { Remove-Item env:FAKE_SLEEP, env:FAKE_APPSERVER_SLEEP_METHOD -EA SilentlyContinue }
    Check 'a delete that never answers: failed, saying the prompt may still be waiting there - and codex exec never ran, so it is never sent twice' (
        $csJi.state -eq 'failed' -and $csJi.result.reason -like '*the Codex sidebar''s queue did not answer - the prompt may still be waiting there*' -and -not (Test-CsExecRan $r)) "$($csJi.state) $($csJi.result.reason)"

    # --- a stop while queued: the item is taken back ----------------------------
    $r = Set-CsCase 'stop' @{ codexTakeSec = 60 }
    $csRunWas = $script:ChatqRunTimeoutSec
    $script:ChatqRunTimeoutSec = 6
    try { $csJj = Invoke-CsJob $csJ 'stopped while queued' } finally { $script:ChatqRunTimeoutSec = $csRunWas }
    Check 'a run ended while its prompt is queued (its deadline here, a cancel in general): the item is deleted after the kill, so it never runs later, and codex exec never ran' (
        $csJj.state -eq 'failed' -and @(Get-CsQueue).Count -eq 0 -and -not (Test-CsExecRan $r) -and @(Get-CsRpc $r | Where-Object { $_.method -eq 'thread/queue/delete' }).Count -ge 1) "$($csJj.state) $($csJj.result.reason) queue=$(@(Get-CsQueue).Count)"
    # the bridge's own -Cancel: what chatqd runs after its kill
    $r = Set-CsCase 'cancel'
    $csMsg = 'chatq-cancel-1'
    $null = Invoke-ChatqCodexRpc -Method 'thread/queue/add' -Experimental -CodexHome $codexHome -Params ([ordered]@{ threadId = $csJ.Id; clientUserMessageId = $csMsg; input = @([ordered]@{ type = 'text'; text = 'queued'; text_elements = @() }) })
    $csHadItem = @(Get-CsQueue).Count
    $csBr = Get-ChatqCodexSidebarBridge
    $csBrOut = & $csBr.Exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $csBr.Script -Thread $csJ.Id -Rollout $csJ.Path -MsgId $csMsg -Exe 'x' -ArgLine64 'eA==' -Cancel 2>&1 | Out-String
    $csBrExit = $LASTEXITCODE
    Check 'the bridge started with -Cancel takes the queued item back, runs no turn, and exits 0' ($csHadItem -eq 1 -and @(Get-CsQueue).Count -eq 0 -and $csBrExit -eq 0) "had $csHadItem now $(@(Get-CsQueue).Count) exit $csBrExit $csBrOut"
    Check 'Stop-ChatCodexSidebarRun leaves any other argument list alone' (-not (Stop-ChatCodexSidebarRun @('-p', 'x')) -and -not (Stop-ChatCodexSidebarRun @('-File', 'C:\x\agy-hub-run.ps1'))) ''

    # --- the bridge, in-process: its stdout lines, whole -------------------------
    $csLines = [System.Collections.Generic.List[string]]::new()
    $csArgs = ConvertTo-ChatqArgLine @('exec', 'resume', '--json', '--skip-git-repo-check', '-c', 'sandbox_mode=workspace-write', $csA.Id, '-') -Exe (Find-ChatqExe codex)
    $r = Set-CsCase 'unit-taken'
    $script:ChatCodexSidebarPollSec = 0.5; $script:ChatCodexSidebarTakeSec = 3
    $csCode = Invoke-ChatCodexSidebarRun -Thread $csA.Id -Rollout $csA.Path -MsgId 'chatq-unit-1' -Exe (Find-ChatqExe codex) -ArgLine $csArgs -Prompt 'unit prompt' -CodexHome $codexHome -Emit { param($l) $csLines.Add($l) }
    $csWant = @(
        '{"type":"chatq.sidebar","route":"sidebar"}', "{`"type`":`"thread.started`",`"thread_id`":`"$($csA.Id)`"}", '{"type":"turn.started"}'
        '{"type":"item.completed","item":{"type":"agent_message","text":"fake sidebar reply: unit prompt"}}', '{"type":"turn.completed"}')
    Check 'the bridge, taken: exit 0 and exactly the lines codex exec --json would write, led by the route' ($csCode -eq 0 -and ($csLines -join "`n") -eq ($csWant -join "`n")) ($csLines -join ' | ')
    $csLines.Clear()
    $r = Set-CsCase 'unit-replay'
    $script:ChatCodexSidebarTakeSec = 3
    $csCode = Invoke-ChatCodexSidebarRun -Thread $csR.Id -Rollout $csR.Path -MsgId 'chatq-unit-3' -Exe (Find-ChatqExe codex) -ArgLine $csArgs -Prompt 'replayed prompt' -CodexHome $codexHome -Emit { param($l) $csLines.Add($l) }
    Check 'an earlier finished turn with the same words is history, not the take: the bridge waits for its own and reports that one''s reply' (
        $csCode -eq 0 -and ($csLines -join "`n") -like '*fake sidebar reply: replayed prompt*' -and ($csLines -join "`n") -notlike '*old reply*' -and @($csSide.Took | Where-Object { $_.Thread -eq $csR.Id }).Count -eq 1) ($csLines -join ' | ')
    $csLines.Clear()
    $r = Set-CsCase 'unit-headless'
    $script:ChatCodexSidebarTakeSec = 1
    $csArgsB = ConvertTo-ChatqArgLine @('exec', 'resume', '--json', '--skip-git-repo-check', '-c', 'sandbox_mode=workspace-write', $csB.Id, '-') -Exe (Find-ChatqExe codex)
    $csCode = Invoke-ChatCodexSidebarRun -Thread $csB.Id -Rollout $csB.Path -MsgId 'chatq-unit-2' -Exe (Find-ChatqExe codex) -ArgLine $csArgsB -Prompt 'unit prompt two' -CodexHome $codexHome -Emit { param($l) $csLines.Add($l) }
    $csFixture = @([System.IO.File]::ReadAllLines((Join-Path $here 'fixtures\stream\codex-done.jsonl'), $utf8) | Where-Object { $_.Trim() } | ForEach-Object { $_.Replace('{{SESSION}}', '00000000-0000-4000-8000-000000000000') })
    Check 'the bridge, not taken: the route line, then codex''s own lines through, whole, and its exit code' (
        $csCode -eq 0 -and $csLines[0] -eq '{"type":"chatq.sidebar","route":"headless","why":"not taken"}' -and (($csLines | Select-Object -Skip 1) -join "`n") -eq ($csFixture -join "`n")) ($csLines -join ' | ')
}
finally {
    Stop-FakeCodexSidebar $csSide
    $script:ChatProcessTableSeam = $csTableWas
    foreach ($n in $csWas.Keys) { if ($null -eq $csWas[$n]) { Remove-Item "env:$n" -EA SilentlyContinue } else { Set-Item "env:$n" $csWas[$n] } }
    $script:ChatCodexSidebarPollSec = 1; $script:ChatCodexSidebarTakeSec = 20
    # the throwaway threads leave the sandbox as they came
    foreach ($o in $csMade) { Remove-Item -LiteralPath $o.Path -Force -EA SilentlyContinue }
    $csIdx = Join-Path $codexHome 'session_index.jsonl'
    [System.IO.File]::WriteAllText($csIdx, ((@([System.IO.File]::ReadAllLines($csIdx, $utf8)) | Where-Object { $_ -and $_ -notlike '*sidebar throwaway*' }) -join "`n") + "`n", $utf8)
    foreach ($j in @(Get-ChatqJobs | Where-Object { $_.title -like 'sidebar throwaway*' -or "$($_.path)" -like '*rollout-2026-09-20T11-00-00-*' })) { $null = Remove-ChatqJob $j 'test' }
    $null = Sync-ChatIndex -Provider codex
}
