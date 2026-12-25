# tests/sections/new-chats.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'new chats'
$newDir = Join-Path $sb 'work\fresh project'
$null = New-Item -ItemType Directory -Path $newDir -Force
$nn = New-ChatqJob -Kind new -Cwd $newDir -Prompt "set up the build`nwith tests"
$nj = $nn.Job
$slugNew = ($newDir -replace '[^A-Za-z0-9]', '-')
Check 'a new chat''s job: its session id chosen now, its transcript''s path known, named by the first line' (
    $nj.kind -eq 'new' -and $nj.sessionId -match '^[0-9a-f-]{36}$' -and $nj.title -eq 'set up the build' -and $nj.rule -eq 'new' -and
    $nj.path -eq (Join-Path (Join-Path (Join-Path $claudeHome 'projects') $slugNew) "$($nj.sessionId).jsonl") -and $nj.cwd -eq $newDir -and -not (Test-Path -LiteralPath $nj.path)) "$($nj.title) $($nj.path)"
$env:FAKE_RECORD = $rec
$env:FAKE_NEW_CHAT = '1'
Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
Invoke-ChatqJob $W (Find-ChatqJob $nj.id)
$nj = Find-ChatqJob $nj.id
$argvNew = @([System.IO.File]::ReadAllLines((Join-Path $rec 'argv.txt')))
$si = [Array]::IndexOf($argvNew, '--session-id')
$ni = [Array]::IndexOf($argvNew, '--name')
$rqNew = if (Test-Path -LiteralPath $script:ChatReloadPath) { [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json } else { $null }
Check 'its first run starts the chat with that id and name - no --resume - and it lands where said' (
    $nj.state -eq 'done' -and $si -ge 0 -and $argvNew[$si + 1] -eq $nj.sessionId -and $ni -ge 0 -and $argvNew[$ni + 1] -eq 'set up the build' -and
    $argvNew -notcontains '--resume' -and (Test-Path -LiteralPath $nj.path)) "$($nj.state) $($argvNew -join ' ')"
Check 'and a window on that folder is offered a reload to pick it up' ($rqNew -and $rqNew.kind -eq 'new' -and $rqNew.cwd -eq $newDir -and $rqNew.title -eq 'set up the build') "$($rqNew.kind) $($rqNew.cwd)"
$newRow = Get-ChatqRowById $nj.sessionId -Path $nj.path
$follow = (New-ChatqJob -Row $newRow -Prompt 'now the tests' -Rule 'picked').Job
Invoke-ChatqJob $W (Find-ChatqJob $follow.id)
$argvF = @([System.IO.File]::ReadAllLines((Join-Path $rec 'argv.txt')))
$ri = [Array]::IndexOf($argvF, '--resume')
Check 'the chat it made is a chat like any other: found by id, named, and the next prompt resumes it' (
    $newRow.Title -eq 'set up the build' -and $ri -ge 0 -and $argvF[$ri + 1] -eq $nj.sessionId -and $argvF -notcontains '--session-id' -and
    (Find-ChatqJob $follow.id).state -eq 'done') "$($newRow.Title) $($argvF -join ' ')"
# queued, and then its project folder renamed: Claude Code moved the
# transcript to the new folder's slug. The run finds it there by its id and
# keeps it - never "the chat is gone"
$mvq = (New-ChatqJob -Row $newRow -Prompt 'and the docs' -Rule 'picked').Job
$mvDir = Join-Path (Join-Path $claudeHome 'projects') 'renamed-project'
$null = New-Item -ItemType Directory -Path $mvDir -Force
$mvPath = Join-Path $mvDir "$($nj.sessionId).jsonl"
Move-Item -LiteralPath $nj.path -Destination $mvPath
Invoke-ChatqJob $W (Find-ChatqJob $mvq.id)
$mvq = Find-ChatqJob $mvq.id
$argvM = @([System.IO.File]::ReadAllLines((Join-Path $rec 'argv.txt')))
$ri = [Array]::IndexOf($argvM, '--resume')
Check 'a chat moved to another project folder after its job was queued is found by its id, and kept' (
    $mvq.state -eq 'done' -and $mvq.path -eq $mvPath -and $mvq.group -eq 'renamed-project' -and $ri -ge 0 -and $argvM[$ri + 1] -eq $nj.sessionId) "$($mvq.state) $($mvq.path) $($mvq.result.reason)"
# put back where the rest of the section (and later ones) read it
Move-Item -LiteralPath $mvPath -Destination $nj.path
# queued in a folder renamed since: never run elsewhere, but failed loud,
# the reason naming where the chat works now; the push names no folder
$fgone = (New-ChatqJob -Row $newRow -Prompt 'and the changelog' -Rule 'picked').Job
Set-ChatqProp $fgone 'cwd' "$newDir (old name)"; Save-ChatqJob $fgone
$goneAlerts = [System.Collections.Generic.List[object]]::new()
$realAlert = ${function:Send-ChatqAlert}
Set-Item function:Send-ChatqAlert { param([string]$Event, [string]$Text, [int]$Priority, [switch]$Loud, $Job) $goneAlerts.Add([pscustomobject]@{ Event = $Event; Text = $Text; Loud = [bool]$Loud }); $true }
try { Invoke-ChatqJob $W (Find-ChatqJob $fgone.id) } finally { Set-Item function:Send-ChatqAlert $realAlert }
$fgone = Find-ChatqJob $fgone.id
$ga = @($goneAlerts | Where-Object { $_.Event -eq 'failed' })
Check 'a job whose folder was renamed since fails, not run elsewhere: its reason names the folder the chat works in now, its push loud and folder-free' (
    $fgone.state -eq 'failed' -and $fgone.result.reason -like "*folder is gone*queue it again there*" -and $fgone.result.reason -like "*works in $newDir now*" -and
    $ga.Count -eq 1 -and $ga[0].Loud -and $ga[0].Text -like '*folder gone*' -and $ga[0].Text -notlike "*$sb*") "$($fgone.state) | $($fgone.result.reason) | $($ga.Text) $($ga.Loud)"
# a limit after the prompt reached the new chat: back as a continue into it,
# never a second new chat
$nl = (New-ChatqJob -Kind new -Cwd $newDir -Prompt 'a second new one' -Title 'limited start').Job
$env:FAKE_SCENARIO = Join-Path $here 'fixtures\stream\rejected.jsonl'
Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
Invoke-ChatqJob $W (Find-ChatqJob $nl.id)
$nl = Find-ChatqJob $nl.id
$rqLimited = Test-Path -LiteralPath $script:ChatReloadPath
Remove-Item env:FAKE_SCENARIO
$W.blocked = @{}
# Claude Code writes the limit into the chat as it stops; the continue goes
# only while that is still the chat's last word
$limRec = [ordered]@{ type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); sessionId = $nl.sessionId
    message = [ordered]@{ model = '<synthetic>'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = "You've hit your session limit" }) }
    quotaLimits = [ordered]@{ status = 'rejected'; resetsAt = [DateTimeOffset]::UtcNow.AddHours(2).ToUnixTimeSeconds(); rateLimitType = 'five_hour' }
    error = 'rate_limit'; isApiErrorMessage = $true } | ConvertTo-Json -Compress -Depth 6
[System.IO.File]::AppendAllText($nl.path, $limRec + "`n", $utf8)
Invoke-ChatqJob $W (Find-ChatqJob $nl.id)
$argvL = @([System.IO.File]::ReadAllLines((Join-Path $rec 'argv.txt')))
$stdinL = [System.IO.File]::ReadAllText((Join-Path $rec 'stdin.bin'), $utf8)
$ri = [Array]::IndexOf($argvL, '--resume')
Check 'a new chat limited after its prompt landed goes on as "continue" in that same chat' (
    $nl.retryAs -eq 'continue' -and $ri -ge 0 -and $argvL[$ri + 1] -eq $nl.sessionId -and $stdinL -eq $script:ChatqContinueText -and (Find-ChatqJob $nl.id).state -eq 'done') "$($nl.retryAs) $($argvL -join ' ')"
$rqL = if (Test-Path -LiteralPath $script:ChatReloadPath) { [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json } else { $null }
Check 'its reload is offered when it finishes, not lost with the run the limit cut' (-not $rqLimited -and $rqL.kind -eq 'new' -and $rqL.title -eq 'limited start') "$rqLimited $($rqL.kind) $($rqL.title)"
# a checkpoint note written before the limit (chatq -Checkpoint): the continue
# quotes it; a prompt typed after the note makes it stale and the plain one goes
$ckNote = { param($sid, $text) [ordered]@{ type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); sessionId = $sid
        message = [ordered]@{ model = 'claude-test'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = $text }) } } | ConvertTo-Json -Compress -Depth 6 }
$ckLimit = { param($sid) [ordered]@{ type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); sessionId = $sid
        message = [ordered]@{ model = '<synthetic>'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = "You've hit your session limit" }) }
        quotaLimits = [ordered]@{ status = 'rejected'; resetsAt = [DateTimeOffset]::UtcNow.AddHours(2).ToUnixTimeSeconds(); rateLimitType = 'five_hour' }
        error = 'rate_limit'; isApiErrorMessage = $true } | ConvertTo-Json -Compress -Depth 6 }
$ckUser = { param($sid, $text) [ordered]@{ type = 'user'; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); sessionId = $sid
        message = [ordered]@{ role = 'user'; content = $text } } | ConvertTo-Json -Compress -Depth 6 }
$ckRuns = [ordered]@{}
foreach ($ckCase in 'note', 'typed after') {
    $ck = (New-ChatqJob -Kind new -Cwd $newDir -Prompt "checkpoint $ckCase" -Title "limited $ckCase").Job
    $env:FAKE_SCENARIO = Join-Path $here 'fixtures\stream\rejected.jsonl'
    Invoke-ChatqJob $W (Find-ChatqJob $ck.id)
    $ck = Find-ChatqJob $ck.id
    Remove-Item env:FAKE_SCENARIO
    $W.blocked = @{}
    $ckLines = @(& $ckNote $ck.sessionId "[chatq checkpoint]`nTask: the build`nDone: the config`nNext: the tests")
    if ($ckCase -eq 'typed after') { $ckLines += (& $ckUser $ck.sessionId 'actually, do something else') }
    $ckLines += (& $ckLimit $ck.sessionId)
    [System.IO.File]::AppendAllText($ck.path, ($ckLines -join "`n") + "`n", $utf8)
    # the watcher log's lines this run adds - job numbers are reused, so the lines before are another case's
    $ckLogPath = Join-Path $script:ChatqLogDir 'watcher.log'
    $ckLogN = @(Get-Content -LiteralPath $ckLogPath).Count
    Invoke-ChatqJob $W (Find-ChatqJob $ck.id)
    $ckLog = @(Get-Content -LiteralPath $ckLogPath | Select-Object -Skip $ckLogN) -join "`n"
    $ckRuns[$ckCase] = @{ Job = (Find-ChatqJob $ck.id); Stdin = [System.IO.File]::ReadAllText((Join-Path $rec 'stdin.bin'), $utf8); Pre = $ck; Log = $ckLog }
}
Check 'a continue after a checkpoint note quotes it, with when it was written' (
    $ckRuns['note'].Pre.retryAs -eq 'continue' -and $ckRuns['note'].Stdin.StartsWith("$($script:ChatqContinueText) The usage limit cut you off; this is the checkpoint note you wrote at ") -and
    $ckRuns['note'].Stdin -like "*before the cut-off:`n`nTask: the build`nDone: the config`nNext: the tests`n`nWork after the note may be half done*" -and
    $ckRuns['note'].Stdin -notlike '*[[]chatq checkpoint]*' -and $ckRuns['note'].Job.state -eq 'done') $ckRuns['note'].Stdin
Check 'and says so in the watcher log' ($ckRuns['note'].Log -like "*#$($ckRuns['note'].Job.seq) continue quotes its checkpoint note from *") ''
Check 'a prompt typed after the note makes it stale: the plain continue goes' (
    $ckRuns['typed after'].Pre.retryAs -eq 'continue' -and $ckRuns['typed after'].Stdin -eq $script:ChatqContinueText -and
    $ckRuns['typed after'].Log -notlike '*continue quotes*') $ckRuns['typed after'].Stdin
foreach ($x in @($ckRuns.Values)) { $null = Remove-ChatqJob (Find-ChatqJob $x.Job.id) 'test' }
# a continue that quotes a note is still a continue to the watcher (the text is not
# the test): limited again it stays one - its retryAs kept, its autoContinue as it was,
# its label "continue" - and an auto job's label is "auto-continue". The next
# continue goes plain: the one before it is a prompt typed after the note.
$ckAlerts = [System.Collections.Generic.List[object]]::new()
$ckRealAlert = ${function:Send-ChatqAlert}
Set-Item function:Send-ChatqAlert { param([string]$Event, [string]$Text, [int]$Priority, [switch]$Loud, $Job) $ckAlerts.Add([pscustomobject]@{ Event = $Event; Text = $Text }); $true }
try {
    $ckLimitedNew = {
        param($title)
        $c = (New-ChatqJob -Kind new -Cwd $newDir -Prompt "checkpoint $title" -Title $title).Job
        $env:FAKE_SCENARIO = Join-Path $here 'fixtures\stream\rejected.jsonl'
        Invoke-ChatqJob $W (Find-ChatqJob $c.id)
        Remove-Item env:FAKE_SCENARIO
        $W.blocked = @{}
        $c = Find-ChatqJob $c.id
        $ln = @((& $ckNote $c.sessionId "[chatq checkpoint]`nTask: twice`nNext: the docs"), (& $ckLimit $c.sessionId))
        [System.IO.File]::AppendAllText($c.path, ($ln -join "`n") + "`n", $utf8)
        $c
    }
    $cr = & $ckLimitedNew 'limited twice'
    Set-ChatqProp $cr 'autoContinue' $false; Save-ChatqJob $cr
    $ckAlerts.Clear()
    $env:FAKE_SCENARIO = Join-Path $here 'fixtures\stream\rejected.jsonl'
    $env:FAKE_LAND = $cr.path
    Invoke-ChatqJob $W (Find-ChatqJob $cr.id)
    Remove-Item env:FAKE_SCENARIO; Remove-Item env:FAKE_LAND
    $W.blocked = @{}
    $cr2 = Find-ChatqJob $cr.id
    $cr2Stdin = [System.IO.File]::ReadAllText((Join-Path $rec 'stdin.bin'), $utf8)
    $cr2Start = @($ckAlerts | Where-Object { $_.Event -eq 'started' })
    # the continue just sent sits in the chat after the note: the next one is plain
    [System.IO.File]::AppendAllText($cr2.path, (& $ckLimit $cr2.sessionId) + "`n", $utf8)
    Invoke-ChatqJob $W (Find-ChatqJob $cr.id)
    $cr3 = Find-ChatqJob $cr.id
    $cr3Stdin = [System.IO.File]::ReadAllText((Join-Path $rec 'stdin.bin'), $utf8)
    # an auto job quoting a note: its label
    $ca = & $ckLimitedNew 'auto quoting'
    Set-ChatqProp $ca 'auto' $true; Save-ChatqJob $ca
    $ckAlerts.Clear()
    Invoke-ChatqJob $W (Find-ChatqJob $ca.id)
    $caStart = @($ckAlerts | Where-Object { $_.Event -eq 'started' })
    $caStdin = [System.IO.File]::ReadAllText((Join-Path $rec 'stdin.bin'), $utf8)
}
finally {
    Set-Item function:Send-ChatqAlert $ckRealAlert
    Remove-Item env:FAKE_SCENARIO -EA SilentlyContinue; Remove-Item env:FAKE_LAND -EA SilentlyContinue
}
Check 'a quoted continue limited again stays a continue: queued, retryAs kept, autoContinue not set, its stdin quoting the note, its start alert "continue" and not the quote' (
    $cr2.state -eq 'queued' -and $cr2.retryAs -eq 'continue' -and $cr2.autoContinue -eq $false -and $cr2Stdin -like "*Task: twice*" -and
    $cr2Start.Count -eq 1 -and $cr2Start[0].Text.EndsWith(' continue') -and $cr2Start[0].Text -notlike '*usage limit*') "$($cr2.state) $($cr2.retryAs) $($cr2.autoContinue) | $($cr2Start.Text)"
Check 'the continue after that is plain: the one before it is a prompt typed after the note' (
    $cr3.state -eq 'done' -and $cr3Stdin -eq $script:ChatqContinueText) "$($cr3.state) $cr3Stdin"
Check 'an auto job''s quoted continue is labelled auto-continue' (
    $caStdin -like '*Task: twice*' -and $caStart.Count -eq 1 -and $caStart[0].Text -like '*auto-continue*' -and $caStart[0].Text -notlike '*usage limit*') "$($caStart.Text) $caStdin"
# a bridge that did not start, on a continue that quotes a note: it is not retried as a new prompt
$pf = & $ckLimitedNew 'bridge failed'
$pfPre = Find-ChatqJob $pf.id
Set-ChatqProp $pfPre 'kind' 'continue'; Set-ChatqProp $pfPre 'retryAs' $null; Set-ChatqProp $pfPre 'startedAt' ((Get-Date).ToUniversalTime().AddMinutes(-1).ToString('o')); Save-ChatqJob $pfPre
$pfPrompt = (Get-ChatqContinuePrompt $pfPre).Text
[System.IO.File]::AppendAllText($pfPre.path, (& $ckUser $pf.sessionId $pfPrompt) + "`n", $utf8)
Complete-ChatqPermitStartFailure $W $pfPre ([pscustomobject]@{ kind = 'failed'; reason = 'mcp chatqpermit failed' }) $pfPrompt
$pfAfter = Find-ChatqJob $pf.id
Check 'a bridge that did not start, on a continue that quotes a note: queued once more, retryAs not set as for a new prompt, autoContinue off' (
    $pfPrompt -like '*checkpoint note*' -and $pfAfter.state -eq 'queued' -and -not $pfAfter.retryAs -and $pfAfter.autoContinue -eq $false -and $pfAfter.permitOff -eq $true) "$($pfAfter.state) [$($pfAfter.retryAs)] $($pfAfter.autoContinue)"
foreach ($x in @($cr, $ca, $pf)) { $null = Remove-ChatqJob (Find-ChatqJob $x.id) 'test' }
Remove-Item -LiteralPath $script:ChatqPermitFailPath -Force -EA SilentlyContinue
# Claude filed it under a folder name that is not the slug - a path over 200
# characters, or CLAUDE_CODE_PROJECT_DIR_NAME: found by its id and kept, and
# never started twice with --session-id, which Claude refuses. Its title goes
# through claude.cmd - cmd.exe - with nothing cmd would take as its own.
$env:CLAUDE_CODE_PROJECT_DIR_NAME = 'named-elsewhere'
$nr = (New-ChatqJob -Kind new -Cwd $newDir -Prompt 'filed elsewhere' -Title 'Use "quotes" & more').Job
Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
Invoke-ChatqJob $W (Find-ChatqJob $nr.id)
$nr = Find-ChatqJob $nr.id
$argvR = @([System.IO.File]::ReadAllLines((Join-Path $rec 'argv.txt')))
$ni = [Array]::IndexOf($argvR, '--name')
$wantR = Join-Path (Join-Path (Join-Path $claudeHome 'projects') 'named-elsewhere') "$($nr.sessionId).jsonl"
$rqR = if (Test-Path -LiteralPath $script:ChatReloadPath) { [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json } else { $null }
Check 'a title through claude.cmd keeps its words and loses what cmd.exe would run' ($ni -ge 0 -and $argvR[$ni + 1] -eq 'Use quotes more' -and $argvR -contains 'stream-json') ($argvR -join ' ')
Check 'a new chat filed under another folder name is found by its id, and kept' (
    $nr.state -eq 'done' -and $nr.path -eq $wantR -and $nr.group -eq 'named-elsewhere' -and $rqR.kind -eq 'new') "$($nr.state) $($nr.path) $($rqR.kind)"
$null = Reset-ChatqJob $nr
Invoke-ChatqJob $W (Find-ChatqJob $nr.id)
$argvR2 = @([System.IO.File]::ReadAllLines((Join-Path $rec 'argv.txt')))
Check 'and a requeue resumes it' ((Find-ChatqJob $nr.id).state -eq 'done' -and $argvR2 -contains '--resume' -and $argvR2 -notcontains '--session-id') ($argvR2 -join ' ')
Remove-Item env:CLAUDE_CODE_PROJECT_DIR_NAME
# its transcript deleted since: the continue fails as a chat gone - never a
# fresh chat whose only prompt is "continue"
Remove-Item -LiteralPath $nr.path -Force
$null = Reset-ChatqJob (Find-ChatqJob $nr.id)
Remove-Item -LiteralPath (Join-Path $rec 'argv.txt') -Force
Invoke-ChatqJob $W (Find-ChatqJob $nr.id)
$gone = Find-ChatqJob $nr.id
Check 'a new chat deleted since is gone: no second start' ($gone.state -eq 'failed' -and $gone.result.reason -like '*chat is gone*' -and -not (Test-Path -LiteralPath (Join-Path $rec 'argv.txt'))) "$($gone.state) $($gone.result.reason)"
Remove-Item env:FAKE_NEW_CHAT, env:FAKE_RECORD
$noDir = New-ChatqJob -Kind new -Cwd (Join-Path $sb 'no such folder') -Prompt 'x'
$noText = New-ChatqJob -Kind new -Cwd $newDir -Prompt ' '
$cutOk = try { $null = Get-ChatqCutOffChats (@(Get-ChatqJobs) + @([pscustomobject]@{ state = 'queued'; sessionId = $null })); $true } catch { $false }
Check 'a folder that is not there, or no prompt, makes no job; a job with no session never breaks the cut-off list' (
    $noDir.Code -eq 'info' -and $noText.Code -eq 'empty' -and $cutOk) "$($noDir.Error) / $($noText.Code) / $cutOk"
# a drive's root: C:\, not C: - which as a working folder means wherever
# that drive last was - and Claude's slug for it, C--
$driveRoot = [System.IO.Path]::GetPathRoot($sb)
$nroot = (New-ChatqJob -Kind new -Cwd $driveRoot -Prompt 'at the root').Job
$rootSlug = ($driveRoot -replace '[^A-Za-z0-9]', '-')
Check 'a new chat at a drive''s root keeps the root, and the slug Claude gives it' (
    $nroot.cwd -eq $driveRoot -and $nroot.group -eq $rootSlug -and (Get-ChatSlug 'D:\a\b\') -eq 'D--a-b' -and (Get-ChatSlug 'C:\') -eq 'C--') "$($nroot.cwd) $($nroot.group)"
foreach ($x in $nj, $follow, $mvq, $fgone, $nl, $nr, $nroot) { $null = Remove-ChatqJob (Find-ChatqJob $x.id) 'test' }
# chatq -New on the mode and model given, said as a new chat's; a model no
# claude.cmd could be handed refused before anything is queued. Its folder,
# -Continue and a folder not there are tests/sections/attachments.ps1's.
$cnWatch = ${function:Start-ChatqWatcher}
${function:Start-ChatqWatcher} = { param([string]$Wake) $true }
$cnBefore = @(Get-ChatqJobs).Count
try {
    $cnSaid = (chatq -New $newDir 'Parser rewrite' -Prompt 'plan the rewrite first' -Mode plan -Model sonnet 6>&1 | Out-String -Width 400)
    $cnWhat = (chatq -New $newDir -Prompt 'x' -WhatIf 6>&1 | Out-String -Width 400)
    $cnModel = (chatq -New $newDir -Prompt 'x' -Model 'sonnet "4"' 6>&1 | Out-String -Width 400)
}
finally { ${function:Start-ChatqWatcher} = $cnWatch }
$cnJobs = @(Get-ChatqJobs | Where-Object { $_.kind -eq 'new' -and $_.title -eq 'Parser rewrite' })
$cn = $cnJobs[0]
Check 'chatq -New queues a new chat''s first prompt: named, in the mode and on the model given' (
    $cnJobs.Count -eq 1 -and $cn.cwd -eq $newDir -and $cn.mode -eq 'plan' -and $cn.runModel -eq 'sonnet' -and $cn.sessionId -match '^[0-9a-f-]{36}$' -and
    (Read-ChatqPrompt $cn) -eq 'plan the rewrite first' -and $cnSaid -match "queued #$($cn.seq) " -and $cnSaid -like "*plan (given)*$newDir*" -and
    $cnWhat -like "*(as a new chat starts)*$newDir*-WhatIf: nothing queued*") "$cnSaid / $cnWhat"
Check 'chatq -New refuses a model holding a quote, and queues nothing' (
    $cnModel -like "*-Model 'sonnet ""4""': a model's name holds no space, quote or %*" -and
    @(Get-ChatqJobs).Count -eq $cnBefore + 1) "$cnModel"
# the console's chips change a waiting job's mode and model through here
$raNo = Set-ChatqJobRunAs $cn 'model' 'opus 4'
$raMode = Set-ChatqJobRunAs $cn 'mode' 'acceptEdits'
$raBack = Set-ChatqJobRunAs $cn 'model' ''
$cnNow = Find-ChatqJob $cn.id -Exact
$cxJob = [pscustomobject]@{ seq = 99; state = 'queued'; provider = 'codex'; title = 'x' }
$doneJob = [pscustomobject]@{ seq = 98; state = 'done'; provider = 'claude'; title = 'x' }
Check 'a waiting Claude job''s mode and model change and are kept; a Claude mode for a Codex job, one already sent and a model with a space are refused' (
    $raNo -like "*a model's name holds no space*" -and -not $raMode -and -not $raBack -and $cnNow.mode -eq 'acceptEdits' -and -not $cnNow.runModel -and
    (Set-ChatqJobRunAs $cxJob 'mode' 'plan') -like '*Codex*' -and (Set-ChatqJobRunAs $doneJob 'mode' 'plan') -like '#98 is done*') "$raNo / $raMode / $($cnNow.mode) $($cnNow.runModel)"
foreach ($x in $cnJobs) { $null = Remove-ChatqJob $x 'test' }
# chatq -New without -Prompt: the editor tab, its slot taken for the tab
# and given up once read - the job takes a number of its own, and a tab
# left empty queues nothing and holds none. With -Attach the file goes into
# the job's folder by its own name; -Paste's text goes under the prompt given.
$cnEdFn = ${function:Invoke-ChatqEditor}
$script:CnEdSaw = [System.Collections.Generic.List[object]]::new()
$script:CnEdSay = 'written in the tab'
$cnEdBefore = @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Directory -EA SilentlyContinue | ForEach-Object FullName)
$cnAtt = Join-Path $sb 'new-chat-notes.txt'
[System.IO.File]::WriteAllText($cnAtt, 'the notes', $utf8)
${function:Start-ChatqWatcher} = { param([string]$Wake) $true }
${function:Invoke-ChatqEditor} = {
    param([string]$Path, [switch]$NoWait)
    $noBom = New-Object System.Text.UTF8Encoding $false
    $script:CnEdSaw.Add([pscustomobject]@{ Path = $Path; Was = (Test-Path -LiteralPath $Path)
            Dirs = @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Directory | ForEach-Object FullName) })
    [System.IO.File]::WriteAllText($Path, [System.IO.File]::ReadAllText($Path, $noBom) + $script:CnEdSay, $noBom)
}
try {
    $cnEdOut = (chatq -New $newDir 'Edited first' -Mode plan 6>&1 | Out-String -Width 400)
    $script:CnEdSay = ''
    $cnEdNo = (chatq -New $newDir 'Never queued' 6>&1 | Out-String -Width 400)
    $cnAttOut = (chatq -New $newDir 'With a file' -Prompt 'read the notes' -Attach $cnAtt 6>&1 | Out-String -Width 400)
    $script:ChatqClipboardSeam = { [pscustomobject]@{ Image = $null; Files = @(); Text = 'from the clipboard' } }
    $cnEdCalls = $script:CnEdSaw.Count
    $null = (chatq -New $newDir 'Pasted under' -Prompt 'look:' -Paste 6>&1 | Out-String -Width 400)
    $cnEdAfter = $script:CnEdSaw.Count
}
finally { ${function:Invoke-ChatqEditor} = $cnEdFn; ${function:Start-ChatqWatcher} = $cnWatch; $script:ChatqClipboardSeam = $null }
$cnBy = { param($t) @(Get-ChatqJobs | Where-Object { $_.kind -eq 'new' -and $_.title -eq $t }) }
$cnSeqOf = { param($p) if ((Split-Path $p -Leaf) -match '^#(\d+) ') { [int]$Matches[1] } else { -1 } }
# @() at each call: a scriptblock's one-job array comes back unrolled, and
# a lone [pscustomobject] has no .Count in Windows PowerShell 5.1
$cnEd = @(& $cnBy 'Edited first')
$cnS1 = $script:CnEdSaw[0]; $cnS2 = $script:CnEdSaw[1]
$cnD1 = @($cnS1.Dirs | Where-Object { $_ -notin $cnEdBefore })
$cnD2 = @($cnS2.Dirs | Where-Object { $_ -notin $cnEdBefore -and $_ -notin $cnD1 -and $_ -ne (Join-Path $script:ChatqQueueDir $cnEd[0].id) })
# the job takes the slot's number back, and with the same name its prompt
# file is the slot's path again: one file holds that number, the job's -
# besides a done job's, whose number is free again once it ended (New-ChatqSeq)
$cnDone = @{}; foreach ($x in @(Get-ChatqJobs | Where-Object { $_.state -notin 'queued', 'running', 'needs-input', 'failed' })) { $cnDone[[string]$x.promptFile] = $true }
$cnHold = @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -File -Filter "#$($cnEd[0].seq) *" -EA SilentlyContinue | Where-Object { -not $cnDone[$_.Name] })
Check 'chatq -New with no -Prompt opens the editor on a slot of its own, and queues what was written there; the slot''s folder is gone, its number the job''s alone, and no file is said missed' (
    $cnEd.Count -eq 1 -and (Read-ChatqPrompt $cnEd[0]) -eq 'written in the tab' -and $cnEd[0].mode -eq 'plan' -and $cnS1.Was -and $cnD1.Count -eq 1 -and
    $cnHold.Count -eq 1 -and -not (Test-Path -LiteralPath $cnD1[0]) -and $cnEd[0].seq -eq (& $cnSeqOf $cnS1.Path) -and
    $cnEdOut -match "queued #$($cnEd[0].seq) " -and $cnEdOut -notlike '*could not take in*') "$($cnEd.Count) $($cnEd.seq) [$(Read-ChatqPrompt $cnEd[0])] $($cnEd[0].mode) $($cnS1.Was) $(($cnHold | ForEach-Object Name) -join ',') $($cnD1 -join ',') | $cnEdOut"
$cnAj = @(& $cnBy 'With a file')
Check 'a tab left empty queues nothing: its slot''s file and folder go, and the next job takes the number it held' (
    -not @(& $cnBy 'Never queued').Count -and $cnEdNo -like '*cancelled - nothing queued*' -and -not (Test-Path -LiteralPath $cnS2.Path) -and $cnD2.Count -eq 1 -and
    -not (Test-Path -LiteralPath $cnD2[0]) -and $cnAj.Count -eq 1 -and $cnAj[0].seq -eq (& $cnSeqOf $cnS2.Path)) "$cnEdNo | $($cnS2.Path) $($cnD2 -join ',') | $($cnAj.seq)"
$cnPu = @(& $cnBy 'Pasted under')
Check 'chatq -New -Attach keeps the file''s name in the job''s folder; -Paste''s text goes under -Prompt, the editor never opened' (
    $cnAj.Count -eq 1 -and @(Get-ChatqAttachments $cnAj[0]).Count -eq 1 -and @(Get-ChatqAttachments $cnAj[0])[0].Name -eq 'new-chat-notes.txt' -and
    (Read-ChatqPrompt $cnAj[0]) -eq 'read the notes' -and $cnPu.Count -eq 1 -and (Read-ChatqPrompt $cnPu[0]) -eq "look:`n`nfrom the clipboard" -and
    $cnEdCalls -eq 2 -and $cnEdAfter -eq 2) "$cnAttOut | $($cnPu.Count) $cnEdCalls $cnEdAfter"
foreach ($x in @($cnEd) + @($cnAj) + @($cnPu)) { if ($x) { $null = Remove-ChatqJob $x 'test' } }

# chatq -New -Provider antigravity: a new agy chat, made by its first run. The
# job has no id and no path (agy gives the id in its init line, tests/sections/
# watcher.ps1 runs it); the mode is checked against agy's; -Worktree and a mix
# of providers are refused with nothing queued.
${function:Start-ChatqWatcher} = { param([string]$Wake) $true }
# the editor path too (no -Prompt): the tab is the stub above, writing what the case says
$script:CnEdSay = 'agy written in the tab'
${function:Invoke-ChatqEditor} = {
    param([string]$Path, [switch]$NoWait)
    $noBom = New-Object System.Text.UTF8Encoding $false
    [System.IO.File]::WriteAllText($Path, [System.IO.File]::ReadAllText($Path, $noBom) + $script:CnEdSay, $noBom)
}
$cnAgN0 = @(Get-ChatqJobs).Count
try {
    $null = (chatq -New $newDir 'Agy editor' -Mode acceptEdits -Provider antigravity 6>&1 | Out-String -Width 400)
    $null = (chatq -New $newDir 'Agy capitals' -Prompt 'in capitals' -Provider ANTIGRAVITY 6>&1 | Out-String -Width 400)
    $cnAgSaid = (chatq -New $newDir 'Agy rewrite' -Prompt 'plan it' -Mode plan -Provider antigravity 6>&1 | Out-String -Width 400)
    $cnAgWt = (chatq -New $newDir -Prompt 'x' -Provider antigravity -Worktree 6>&1 | Out-String -Width 400)
    $cnAgSpare = (chatq -New $newDir -Prompt 'x' -Provider antigravity -WhenSpare 6>&1 | Out-String -Width 400)
    $cnAgMode = (chatq -New $newDir -Prompt 'x' -Provider antigravity -Mode bypassPermissions 6>&1 | Out-String -Width 400)
    $cnAgBox = (chatq -New $newDir -Prompt 'x' -Provider antigravity -Sandbox read-only 6>&1 | Out-String -Width 400)
    $cnAgMix = (chatq -New $newDir -Prompt 'x' -Provider claude, antigravity 6>&1 | Out-String -Width 400)
    $cnAgCodex = (chatq -New $newDir -Prompt 'x' -Provider codex 6>&1 | Out-String -Width 400)
}
finally { ${function:Invoke-ChatqEditor} = $cnEdFn; ${function:Start-ChatqWatcher} = $cnWatch }
$cnAg = @(Get-ChatqJobs | Where-Object { $_.kind -eq 'new' -and $_.provider -eq 'antigravity' -and $_.title -eq 'Agy rewrite' })
$cnAgEd = @(Get-ChatqJobs | Where-Object { $_.kind -eq 'new' -and $_.title -eq 'Agy editor' })
$cnAgCap = @(Get-ChatqJobs | Where-Object { $_.kind -eq 'new' -and $_.title -eq 'Agy capitals' })
Check 'chatq -New -Provider antigravity with no -Prompt queues what the editor tab held, as a new agy chat with no id and no path, in the mode given; ANTIGRAVITY in capitals is the same chat' (
    $cnAgEd.Count -eq 1 -and $cnAgEd[0].provider -eq 'antigravity' -and -not $cnAgEd[0].sessionId -and -not $cnAgEd[0].path -and $cnAgEd[0].mode -eq 'acceptEdits' -and
    (Read-ChatqPrompt $cnAgEd[0]) -eq 'agy written in the tab' -and (Test-ChatqFreshChat $cnAgEd[0]) -and
    $cnAgCap.Count -eq 1 -and $cnAgCap[0].provider -eq 'antigravity' -and -not $cnAgCap[0].sessionId -and -not $cnAgCap[0].path -and (Test-ChatqFreshChat $cnAgCap[0])) "$($cnAgEd | ConvertTo-Json -Compress -Depth 3) | $($cnAgCap | ConvertTo-Json -Compress -Depth 3)"
Check 'chatq -New -Provider antigravity queues a new agy chat: kind new, no id, no path, its folder the one given, in the mode given; it says the first run makes the chat' (
    $cnAg.Count -eq 1 -and $cnAg[0].provider -eq 'antigravity' -and -not $cnAg[0].sessionId -and -not $cnAg[0].path -and $cnAg[0].cwd -eq $newDir -and $cnAg[0].mode -eq 'plan' -and
    $cnAgSaid -like '*a new chat*antigravity*' -and $cnAgSaid -like '*its first run makes the chat*') "$cnAgSaid | $($cnAg | ConvertTo-Json -Compress -Depth 3)"
Check 'and it is fresh until the run gives it an id: Test-ChatqFreshChat says so, as it does not for a Claude new chat with its id chosen' (
    (Test-ChatqFreshChat $cnAg[0]) -and -not (Test-ChatqFreshChat ([pscustomobject]@{ provider = 'antigravity'; kind = 'new'; sessionId = '6f708192-6666-4f66-8f66-ffffffffff06'; path = $null }))) ''
Check 'a worktree, a mode agy has no word for, a Codex sandbox, two providers and Codex are each refused, nothing more queued' (
    $cnAgWt -like '*-Worktree is for a Claude chat - nothing queued*' -and $cnAgMode -like '*not bypassPermissions*nothing queued*' -and
    $cnAgBox -like '*-Sandbox is for a Codex chat*' -and $cnAgMix -like '*one provider*' -and $cnAgCodex -like '*Codex*' -and
    @(Get-ChatqJobs).Count -eq $cnAgN0 + 3) "$cnAgWt | $cnAgMode | $cnAgBox | $cnAgMix | $cnAgCodex | $(@(Get-ChatqJobs).Count) vs $cnAgN0"
Check 'chatq -New -Provider antigravity -WhenSpare is refused, as it is for an existing agy chat (spare quota waits only a Claude job, so the job would have run at once): nothing queued' (
    $cnAgSpare -like '*-WhenSpare is for a Claude chat - Antigravity has its own limit; nothing queued*' -and $cnAgSpare -notlike '*a new chat*' -and
    @(Get-ChatqJobs | Where-Object { $_.kind -eq 'new' -and $_.whenSpare }).Count -eq 0) $cnAgSpare
foreach ($x in @($cnAg) + @($cnAgEd) + @($cnAgCap)) { $null = Remove-ChatqJob $x 'test' }

# chatq -New -Worktree: the job's first run makes a git worktree on a branch of
# its own, beside the repo, and the chat is made - and found again - there.
# Scratch repos under the sandbox; $sb sits inside this tool's own checkout, so
# the refusals that need "no repository" stop git's search at the sandbox.
Section 'chatq -New -Worktree'
$wtRoot = Join-Path $sb 'wt'
$wtRepo = Join-Path $wtRoot 'app'
$wtEmpty = Join-Path $wtRoot 'empty'
$wtConf = Join-Path $wtRoot 'conf'
$wtHomeDir = Join-Path $wtRoot 'app.chatq-worktrees'
$wtId = @('-c', 'user.email=wt@example.invalid', '-c', 'user.name=wt', '-c', 'commit.gpgsign=false')
foreach ($d in (Join-Path $wtRepo 'native'), (Join-Path $wtRepo 'scratch'), $wtEmpty, $wtConf) { $null = New-Item -ItemType Directory -Path $d -Force }
foreach ($d in $wtRepo, $wtEmpty, $wtConf) { & git -c init.defaultBranch=main init -q $d; & git -C $d config core.autocrlf false }
[System.IO.File]::WriteAllText((Join-Path $wtRepo 'a.txt'), "one`n", $utf8)
[System.IO.File]::WriteAllText((Join-Path $wtRepo 'native\n.txt'), "n`n", $utf8)
[System.IO.File]::WriteAllText((Join-Path $wtConf 'c.txt'), "c`n", $utf8)
& git -C $wtRepo add -A
& git -C $wtRepo @wtId commit -q -m seed
& git -C $wtConf add -A
& git -C $wtConf @wtId commit -q -m seed
$wtHead = (& git -C $wtRepo rev-parse HEAD) | Select-Object -First 1
Check 'a branch''s name from a title: lower-case words, one dash between, 30 characters at most; no letters or digits at all is chat' (
    (ConvertTo-ChatqBranchSlug 'Fix parser!  (v2)') -ceq 'fix-parser-v2' -and (ConvertTo-ChatqBranchSlug (U '\uD30C\uC11C \uC218\uC815')) -ceq 'chat' -and
    (ConvertTo-ChatqBranchSlug ('A' * 50)) -ceq ('a' * 30) -and (ConvertTo-ChatqBranchSlug 'one two three four five six seven') -ceq 'one-two-three-four-five-six-se') (ConvertTo-ChatqBranchSlug 'one two three four five six seven')

# what is refused, each with nothing queued
$env:GIT_CEILING_DIRECTORIES = $sb
${function:Start-ChatqWatcher} = { param([string]$Wake) $true }
$wtN0 = @(Get-ChatqJobs).Count
$wtSay = { param([scriptblock]$Run) (& $Run 6>&1 | Out-String -Width 400) }
try {
    $wtNoRepo = & $wtSay { chatq -New $newDir -Prompt 'x' -Worktree }
    $wtNoCommit = & $wtSay { chatq -New $wtEmpty -Prompt 'x' -Worktree }
    $wtUntracked = & $wtSay { chatq -New (Join-Path $wtRepo 'scratch') -Prompt 'x' -Worktree }
    $wtOldChat = & $wtSay { chatq 'card redesign' -Prompt 'x' -Worktree }
    $wtAlone = & $wtSay { chatq -Worktree }
    $wtNumber = & $wtSay { chatq 3 -Worktree }
    $wtEvery = & $wtSay { chatq -New $wtRepo -Prompt 'x' -Every 2h -Worktree }
}
finally { Remove-Item env:GIT_CEILING_DIRECTORIES -EA SilentlyContinue }
$wtOldWhy = "-Worktree is for a new chat - chatq -New <folder> -Worktree. An existing chat is filed under the folder it runs in, so it cannot move to a worktree and stay the same chat; nothing queued"
Check 'chatq -Worktree is refused without a repository, without a commit, for a folder not in HEAD, for an existing chat, alone, by number and with -Every: each said, nothing queued' (
    $wtNoRepo -like "*$newDir is not in a git repository - -Worktree needs one; nothing queued*" -and
    $wtNoCommit -like "*the repository at * has no commit yet - a worktree starts from one; nothing queued*" -and
    $wtUntracked -like '*scratch is not in HEAD (untracked or ignored here) - a worktree holds HEAD''s files only; nothing queued*' -and
    $wtOldChat -like "*$wtOldWhy*" -and $wtAlone -like "*$wtOldWhy*" -and $wtNumber -like "*$wtOldWhy*" -and
    $wtEvery -like '*-Every repeats a prompt for an existing chat*nothing queued*' -and @(Get-ChatqJobs).Count -eq $wtN0) "$wtNoRepo | $wtNoCommit | $wtUntracked | $wtOldChat | $wtAlone | $wtNumber | $wtEvery"

# queued on a repo with changes: said, and the job holds where it starts from
[System.IO.File]::WriteAllText((Join-Path $wtRepo 'a.txt'), "two`n", $utf8)
[System.IO.File]::WriteAllText((Join-Path $wtRepo 'untracked.txt'), "u`n", $utf8)
$wtStatus0 = (@(& git -C $wtRepo status --porcelain) -join '|')
try {
    $wtWhatIf = & $wtSay { chatq -New $wtRepo -Prompt 'x' -Worktree -WhatIf }
    $wtQueued = & $wtSay { chatq -New $wtRepo 'Fix parser' -Prompt 'make the parser tests pass' -Worktree }
}
finally { ${function:Start-ChatqWatcher} = $cnWatch }
$wj = @(Get-ChatqJobs | Where-Object { $_.title -eq 'Fix parser' })[0]
Check 'chatq -New -Worktree says where it starts from and that the changes here stay out; the job holds its folder and repo, no branch yet, its cwd the folder; -WhatIf queues nothing' (
    $wtWhatIf -like '*in a worktree of its own: a new branch chatq/<n>-<name> from HEAD of main (*now), beside the repo in *app.chatq-worktrees*-WhatIf: nothing queued*' -and
    $wtQueued -like '*its 2 uncommitted changes here stay out of it - it starts from HEAD*' -and
    $wtQueued -like '*it runs in a worktree of its own - chatqlist names the branch once it is made*' -and
    $wj -and $wj.kind -eq 'new' -and $wj.cwd -eq $wtRepo -and $wj.worktree.from -eq $wtRepo -and $wj.worktree.repo -eq $wtRepo -and $wj.worktree.sub -eq '' -and
    -not $wj.worktree.PSObject.Properties['branch'] -and @(Get-ChatqJobs | Where-Object { $_.kind -eq 'new' -and $_.worktree }).Count -eq 1) "$wtWhatIf | $wtQueued | $($wj | ConvertTo-Json -Compress -Depth 4)"
$wtListOpen = (& { Write-ChatqList } 6>&1 | Out-String -Width 400)
Check 'chatqlist says a job waits for a worktree of its own' ($wtListOpen -like '*in a new worktree*') $wtListOpen

# its first run: the worktree, the branch, the chat made there
$env:FAKE_RECORD = $rec
$env:FAKE_NEW_CHAT = '1'
$wtAlertsFrom = if (Test-Path -LiteralPath (Join-Path $script:ChatqLogDir 'alerts.log')) { [System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'alerts.log'), $utf8).Count } else { 0 }
Invoke-ChatqJob $W (Find-ChatqJob $wj.id)
$wj = Find-ChatqJob $wj.id
$wtName = "$($wj.seq)-fix-parser"
$wtPath = Join-Path $wtHomeDir $wtName
$wtArgv = @([System.IO.File]::ReadAllLines((Join-Path $rec 'argv.txt')))
$wtListed = ((@(& git -C $wtRepo worktree list --porcelain) -join "`n") -replace '/', '\')
$wtTip = (& git -C $wtRepo rev-parse "chatq/$wtName") | Select-Object -First 1
$wtSlug = Get-ChatSlug $wtPath
$wtWantPath = Join-Path (Join-Path (Join-Path $claudeHome 'projects') $wtSlug) "$($wj.sessionId).jsonl"
$wtRecCwd = if (Test-Path -LiteralPath $wj.path) { @([System.IO.File]::ReadAllLines($wj.path, $utf8) | Where-Object { $_ -like '*"cwd"*' } | ForEach-Object { ($_ | ConvertFrom-Json).cwd })[0] } else { $null }
$wtJobsLog = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'jobs.log'), $utf8)
$wtWatchLog = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'watcher.log'), $utf8)
$wtDoneAlerts = @([System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'alerts.log'), $utf8) | Select-Object -Skip $wtAlertsFrom | Where-Object { $_ -like "*`tdone`t*" })
$wtReg = @(Get-ChatqWorktreeEntries | Where-Object { $_.Path -eq $wtPath })
Check 'the first run makes the worktree from HEAD, on chatq/<n>-<slug>, beside the repo: the job done, the branch at the old HEAD, no --resume' (
    $wj.state -eq 'done' -and $wj.worktree.branch -eq "chatq/$wtName" -and $wj.worktree.path -eq $wtPath -and $wj.worktree.base -eq $wtHead -and $wj.worktree.baseRef -eq 'main' -and
    $wj.worktree.repo -eq $wtRepo -and $wtListed -like "*$wtPath*" -and $wtTip -eq $wtHead -and
    $wtArgv -contains '--session-id' -and $wtArgv -notcontains '--resume') "$($wj.state) $($wj.result.reason) $($wj.worktree | ConvertTo-Json -Compress) $wtListed $wtTip"
Check 'the chat is made in the worktree: the job''s cwd, its transcript''s path and group are the worktree''s, the transcript''s own cwd too' (
    $wj.cwd -eq $wtPath -and $wj.group -eq $wtSlug -and $wj.path -eq $wtWantPath -and (Test-Path -LiteralPath $wj.path) -and $wtRecCwd -eq $wtPath) "$($wj.cwd) $($wj.path) $wtRecCwd"
Check 'the worktree holds HEAD''s files only: the edit and the untracked file stay in the main checkout, which is not touched' (
    [System.IO.File]::ReadAllText((Join-Path $wtPath 'a.txt'), $utf8) -eq "one`n" -and -not (Test-Path -LiteralPath (Join-Path $wtPath 'untracked.txt')) -and
    (@(& git -C $wtRepo status --porcelain) -join '|') -eq $wtStatus0) $wtStatus0
Check 'it is kept in data/worktrees.json, and said in jobs.log and watcher.log; the job''s end says its work, and the done alert names the branch' (
    $wtReg.Count -eq 1 -and $wtReg[0].branch -eq "chatq/$wtName" -and $wtReg[0].jobId -eq $wj.id -and $wtReg[0].sessionId -eq $wj.sessionId -and
    $wtJobsLog -like "*#$($wj.seq) worktree: branch chatq/$wtName from main $($wtHead.Substring(0, 7)) $($script:ChatqDot) Fix parser*" -and
    $wtJobsLog -like "*#$($wj.seq) its work: branch chatq/$wtName - no commits, clean $($script:ChatqDot) Fix parser*" -and
    $wtWatchLog -like "*#$($wj.seq) worktree made: chatq/$wtName at *" -and
    $wtDoneAlerts.Count -eq 1 -and $wtDoneAlerts[0] -like "*Fix parser*$($script:ChatqDot) branch chatq/$wtName") "$($wtReg | ConvertTo-Json -Compress) | $($wtDoneAlerts -join ' // ')"
$wtListDone = (& { Write-ChatqList } 6>&1 | Out-String -Width 400)
$wtListWt = (chatqlist -Worktrees 6>&1 | Out-String -Width 400)
Check 'chatqlist names the branch on the finished job, and chatqlist -Worktrees lists the worktree with what it holds' (
    $wtListDone -like "*#$($wj.seq) Fix parser $($script:ChatqDot) branch chatq/$wtName*" -and
    $wtListWt -like "*#$($wj.seq) chatq/$wtName  no commits, clean  done  $wtPath*" -and $wtListWt -like '*chatqrm -Worktrees removes those of finished jobs*') "$wtListDone | $wtListWt"
Check 'the same worktree is found again by a second call, not made twice' (
    (& { $again = Initialize-ChatqWorktree (Find-ChatqJob $wj.id); $again.Reused -and -not $again.Made -and $again.Path -eq $wtPath }) -and
    @(& git -C $wtRepo worktree list --porcelain | Where-Object { $_ -like 'worktree *' }).Count -eq 2)

# the next prompt for that chat: resumed, in the worktree - Get-ChatqJobInfo
# reads the folder the transcript says
$wtRow = Get-ChatqRowById $wj.sessionId -Path $wj.path
$wtInfo = Get-ChatqJobInfo $wtRow
$wtFollow = (New-ChatqJob -Row $wtRow -Prompt 'now the tests' -Rule 'picked').Job
Invoke-ChatqJob $W (Find-ChatqJob $wtFollow.id)
$wtArgvF = @([System.IO.File]::ReadAllLines((Join-Path $rec 'argv.txt')))
$wtRi = [Array]::IndexOf($wtArgvF, '--resume')
Check 'a later prompt for the chat resumes it, its folder the worktree' (
    $wtInfo.Cwd -eq $wtPath -and (Find-ChatqJob $wtFollow.id).cwd -eq $wtPath -and (Find-ChatqJob $wtFollow.id).state -eq 'done' -and $wtRi -ge 0 -and $wtArgvF[$wtRi + 1] -eq $wj.sessionId -and
    $wtArgvF -notcontains '--session-id') "$($wtInfo.Cwd) $($wtArgvF -join ' ')"

# work left in it: the job's end names the commits and changes
[System.IO.File]::WriteAllText((Join-Path $wtPath 'b.txt'), "b`n", $utf8)
& git -C $wtPath add b.txt
& git -C $wtPath @wtId commit -q -m 'work'
[System.IO.File]::WriteAllText((Join-Path $wtPath 'c.txt'), "c`n", $utf8)
$wtStWork = Get-ChatqWorktreeStatus $wj.worktree
Check 'what a worktree holds is counted: its commits past the base and its uncommitted changes, said in words' (
    $wtStWork.Commits -eq 1 -and $wtStWork.Changes -eq 1 -and (Format-ChatqWorktreeWork $wtStWork) -eq '1 commit, 1 uncommitted change' -and
    (Format-ChatqWorktreeWork @{ Commits = 2; Changes = 0 }) -eq '2 commits, clean' -and (Format-ChatqWorktreeWork @{ Commits = 0; Changes = 3 }) -eq 'no commits, 3 uncommitted changes') "$($wtStWork | ConvertTo-Json -Compress)"

# a folder under the repo's top: the chat runs in the same folder of the worktree
${function:Start-ChatqWatcher} = { param([string]$Wake) $true }
try { $null = & $wtSay { chatq -New (Join-Path $wtRepo 'native') 'In native' -Prompt 'work in native' -Worktree } }
finally { ${function:Start-ChatqWatcher} = $cnWatch }
$wn = @(Get-ChatqJobs | Where-Object { $_.title -eq 'In native' })[0]
Invoke-ChatqJob $W (Find-ChatqJob $wn.id)
$wn = Find-ChatqJob $wn.id
Check 'a job for a folder under the repo''s top runs in that folder of its worktree' (
    $wn.state -eq 'done' -and $wn.worktree.sub -eq 'native' -and $wn.cwd -eq (Join-Path $wn.worktree.path 'native') -and (Test-Path -LiteralPath (Join-Path $wn.cwd 'n.txt'))) "$($wn.state) $($wn.cwd) $($wn.result.reason)"

# a branch of that name already there: -2
${function:Start-ChatqWatcher} = { param([string]$Wake) $true }
try { $null = & $wtSay { chatq -New $wtRepo 'Taken name' -Prompt 'x' -Worktree } }
finally { ${function:Start-ChatqWatcher} = $cnWatch }
$wk = @(Get-ChatqJobs | Where-Object { $_.title -eq 'Taken name' })[0]
& git -C $wtRepo branch "chatq/$($wk.seq)-taken-name" HEAD
Invoke-ChatqJob $W (Find-ChatqJob $wk.id)
$wk = Find-ChatqJob $wk.id
Check 'a branch or folder of the name taken gets -2' (
    $wk.state -eq 'done' -and $wk.worktree.branch -eq "chatq/$($wk.seq)-taken-name-2" -and $wk.worktree.path -eq (Join-Path $wtHomeDir "$($wk.seq)-taken-name-2")) "$($wk.state) $($wk.worktree.branch) $($wk.result.reason)"

# a branch named chatq: no chatq/<n>-... can be made, so the job fails, its push
# without a folder, and nothing is left behind
$wtConfJob = (New-ChatqJob -Kind new -Cwd $wtConf -Prompt 'conflict' -Title 'Conflict' -Set @{ worktree = [pscustomobject][ordered]@{ from = $wtConf; repo = $wtConf; sub = '' } }).Job
& git -C $wtConf branch chatq HEAD
$wtGoneAlerts = [System.Collections.Generic.List[object]]::new()
$wtRealAlert = ${function:Send-ChatqAlert}
Set-Item function:Send-ChatqAlert { param([string]$Event, [string]$Text, [int]$Priority, [switch]$Loud, $Job) $wtGoneAlerts.Add([pscustomobject]@{ Event = $Event; Text = $Text }); $true }
try { Invoke-ChatqJob $W (Find-ChatqJob $wtConfJob.id) } finally { Set-Item function:Send-ChatqAlert $wtRealAlert }
$wtConfJob = Find-ChatqJob $wtConfJob.id
$wtConfAlert = @($wtGoneAlerts | Where-Object { $_.Event -eq 'failed' })
Check 'a worktree that cannot be made fails the job with git''s own line; its failed push names no folder; no folder, branch or registry entry is left' (
    $wtConfJob.state -eq 'failed' -and $wtConfJob.result.reason -like 'could not make its worktree: *' -and $wtConfAlert.Count -eq 1 -and
    $wtConfAlert[0].Text -eq "Conflict $($script:ChatqDot) could not make its worktree" -and -not (Test-Path -LiteralPath (Join-Path $wtRoot 'conf.chatq-worktrees')) -and
    -not $wtConfJob.worktree.PSObject.Properties['path'] -and @(Get-ChatqWorktreeEntries | Where-Object { $_.jobId -eq $wtConfJob.id }).Count -eq 0) "$($wtConfJob.state) $($wtConfJob.result.reason) | $($wtConfAlert.Text)"
Check 'the alert words: done, failed and needs input end with the branch once the worktree is made; nothing before, nothing for another event' (
    (Format-ChatqWorktreeSay 'done' $wj) -eq " $($script:ChatqDot) branch chatq/$wtName" -and (Format-ChatqWorktreeSay 'failed' $wj) -eq " $($script:ChatqDot) branch chatq/$wtName" -and
    (Format-ChatqWorktreeSay 'needs input' $wj) -eq " $($script:ChatqDot) branch chatq/$wtName" -and (Format-ChatqWorktreeSay 'started' $wj) -eq '' -and
    (Format-ChatqWorktreeSay 'done' $wtConfJob) -eq '' -and (Format-ChatqWorktreeSay 'done' $null) -eq '')
Remove-Item env:FAKE_NEW_CHAT, env:FAKE_RECORD

# chatqrm <n>: the job goes, its worktree stays
$wtRmSay = (chatqrm $wk.id 6>&1 | Out-String -Width 400)
Check 'chatqrm of a job in a worktree says the worktree stays, with its branch and folder' (
    $wtRmSay -like "*its worktree stays: branch chatq/$($wk.seq)-taken-name-2 in * - chatqrm -Worktrees removes it once clean*") $wtRmSay

# chatqrm -Worktrees, one case each. wj: a commit and a change -> kept for the
# change, then removed with its branch kept for the commit. wk: its job gone,
# no commits, clean -> removed, branch deleted. wn: queued again -> kept, then
# its job removed and its folder deleted by hand -> pruned, branch deleted.
$null = Reset-ChatqJob (Find-ChatqJob $wn.id)
$wtKeepSay = (chatqrm -Worktrees 6>&1 | Out-String -Width 400)
Check 'chatqrm -Worktrees keeps a worktree with an uncommitted change, saying how many and where, and one whose job is queued; removes the clean one and deletes its branch, which had no commits' (
    $wtKeepSay -like "*kept #$($wj.seq) chatq/${wtName}: 1 uncommitted change - commit or discard them in $wtPath*" -and
    $wtKeepSay -like "*kept #$($wn.seq) $($wn.worktree.branch): its job is still queued*" -and (Test-Path -LiteralPath $wn.worktree.path) -and
    $wtKeepSay -like "*removed worktree #$($wk.seq) chatq/$($wk.seq)-taken-name-2 - branch deleted, it had no commits*" -and
    -not (Test-Path -LiteralPath $wk.worktree.path) -and (Test-Path -LiteralPath $wtPath) -and
    -not (& git -C $wtRepo branch --list "chatq/$($wk.seq)-taken-name-2")) $wtKeepSay
Remove-Item -LiteralPath (Join-Path $wtPath 'c.txt') -Force
$null = Remove-ChatqJob (Find-ChatqJob $wn.id) 'test'
# the folder deleted by hand: pruned, the branch (no commits) deleted
Remove-Item -LiteralPath $wn.worktree.path -Recurse -Force
$wtDoneSay = (chatqrm -Worktrees 6>&1 | Out-String -Width 400)
Check 'chatqrm -Worktrees removes a clean one whose branch has a commit and keeps that branch; prunes one whose folder was deleted' (
    $wtDoneSay -like "*removed worktree #$($wj.seq) chatq/$wtName - branch chatq/$wtName kept: 1 commit*" -and -not (Test-Path -LiteralPath $wtPath) -and
    (& git -C $wtRepo branch --list "chatq/$wtName") -and $wtDoneSay -like "*#$($wn.seq) $($wn.worktree.branch): its folder was gone - pruned, dropped from chatqlist -Worktrees; branch deleted, it had no commits*" -and
    @(Get-ChatqWorktreeEntries).Count -eq 0 -and -not (Test-Path -LiteralPath $wtHomeDir)) "$wtDoneSay | $(@(Get-ChatqWorktreeEntries).Count) $(Test-Path -LiteralPath $wtHomeDir)"
$wtNone = (chatqrm -Worktrees 6>&1 | Out-String -Width 400)
$wtNoneList = (chatqlist -Worktrees 6>&1 | Out-String -Width 400)
Check 'with none left both say so' ($wtNone -like "*no worktrees of chatq's*" -and $wtNoneList -like "*no worktrees of chatq's - chatq -New <folder> -Worktree makes one*") "$wtNone | $wtNoneList"
foreach ($x in $wj, $wtFollow, $wk, $wn, $wtConfJob) { $f = Find-ChatqJob $x.id -Exact; if ($f) { $null = Remove-ChatqJob $f 'test' } }

# the second round: a try that ends before the chat exists and a second that
# finds the worktree again; a folder lost meanwhile; a later job of the chat;
# the editor path; a detached HEAD; a folder of another chatq worktree
$wtQueue = {
    param([string]$Dir, [string]$Title)
    ${function:Start-ChatqWatcher} = { param([string]$Wake) $true }
    try { $script:WtQueuedSay = (& $wtSay { chatq -New $Dir $Title -Prompt 'x' -Worktree }) } finally { ${function:Start-ChatqWatcher} = $cnWatch }
    @(Get-ChatqJobs | Where-Object { $_.title -eq $Title })[0]
}
$wtAlertsAt = { $f = Join-Path $script:ChatqLogDir 'alerts.log'; if (Test-Path -LiteralPath $f) { [System.IO.File]::ReadAllLines($f, $utf8).Count } else { 0 } }
$wtAlertsSince = { param([int]$At, [string]$Event) $f = Join-Path $script:ChatqLogDir 'alerts.log'; @([System.IO.File]::ReadAllLines($f, $utf8) | Select-Object -Skip $At | Where-Object { $_ -like "*`t$Event`t*" }) }
$wtErrScn = Join-Path $here 'fixtures\stream\error.jsonl'
$env:FAKE_RECORD = $rec
Remove-Item env:FAKE_NEW_CHAT -EA SilentlyContinue
$wlJ = & $wtQueue $wtRepo 'Retried'
$wlA0 = & $wtAlertsAt
$env:FAKE_SCENARIO = $wtErrScn
Invoke-ChatqJob $W (Find-ChatqJob $wlJ.id)
Remove-Item env:FAKE_SCENARIO
$wl1 = Find-ChatqJob $wlJ.id
$wlBranch = "chatq/$($wlJ.seq)-retried"
$wlFailAlerts = @(& $wtAlertsSince $wlA0 'failed')
$wlJobsLog = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'jobs.log'), $utf8)
Check 'a first try that fails before the chat exists: the worktree is made and kept, its work said in jobs.log, the failed push names the branch' (
    $wl1.state -eq 'failed' -and $wl1.worktree.branch -eq $wlBranch -and (Test-Path -LiteralPath $wl1.worktree.path) -and
    $wlJobsLog -like "*#$($wlJ.seq) its work: branch $wlBranch - no commits, clean $($script:ChatqDot) Retried*" -and
    $wlFailAlerts.Count -eq 1 -and $wlFailAlerts[0] -like "*Retried*$($script:ChatqDot) branch $wlBranch") "$($wl1.state) $($wl1.result.reason) | $($wlFailAlerts -join ' // ')"
$env:FAKE_NEW_CHAT = '1'
$null = Reset-ChatqJob $wl1
Invoke-ChatqJob $W (Find-ChatqJob $wlJ.id)
$wl2 = Find-ChatqJob $wlJ.id
$wlArgv = @([System.IO.File]::ReadAllLines((Join-Path $rec 'argv.txt')))
$wlWatchLog = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'watcher.log'), $utf8)
Check 'sent again, the job finds that worktree - one worktree, the same branch, the chat made in it with --session-id' (
    $wl2.state -eq 'done' -and $wl2.worktree.branch -eq $wlBranch -and $wl2.worktree.path -eq $wl1.worktree.path -and $wl2.cwd -eq $wl1.worktree.path -and
    $wlWatchLog -like "*#$($wlJ.seq) worktree reused: $wlBranch at *" -and $wlArgv -contains '--session-id' -and
    @(& git -C $wtRepo worktree list --porcelain | Where-Object { $_ -like 'worktree *' }).Count -eq 2 -and @(Get-ChatqWorktreeEntries).Count -eq 1) "$($wl2.state) $($wl2.result.reason)"
$f = Find-ChatqJob $wlJ.id
Set-ChatqProp $f 'state' 'queued'
$null = Save-ChatqJob $f -Existing
$wlOpenList = (& { Write-ChatqList } 6>&1 | Out-String -Width 400)
Set-ChatqProp $f 'state' 'done'
$null = Save-ChatqJob $f -Existing
Check 'chatqlist names the branch of an open job whose worktree is made, not "in a new worktree"' ($wlOpenList -like "*branch $wlBranch*" -and $wlOpenList -notlike '*in a new worktree*') $wlOpenList

# a folder inside another chatq worktree: the new one still goes beside the main checkout, from that checkout's HEAD
$wlLink = & $wtQueue $wl2.worktree.path 'From a linked one'
Invoke-ChatqJob $W (Find-ChatqJob $wlLink.id)
$wlLink = Find-ChatqJob $wlLink.id
Check 'a folder inside a chatq worktree: the new worktree is beside the main checkout, not beside that one, and holds its repo as the main checkout' (
    $wlLink.state -eq 'done' -and (Split-Path $wlLink.worktree.path -Parent) -eq $wtHomeDir -and $wlLink.worktree.repo -eq $wtRepo -and $wlLink.worktree.base -eq $wtHead) "$($wlLink.state) $($wlLink.result.reason) $($wlLink.worktree.path) $($wlLink.worktree.repo)"

# a detached HEAD: allowed, said so
& git -C $wtRepo checkout -q --detach
$wlDet = & $wtQueue $wtRepo 'Detached one'
$wlDetSay = $script:WtQueuedSay
Invoke-ChatqJob $W (Find-ChatqJob $wlDet.id)
& git -C $wtRepo checkout -q main
$wlDet = Find-ChatqJob $wlDet.id
$wlJobsLog = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'jobs.log'), $utf8)
Check 'a detached HEAD is a base too: said when queued, baseRef is detached, jobs.log says from a detached HEAD' (
    $wlDetSay -like '*from a detached HEAD (*' -and $wlDet.state -eq 'done' -and $wlDet.worktree.baseRef -eq 'detached' -and
    $wlJobsLog -like "*#$($wlDet.seq) worktree: branch $($wlDet.worktree.branch) from a detached HEAD $($wtHead.Substring(0, 7))*") "$wlDetSay | $($wlDet.state) $($wlDet.worktree.baseRef)"

# no -Prompt: the editor path keeps the worktree too
$wlEdFn = ${function:Invoke-ChatqEditor}
${function:Invoke-ChatqEditor} = {
    param([string]$Path, [switch]$NoWait)
    $nb = New-Object System.Text.UTF8Encoding $false
    [System.IO.File]::WriteAllText($Path, [System.IO.File]::ReadAllText($Path, $nb) + 'from the tab', $nb)
}
${function:Start-ChatqWatcher} = { param([string]$Wake) $true }
try { $null = & $wtSay { chatq -New $wtRepo 'Edited wt' -Worktree } }
finally { ${function:Invoke-ChatqEditor} = $wlEdFn; ${function:Start-ChatqWatcher} = $cnWatch }
$wlEd = @(Get-ChatqJobs | Where-Object { $_.title -eq 'Edited wt' })[0]
Check 'chatq -New -Worktree with no -Prompt: the job the editor tab makes holds its worktree' (
    $wlEd -and (Read-ChatqPrompt $wlEd) -eq 'from the tab' -and $wlEd.worktree.from -eq $wtRepo -and $wlEd.worktree.repo -eq $wtRepo) "$($wlEd | ConvertTo-Json -Compress -Depth 4)"
$null = Remove-ChatqJob (Find-ChatqJob $wlEd.id) 'test'

# chatqrm -Worktrees with a later job of the chat: the first job gone, a
# follow-up alone holds the worktree while it waits, runs or asks
[System.IO.File]::AppendAllText((Join-Path $wtRepo '.git\info\exclude'), "*.log`n", $utf8)
[System.IO.File]::WriteAllText((Join-Path $wl2.worktree.path 'scratch.log'), "x`n", $utf8)
$wlRow = Get-ChatqRowById $wl2.sessionId -Path $wl2.path
$wlF = (New-ChatqJob -Row $wlRow -Prompt 'more' -Rule 'picked').Job
$null = Remove-ChatqJob (Find-ChatqJob $wlJ.id) 'test'
$wlHeld = @{}
foreach ($s in 'queued', 'running', 'needs-input') {
    $f = Find-ChatqJob $wlF.id
    Set-ChatqProp $f 'state' $s
    $null = Save-ChatqJob $f -Existing
    $wlHeld[$s] = (chatqrm -Worktrees 6>&1 | Out-String -Width 400)
}
$wlTag = "#$($wlJ.seq) $wlBranch"
Check 'chatqrm -Worktrees keeps a worktree for a later job of its chat that is queued, running or needs input, though the job that made it is gone' (
    $wlHeld['queued'] -like "*kept ${wlTag}: job #$($wlF.seq) of its chat is still queued*" -and $wlHeld['running'] -like "*kept ${wlTag}: job #$($wlF.seq) of its chat is still running*" -and
    $wlHeld['needs-input'] -like "*kept ${wlTag}: job #$($wlF.seq) of its chat needs input*" -and (Test-Path -LiteralPath $wl2.worktree.path) -and
    $wlHeld['queued'] -like "*removed worktree #$($wlLink.seq) $($wlLink.worktree.branch)*" -and $wlHeld['queued'] -like "*removed worktree #$($wlDet.seq) $($wlDet.worktree.branch)*") ($wlHeld.Values -join ' | ')
$f = Find-ChatqJob $wlF.id
Set-ChatqProp $f 'state' 'done'
$null = Save-ChatqJob $f -Existing
$script:WlSid = [string]$wl2.sessionId
$wlLiveFn = ${function:Get-ChatqLiveSessions}
${function:Get-ChatqLiveSessions} = { param($h, [switch]$RegistryOnly) @([pscustomobject]@{ SessionId = $script:WlSid }) }
try { $wlLive = (chatqrm -Worktrees 6>&1 | Out-String -Width 400) } finally { ${function:Get-ChatqLiveSessions} = $wlLiveFn }
Check 'chatqrm -Worktrees keeps a worktree whose chat is open' ($wlLive -like "*kept ${wlTag}: its chat is open*" -and (Test-Path -LiteralPath $wl2.worktree.path)) $wlLive
# a failed later job of a chat that exists is no reason; the ignored file is said
$f = Find-ChatqJob $wlF.id
Set-ChatqProp $f 'state' 'failed'
$null = Save-ChatqJob $f -Existing
$wlGone = (chatqrm -Worktrees 6>&1 | Out-String -Width 400)
Check 'chatqrm -Worktrees removes it once that job is over, and says the ignored file went with the folder' (
    $wlGone -like "*removed worktree ${wlTag} - branch deleted, it had no commits; 1 ignored path went with it*" -and -not (Test-Path -LiteralPath $wl2.worktree.path)) $wlGone
$null = Remove-ChatqJob (Find-ChatqJob $wlF.id) 'test'

# the worktree folder lost after a failed first try: kept while chatqrun can still send it, and a new one is made when it runs
Remove-Item env:FAKE_NEW_CHAT -EA SilentlyContinue
$wlL = & $wtQueue $wtRepo 'Lost folder'
$env:FAKE_SCENARIO = $wtErrScn
Invoke-ChatqJob $W (Find-ChatqJob $wlL.id)
Remove-Item env:FAKE_SCENARIO
$wl3 = Find-ChatqJob $wlL.id
$wlKeep = (chatqrm -Worktrees 6>&1 | Out-String -Width 400)
Check 'chatqrm -Worktrees keeps the worktree of a job that failed before its chat was made, saying chatqrun sends it again there' (
    $wl3.state -eq 'failed' -and $wlKeep -like "*kept #$($wlL.seq) $($wl3.worktree.branch): its job failed before its chat was made - chatqrun $($wlL.seq) sends it again there*" -and (Test-Path -LiteralPath $wl3.worktree.path)) $wlKeep
Remove-Item -LiteralPath $wl3.worktree.path -Recurse -Force
$env:FAKE_NEW_CHAT = '1'
$null = Reset-ChatqJob $wl3
Invoke-ChatqJob $W (Find-ChatqJob $wlL.id)
$wl4 = Find-ChatqJob $wlL.id
$wlWatchLog = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'watcher.log'), $utf8)
Check 'a worktree folder gone before the chat exists: the job makes a new one - the same branch name, one registry entry, said in watcher.log - and runs' (
    $wl4.state -eq 'done' -and $wl4.worktree.branch -eq $wl3.worktree.branch -and (Test-Path -LiteralPath $wl4.worktree.path) -and $wl4.cwd -eq $wl4.worktree.path -and
    @(Get-ChatqWorktreeEntries | Where-Object { $_.jobId -eq $wlL.id }).Count -eq 1 -and $wlWatchLog -like "*#$($wlL.seq) its worktree folder was gone*") "$($wl4.state) $($wl4.result.reason) $($wl4.worktree.branch)"
# and once the chat exists, a later prompt after the folder is deleted fails as any chat whose folder is gone
$wlRow2 = Get-ChatqRowById $wl4.sessionId -Path $wl4.path
$wlF2 = (New-ChatqJob -Row $wlRow2 -Prompt 'again' -Rule 'picked').Job
Remove-Item -LiteralPath $wl4.worktree.path -Recurse -Force
Invoke-ChatqJob $W (Find-ChatqJob $wlF2.id)
$wlF2 = Find-ChatqJob $wlF2.id
Check 'a later prompt for a chat whose worktree folder was deleted fails with the folder gone, no new worktree' (
    $wlF2.state -eq 'failed' -and $wlF2.result.reason -like "the chat's folder is gone: *" -and -not (Test-Path -LiteralPath $wl4.worktree.path)) "$($wlF2.state) $($wlF2.result.reason)"
Remove-Item env:FAKE_NEW_CHAT, env:FAKE_RECORD -EA SilentlyContinue

# what chatqrm -Worktrees takes in one go: the linked one's, the detached one's, the lost one's (pruned)
$wlAll = (chatqrm -Worktrees 6>&1 | Out-String -Width 400)
Check 'chatqrm -Worktrees clears the rest: the folder-gone one pruned, the others removed, nothing left in data/worktrees.json or beside the repo' (
    $wlAll -like "*#$($wlL.seq) $($wl4.worktree.branch): its folder was gone - pruned*" -and @(Get-ChatqWorktreeEntries).Count -eq 0 -and -not (Test-Path -LiteralPath $wtHomeDir)) $wlAll
# the options it refuses next to it, and none for it alone
$wlOpt1 = (chatqrm -Worktrees 6>&1 | Out-String -Width 400)
$wlOpt2 = (chatqrm 3 -Worktrees 6>&1 | Out-String -Width 400)
$wlOpt3 = (chatqrm -Worktrees -Force 6>&1 | Out-String -Width 400)
$wlOpt4 = (chatqrm -Worktrees -Finished 6>&1 | Out-String -Width 400)
$wlOn = '*-Worktrees removes worktrees and nothing else - run it on its own*'
Check 'chatqrm -Worktrees on its own runs; with a job number, -Force or -Finished it is refused' (
    $wlOpt1 -notlike $wlOn -and $wlOpt2 -like $wlOn -and $wlOpt3 -like $wlOn -and $wlOpt4 -like $wlOn) "$wlOpt1 | $wlOpt2 | $wlOpt3 | $wlOpt4"
$wlCheat = (Write-ChatqCheatSheet 6>&1 | Out-String -Width 400)
Check 'the cheat sheet names -Worktree and chatqrm -Worktrees' ($wlCheat.Contains('chatq -New <folder> -Worktree [-Prompt s]') -and $wlCheat.Contains('chatqrm -Worktrees')) $wlCheat
foreach ($x in $wlJ, $wlLink, $wlDet, $wlL, $wlF2) { $f = Find-ChatqJob $x.id -Exact; if ($f) { $null = Remove-ChatqJob $f 'test' } }

# .worktreeinclude, in a repo of its own with a space in its name: what
# matches it and is git-ignored is copied in, names with spaces and Hangul
# kept. A junction out of the repo, a file the worktree already checked out,
# one only an uncommitted .gitignore line ignores and one that cannot be read
# are the ones left behind
$wiRepo = Join-Path $wtRoot 'in c'
$wiOut = Join-Path $wtRoot 'elsewhere'
$wiKo = U '\uD55C\uAE00 \uC124\uC815'
foreach ($d in $wiRepo, $wiOut, (Join-Path $wiRepo 'sub'), (Join-Path $wiRepo 'secrets'), (Join-Path $wiRepo 'with space'), (Join-Path $wiRepo $wiKo)) { $null = New-Item -ItemType Directory -Path $d -Force }
& git -c init.defaultBranch=main init -q $wiRepo
& git -C $wiRepo config core.autocrlf false
$wiW = { param([string]$Rel, [string]$Text) [System.IO.File]::WriteAllText((Join-Path $wiRepo $Rel), $Text, $utf8) }
& $wiW '.gitignore' ".env`nsecrets/`nwith space/`n$wiKo/`nlinked/`nlocal.cfg`nkept.local`n"
& $wiW '.worktreeinclude' ".env`nsecrets/`nwith space/a b.txt`n$wiKo/`nlinked/`nlocal.cfg`nlater.cfg`nplain.txt`ntracked.txt`n"
& $wiW 'tracked.txt' "committed`n"
& $wiW 'local.cfg' "head`n"
& git -C $wiRepo add .gitignore .worktreeinclude tracked.txt
& git -C $wiRepo add -f local.cfg
& git -C $wiRepo @wtId commit -q -m seed
# local.cfg: in HEAD, and here untracked, ignored and different
& git -C $wiRepo rm -q --cached local.cfg
$wiFiles = @('.env', 'sub\.env', 'secrets\s.json', 'with space\a b.txt', "$wiKo\$wiKo .env")
foreach ($f in $wiFiles) { & $wiW $f "secret $f`n" }
& $wiW 'local.cfg' "mine`n"
& $wiW 'tracked.txt' "changed`n"
foreach ($f in 'plain.txt', 'kept.local', 'later.cfg', 'secrets\locked.json') { & $wiW $f "x`n" }
[System.IO.File]::AppendAllText((Join-Path $wiRepo '.gitignore'), "later.cfg`n", $utf8)
[System.IO.File]::WriteAllText((Join-Path $wiOut 'out.txt'), "outside`n", $utf8)
$null = New-Item -ItemType Junction -Path (Join-Path $wiRepo 'linked') -Target $wiOut
$wiJob = (New-ChatqJob -Kind new -Cwd $wiRepo -Prompt 'x' -Title 'Included' -Set @{ worktree = [pscustomobject][ordered]@{ from = $wiRepo; repo = $wiRepo; sub = '' } }).Job
$wiLock = [System.IO.File]::Open((Join-Path $wiRepo 'secrets\locked.json'), 'Open', 'Read', 'None')
try { $wiGot = Initialize-ChatqWorktree (Find-ChatqJob $wiJob.id) } finally { $wiLock.Dispose() }
$wiAt = [string]$wiGot.Path
$wiRead = { param([string]$Rel) $p = Join-Path $wiAt $Rel; if (Test-Path -LiteralPath $p) { [System.IO.File]::ReadAllText($p, $utf8) } else { $null } }
$wiWrong = @($wiFiles | Where-Object { (& $wiRead $_) -cne "secret $_`n" })
Check '.worktreeinclude: what matches it and is git-ignored is copied in, its path kept - spaces and Hangul too' ($wiGot.Made -and -not $wiGot.Error -and $wiWrong.Count -eq 0) "$($wiGot.Error) | $($wiWrong -join ', ')"
$wiThere = @(foreach ($f in 'plain.txt', 'kept.local', 'later.cfg', 'linked', 'secrets\locked.json') { if (Test-Path -LiteralPath (Join-Path $wiAt $f)) { $f } })
Check 'not copied: a file git does not ignore, one the list does not name, one the worktree would not ignore, a junction out of the repo, a file that cannot be read - and no checked-out file is written over' (
    $wiThere.Count -eq 0 -and (& $wiRead 'local.cfg') -ceq "head`n" -and (& $wiRead 'tracked.txt') -ceq "committed`n") "$($wiThere -join ', ') | $(& $wiRead 'local.cfg') | $(& $wiRead 'tracked.txt')"
$wiLog = @([System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'jobs.log'), $utf8) | Where-Object { $_ -like "*#$($wiJob.seq) worktree: *copied*" }) -join ' // '
Check 'jobs.log says how many were copied and names each that was not, with why; the job goes on' (
    $wiLog -like "*#$($wiJob.seq) worktree: 5 files copied in, as .worktreeinclude names*" -and
    $wiLog -like '*not copied - *' -and $wiLog -like '*secrets\locked.json: *' -and $wiLog -like '*linked\out.txt: through a link*' -and
    $wiLog -like '*later.cfg: git does not ignore it in the worktree*' -and (Find-ChatqJob $wiJob.id).worktree.path -eq $wiAt) $wiLog
$wiEntry = @(Get-ChatqWorktreeEntries | Where-Object { $_.Path -eq $wiAt })
$wiSt = Get-ChatqWorktreeStatus $wiEntry[0]
Check 'the copies are recorded with the worktree and are not uncommitted changes' (
    @($wiEntry[0].copied).Count -eq 5 -and $wiSt.Changes -eq 0 -and $wiSt.Ignored -gt 0) "$($wiEntry | ConvertTo-Json -Compress -Depth 4) $($wiSt | ConvertTo-Json -Compress)"
$null = Remove-ChatqJob (Find-ChatqJob $wiJob.id) 'test'
[System.IO.File]::WriteAllText((Join-Path $wiAt "$wiKo\$wiKo .env"), "edited in the worktree`n", $utf8)
$wiSay = (chatqrm -Worktrees 6>&1 | Out-String -Width 400)
Check 'chatqrm -Worktrees keeps a worktree whose copied file was changed there, naming it' (
    $wiSay -like "*kept #$($wiJob.seq) *: 1 file .worktreeinclude copied in has changed ($wiKo\$wiKo .env) - *$wiAt*" -and
    (& $wiRead "$wiKo\$wiKo .env") -ceq "edited in the worktree`n" -and (Test-Path -LiteralPath (Join-Path $wiAt '.env'))) $wiSay
[System.IO.File]::WriteAllText((Join-Path $wiAt "$wiKo\$wiKo .env"), "secret $wiKo\$wiKo .env`n", $utf8)
Remove-Item -LiteralPath (Join-Path $wiAt 'sub\.env') -Force
$wiSay2 = (chatqrm -Worktrees 6>&1 | Out-String -Width 400)
Check 'with the copies unchanged, or deleted there, it is removed; the files in the repo and past the junction stay' (
    $wiSay2 -like "*removed worktree #$($wiJob.seq) *" -and -not (Test-Path -LiteralPath $wiAt) -and
    [System.IO.File]::ReadAllText((Join-Path $wiRepo '.env'), $utf8) -ceq "secret .env`n" -and (Test-Path -LiteralPath (Join-Path $wiOut 'out.txt'))) $wiSay2
# the junction goes first: Windows PowerShell's Remove-Item -Recurse walks into one
[System.IO.Directory]::Delete((Join-Path $wiRepo 'linked'), $false)

# a job whose -Model cmd.exe cannot carry - queued before New-ChatqJob
# refused one, or its file edited by hand. The run fails with that said,
# its own --settings file and the permit's folder gone, no process
# started; the probe says Refused, and the watcher fails the job rather
# than block its lane. The chat's own model is only named to the probe,
# which then asks without it.
$crJ = New-TestJob 'card redesign' 'never sent'
Set-ChatqProp $crJ 'runModel' 'sonnet "4"'
Save-ChatqJob $crJ
$crProcFn = ${function:Invoke-ChatqProcess}
$script:CrSaw = [System.Collections.Generic.List[string]]::new()
${function:Invoke-ChatqProcess} = {
    param([string]$Exe, [string[]]$ArgList, [string]$WorkDir, [string]$StdIn, [hashtable]$SetEnv, [string]$LogPath, [scriptblock]$OnLine, [scriptblock]$OnTick, [int]$TimeoutSec = 14400)
    $script:CrSaw.Add($ArgList -join ' ')
    throw 'cr: a process started'
}
try {
    $crOwn = Join-Path $script:ChatqRunSettingsDir "$($crJ.id).json"
    $crR1 = Invoke-ChatqRun $crJ 'x' $null $null -Carry ([pscustomobject]@{ Ultracode = $true; Effort = $null })
    $crOwnLeft = Test-Path -LiteralPath $crOwn
    $crPermit = New-ChatqPermitRun $crJ
    $crPermitWas = Test-Path -LiteralPath $crPermit.Dir
    $crR2 = Invoke-ChatqRun $crJ 'x' $null $null -Permit $crPermit -Carry ([pscustomobject]@{ Ultracode = $false; Effort = $null })
    $crCx = [pscustomobject]@{ id = 'cr-codex'; seq = 0; provider = 'codex'; kind = 'prompt'; sessionId = 'cr-thread'; cwd = $sb; home = $codexHome; title = 'x'; runModel = 'o3 "x"' }
    $crR3 = Invoke-ChatqRun $crCx 'x' $null $null
    $crP1 = Invoke-ChatqProbe 'claude' $crJ
    $crP2 = Invoke-ChatqProbe 'codex' $crCx
    $crSawBefore = $script:CrSaw.Count
    $crOwnModel = [pscustomobject]@{ id = 'cr-own'; seq = 0; provider = 'claude'; kind = 'prompt'; sessionId = $idCard; cwd = $sb; home = $claudeHome; title = 'x'; model = 'claude "old"' }
    $crP3 = try { $null = Invoke-ChatqProbe 'claude' $crOwnModel; 'no throw' } catch { $_.Exception.Message }
    $crCxOwn = [pscustomobject]@{ id = 'cr-codex-own'; seq = 0; provider = 'codex'; kind = 'prompt'; sessionId = 'cr-thread'; cwd = $sb; home = $codexHome; title = 'x'; model = 'gpt "old"'; runModel = $null }
    $crP4 = try { $null = Invoke-ChatqProbe 'codex' $crCxOwn; 'no throw' } catch { $_.Exception.Message }
    $crW = New-ChatqWatchState
    $crLane = Get-ChatqLane $crJ
    $crOk = Confirm-ChatqAllowed $crW (Find-ChatqJob $crJ.id -Exact)
}
finally { ${function:Invoke-ChatqProcess} = $crProcFn }
$crNow = Find-ChatqJob $crJ.id -Exact
Check 'a run whose -Model cmd.exe cannot carry fails with that said, no process started: its own settings file and the permit''s folder gone; a Codex run the same' (
    $crR1.kind -eq 'failed' -and $crR1.reason -like 'fake-claude.cmd runs through cmd.exe, which cannot be handed a quote - not sent: *' -and -not $crOwnLeft -and
    $crPermitWas -and -not (Test-Path -LiteralPath $crPermit.Dir) -and $crR2.kind -eq 'failed' -and $crR3.kind -eq 'failed' -and $crR3.reason -like '*cannot be handed a quote*' -and
    $crSawBefore -eq 0) "$($crR1.reason) | $crOwnLeft $crPermitWas | $($crR2.kind) | $($crR3.reason) | $($script:CrSaw -join ' // ')"
Check 'the probe says Refused for such a -Model, starting nothing; a chat''s own model it cannot carry is asked without' (
    $crP1.Refused -and -not $crP1.Allowed -and $crP1.Error -like '*cannot be handed a quote*' -and $crP2.Refused -and $crP2.Error -like '*cannot be handed a quote*' -and
    $crP3 -eq 'cr: a process started' -and $script:CrSaw.Count -eq 2 -and $script:CrSaw[0] -notlike '*--model*' -and
    $crP4 -eq 'cr: a process started' -and $script:CrSaw[1] -notlike '* -m *' -and $script:CrSaw[1] -like '*model_reasoning_effort=low*') "$($crP1.Error) | $($crP2.Error) | $crP3 | $crP4 | $($script:CrSaw -join ' // ')"
Check 'the watcher fails that job with the reason and leaves its lane open - not blocked, no probe miss counted' (
    -not $crOk -and $crNow.state -eq 'failed' -and $crNow.result.reason -like '*cannot be handed a quote*' -and -not $crW.blocked[$crLane] -and
    -not [int]$crW.probeFails[$crLane]) "$($crNow.state) $($crNow.result.reason) | $($crW.blocked[$crLane] | ConvertTo-Json -Compress)"
$null = Remove-ChatqJob $crNow 'test'

# the run's deadline is a named constant, and both providers' runs hand it to
# the process (Invoke-ChatqProcess's own default, 4 h, until now)
$rtJ = New-TestJob 'run deadline' 'never sent'
$rtCx = [pscustomobject]@{ id = 'rt-codex'; seq = 0; provider = 'codex'; kind = 'prompt'; sessionId = 'rt-thread'; cwd = $sb; home = $codexHome; title = 'x' }
$rtProcFn = ${function:Invoke-ChatqProcess}
$script:RtSaw = [System.Collections.Generic.List[string]]::new()
${function:Invoke-ChatqProcess} = {
    param([string]$Exe, [string[]]$ArgList, [string]$WorkDir, [string]$StdIn, [hashtable]$SetEnv, [string]$LogPath, [scriptblock]$OnLine, [scriptblock]$OnTick, [int]$TimeoutSec = 1)
    $script:RtSaw.Add("$($Exe | Split-Path -Leaf)=$TimeoutSec")
    throw 'rt: a process started'
}
$rtWas = $script:ChatqRunTimeoutSec
try {
    foreach ($rtJob in $rtJ, $rtCx) { try { $null = Invoke-ChatqRun $rtJob 'x' $null $null -Carry ([pscustomobject]@{ Ultracode = $false; Effort = $null }) } catch {} }
    $script:ChatqRunTimeoutSec = 77
    foreach ($rtJob in $rtJ, $rtCx) { try { $null = Invoke-ChatqRun $rtJob 'x' $null $null -Carry ([pscustomobject]@{ Ultracode = $false; Effort = $null }) } catch {} }
}
finally { ${function:Invoke-ChatqProcess} = $rtProcFn; $script:ChatqRunTimeoutSec = $rtWas }
Check 'a run''s deadline: $script:ChatqRunTimeoutSec, 14400 s, passed to the process by a Claude run and a Codex run alike, and read when the run starts' (
    $rtWas -eq 14400 -and $script:RtSaw.Count -eq 4 -and ($script:RtSaw | ForEach-Object { ($_ -split '=')[1] }) -join ',' -eq '14400,14400,77,77') ($script:RtSaw -join ' ')
$null = Remove-ChatqJob (Find-ChatqJob $rtJ.id -Exact) 'test'

# Claude Code's lists: a chat whose head names no entrypoint - a pasted
# screenshot first - is left out of them by the sdk-cli a claude -p run
# stamps last, and listed again as a run into it ends (Repair-ChatListed)
$epl = { param($v) '{"type":"user","entrypoint":"' + $v + '","message":{"role":"user","content":"x"}}' + "`n" }
Check 'the list rule: the first entrypoint as Claude Code finds it - the key without a space first, the last by place, escapes read, one cut off none' (
    (Get-ChatEntrypointIn ('{"entrypoint": "x"}' + "`n" + '{"entrypoint":"y"}')) -eq 'y' -and
    (Get-ChatEntrypointIn ('{"entrypoint":"a"}' + "`n" + '{"entrypoint": "b"}') -Last) -eq 'b' -and
    (Get-ChatEntrypointIn ('{"entrypoint": "b"}' + "`n" + '{"entrypoint":"a"}') -Last) -eq 'a' -and
    (Get-ChatEntrypointIn '{"entrypoint":"s\"x"}') -eq 's"x' -and $null -eq (Get-ChatEntrypointIn '{"entrypoint":"sdk-c') -and
    (Get-ChatEntrypointIn ('{"entrypoint":"a"}' + "`n" + '{"entrypoint":"sdk-c') -Last) -eq 'a' -and $null -eq (Get-ChatEntrypointIn 'none' -Last))
Check 'the list rule: an SDK''s entrypoint first in the head hides a chat for good; with none in the head the tail''s last decides' (
    (Get-ChatUnlistedWhy (& $epl 'claude-vscode') (& $epl 'sdk-cli')) -eq '' -and (Get-ChatUnlistedWhy (& $epl 'sdk-cli') (& $epl 'claude-vscode')) -eq 'head' -and
    (Get-ChatUnlistedWhy 'none' ((& $epl 'claude-vscode') + (& $epl 'sdk-cli'))) -eq 'tail' -and
    (Get-ChatUnlistedWhy 'none' ((& $epl 'sdk-cli') + (& $epl 'claude-vscode'))) -eq '' -and
    (Get-ChatUnlistedWhy (& $epl '') (& $epl 'sdk-cli')) -eq '' -and (Get-ChatUnlistedWhy 'none' 'none') -eq '')
$shotRec = ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = ('A' * 70000) } } | ConvertTo-Json -Compress) + "`n"
$hidText = $shotRec + (& $epl 'claude-vscode') + (& $epl 'sdk-cli') + '{"type":"ai-title","aiTitle":"hidden by its tail"}' + "`n"
$lDir = Join-Path $sb 'listed'
$null = New-Item -ItemType Directory -Path $lDir -Force
$then = (Get-Date).ToUniversalTime().AddHours(-3)
$mkL = { param([string]$Name, [string]$Text) $f = Join-Path $lDir "$Name.jsonl"; [System.IO.File]::WriteAllText($f, $Text, $utf8); [System.IO.File]::SetLastWriteTimeUtc($f, $then); $f }
$lTail = & $mkL 'tail' $hidText
$lWhy0 = (Read-ChatHeadTail $lTail) | ForEach-Object { Get-ChatUnlistedWhy $_.Head $_.Tail }
$lR1 = Repair-ChatListed -Path $lTail -SessionId 'sid-tail'
$lLast = @([System.IO.File]::ReadAllLines($lTail, $utf8))[-1]
$lWhy1 = (Read-ChatHeadTail $lTail) | ForEach-Object { Get-ChatUnlistedWhy $_.Head $_.Tail }
$lR2 = Repair-ChatListed -Path $lTail -SessionId 'sid-tail'
Check 'hidden by its tail: one line of chatq''s own at the end, as the extension writes it, naming a VS Code panel and no time - listed again, its write time kept, and a second look adds none' (
    $lWhy0 -eq 'tail' -and $lR1 -eq 'relisted' -and $lWhy1 -eq '' -and $lR2 -eq 'listed' -and
    $lLast -ceq '{"type":"chatq-listed","entrypoint":"claude-vscode","sessionId":"sid-tail"}' -and
    @([System.IO.File]::ReadAllLines($lTail, $utf8)).Count -eq 5 -and [System.IO.File]::GetLastWriteTimeUtc($lTail) -eq $then) "$lWhy0 $lR1 $lWhy1 $lR2 $lLast"
$lCut = & $mkL 'cut' ($hidText.TrimEnd("`n"))
$lR3 = Repair-ChatListed -Path $lCut -SessionId 'sid-cut'
$cutOk = $true
foreach ($l in [System.IO.File]::ReadAllLines($lCut, $utf8)) { try { $null = $l | ConvertFrom-Json } catch { $cutOk = $false } }
$lHead = & $mkL 'head' ((& $epl 'sdk-cli') + (& $epl 'sdk-cli'))
$lBusy = & $mkL 'busy' $hidText
$lIdle = & $mkL 'idle' $hidText
$lR4 = Repair-ChatListed -Path $lHead -SessionId 'sid-head'
$lR5 = Repair-ChatListed -Path $lBusy -SessionId 'sid-busy' -Live @([pscustomobject]@{ SessionId = 'sid-busy'; Status = 'busy'; Kind = 'interactive' })
$lR5b = Repair-ChatListed -Path $lBusy -SessionId 'sid-busy' -Live @([pscustomobject]@{ SessionId = 'sid-busy'; Status = 'idle'; Kind = 'print' })
# a claude -p as Claude Code 2.1.283 registers it: interactive, sdk-cli
$lR5c = Repair-ChatListed -Path $lBusy -SessionId 'sid-busy' -Live @([pscustomobject]@{ SessionId = 'sid-busy'; Status = 'idle'; Kind = 'interactive'; Entrypoint = 'sdk-cli' })
$lR6 = Repair-ChatListed -Path $lIdle -SessionId 'sid-idle' -Live @([pscustomobject]@{ SessionId = 'sid-idle'; Status = 'idle'; Kind = 'interactive' })
$lR7 = Repair-ChatListed -Path (Join-Path $lDir 'gone.jsonl') -SessionId 'sid-gone'
Check 'its last line lacking its end: the new one on a line of its own; hidden by its head: unlistable, untouched; a process busy in it, or a print-mode run - by its kind or its sdk-cli entrypoint: held; one idle: mended; no file: nothing made' (
    $lR3 -eq 'relisted' -and $cutOk -and $lR4 -eq 'unlistable' -and [System.IO.File]::ReadAllText($lHead, $utf8) -eq ((& $epl 'sdk-cli') + (& $epl 'sdk-cli')) -and
    $lR5 -eq 'held' -and $lR5b -eq 'held' -and $lR5c -eq 'held' -and [System.IO.File]::ReadAllText($lBusy, $utf8) -eq $hidText -and $lR6 -eq 'relisted' -and
    $lR7 -eq 'unknown' -and -not (Test-Path -LiteralPath (Join-Path $lDir 'gone.jsonl'))) "$lR3 $cutOk $lR4 $lR5 $lR5b $lR5c $lR6 $lR7"
# the watcher: a run into such a chat lists it again as it ends; a new chat,
# its first record an SDK's, is left - nothing can list it
$hidId = 'a1b2c3d4-0000-4000-8000-00000000c0de'
# a first prompt of 70 KB and no entrypoint in any record, then an old run's
$hidPath = New-FakeChat $newDir $hidId 'hidden by its tail' 1 @(('A' * 70000), 'and then')
[System.IO.File]::AppendAllText($hidPath, (& $epl 'sdk-cli'), $utf8)
$hidRow = Get-ChatqRowById $hidId -Path $hidPath
$hj = (New-ChatqJob -Row $hidRow -Prompt 'after the screenshot' -Rule 'picked').Job
Invoke-ChatqJob $W (Find-ChatqJob $hj.id)
$hjDone = Find-ChatqJob $hj.id
$hidLast = @([System.IO.File]::ReadAllLines($hidPath, $utf8))[-1]
$wlog = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'watcher.log'), $utf8)
Check 'a run into a chat Claude Code leaves out by its tail: listed again as it ends, and the log says so; a new chat, its head an SDK''s, is left as it is' (
    $hjDone.state -eq 'done' -and $hidLast -ceq (Get-ChatListedLine $hidId) -and $wlog -like "*#$($hjDone.seq) listed again*" -and
    [System.IO.File]::ReadAllText($nj.path, $utf8) -notlike '*chatq-listed*') "$($hjDone.state) $hidLast"
$null = Remove-ChatqJob (Find-ChatqJob $hj.id) 'test'
# the requests name the transcript where it is known, for the window to mend
# before it opens the chat; without one, the field is not there
Write-ChatOpenRequest -SessionId $hidId -Cwd $newDir -Title 't' -Transcript $hidPath
$oq = [System.IO.File]::ReadAllText($script:ChatOpenPath, $utf8) | ConvertFrom-Json
Write-ChatOpenRequest -SessionId $hidId -Cwd $newDir -Title 't'
$oq2 = [System.IO.File]::ReadAllText($script:ChatOpenPath, $utf8) | ConvertFrom-Json
Write-ChatReloadRequest -Title 't' -Cwd $newDir -Kind 'ran' -SessionId $hidId -Transcript $hidPath
$rq = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
Write-ChatReloadRequest -Title 't' -Cwd $newDir -Kind 'ran' -SessionId $hidId
$rq2 = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
Check 'the open and run requests carry the transcript''s path where given, and no such field where not' (
    $oq.file -eq $hidPath -and -not $oq2.PSObject.Properties['file'] -and $rq.file -eq $hidPath -and -not $rq2.PSObject.Properties['file']) "$($oq.file) / $($rq.file)"
Remove-Item -LiteralPath $script:ChatOpenPath, $script:ChatReloadPath -Force -EA SilentlyContinue
# the append: a record another process adds after the open is never written
# over - this line lands after it - and a file gone is never made again
$ap = & $mkL 'append' "first`n"
$afs = Open-ChatAppend $ap
# another writer, sharing as Claude Code's own do, at the end it sees
$other = [System.IO.FileStream]::new($ap, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Write, [System.IO.FileShare]::ReadWrite)
$null = $other.Seek(0, [System.IO.SeekOrigin]::End)
$tb = $utf8.GetBytes("theirs`n"); $other.Write($tb, 0, $tb.Length); $other.Dispose()
$ab = $utf8.GetBytes("ours`n")
$afs.Write($ab, 0, $ab.Length); $afs.Dispose()
$apGone = Join-Path $lDir 'append-gone.jsonl'
$apRefused = try { (Open-ChatAppend $apGone).Dispose(); $false } catch { $true }
Check 'the line is appended as the extension appends it: a record another process adds after the open stays, and this lands after it; no file is made' (
    [System.IO.File]::ReadAllText($ap, $utf8) -eq "first`ntheirs`nours`n" -and $apRefused -and -not (Test-Path -LiteralPath $apGone)) ([System.IO.File]::ReadAllText($ap, $utf8))

# chatclean lists again what nothing else will: a chat hidden before 0.8.1,
# neither run into nor opened since. Held while in use; a side transcript,
# which Claude Code never lists, left as it is; a second pass adds nothing
$ccHidId = 'c1c1c1c1-0000-4000-8000-00000000c1c1'
$ccBusyId = 'c2c2c2c2-0000-4000-8000-00000000c2c2'
$ccSideId = 'c3c3c3c3-0000-4000-8000-00000000c3c3'
$ccPaths = foreach ($x in @(@($ccHidId, 'hidden before 0.8.1'), @($ccBusyId, 'hidden and in use'), @($ccSideId, 'a side transcript'))) {
    $f = New-FakeChat $newDir $x[0] $x[1] 2 @(('A' * 70000), 'and then')
    [System.IO.File]::AppendAllText($f, (& $epl 'sdk-cli'), $utf8)
    $f
}
$ccSide = $ccPaths[2]
[System.IO.File]::WriteAllText($ccSide, ([System.IO.File]::ReadAllText($ccSide, $utf8) -replace '"isSidechain":false', '"isSidechain":true'), $utf8)
$ccBusyBytes = [System.IO.File]::ReadAllBytes($ccPaths[1])
$ccSideBytes = [System.IO.File]::ReadAllBytes($ccSide)
$ccLive = @([pscustomobject]@{ SessionId = $ccBusyId; Status = 'busy'; Kind = 'interactive' })
$ccCodex = [pscustomobject]@{ Provider = 'codex'; Id = $ccHidId; Path = $ccPaths[0]; Hidden = $false }
$cc1 = Repair-ChatListedAll -Rows (@(Sync-ChatIndex -Provider claude) + $ccCodex) -Live $ccLive
$cc2 = Repair-ChatListedAll -Rows @(Sync-ChatIndex -Provider claude) -Live $ccLive
$ccMine = { param($rows) @($rows | Where-Object { $_.Id -in $ccHidId, $ccBusyId, $ccSideId } | ForEach-Object { $_.Id }) -join ',' }
Check 'a chat hidden by its tail, never run into or opened since: listed again from the index; one in use held, untouched; a side transcript passed over; a second pass adds none' (
    (& $ccMine $cc1.Relisted) -eq $ccHidId -and (& $ccMine $cc1.Held) -eq $ccBusyId -and -not $cc2.Relisted.Count -and (& $ccMine $cc2.Held) -eq $ccBusyId -and
    @([System.IO.File]::ReadAllLines($ccPaths[0], $utf8))[-1] -ceq (Get-ChatListedLine $ccHidId) -and
    [Convert]::ToBase64String([System.IO.File]::ReadAllBytes($ccPaths[1])) -eq [Convert]::ToBase64String($ccBusyBytes) -and
    [Convert]::ToBase64String([System.IO.File]::ReadAllBytes($ccSide)) -eq [Convert]::ToBase64String($ccSideBytes)) "relisted $(& $ccMine $cc1.Relisted) / held $(& $ccMine $cc1.Held) / again $($cc2.Relisted.Count)"
# chatclean itself, once the chat is no longer in use: it says which it
# listed again. The ghost picker declines, so nothing of the sandbox goes
$ccPick = ${function:Select-ChatItems}
${function:Select-ChatItems} = { param($Items, $Title) @() }
try { $ccOut = (chatclean -Provider claude *>&1 | Out-String) }
finally { ${function:Select-ChatItems} = $ccPick }
Check 'chatclean lists it again once idle, and says so by its title' (
    $ccOut -like '*listed again in Claude Code: hidden and in use*' -and $ccOut -notlike '*a side transcript*' -and
    @([System.IO.File]::ReadAllLines($ccPaths[1], $utf8))[-1] -ceq (Get-ChatListedLine $ccBusyId)) $ccOut
Remove-Item -LiteralPath $ccPaths -Force -EA SilentlyContinue

# A job of a provider chatq has no run for must fail as "no <p> CLI found",
# never run claude (which every dispatch once fell to). Antigravity is the
# one run that is built: its argv, its scrubbed environment and its limits.
# Nothing is started: Start-ChatqProcess is replaced by a counter for the
# whole block, and CHATQ_CLAUDE / CHATQ_CODEX keep pointing at the fakes,
# which a fall to claude would have run.
$agStarts = [System.Collections.Generic.List[string]]::new()
$agRealStart = ${function:Start-ChatqProcess}
Set-Item function:Start-ChatqProcess { param($Psi) $agStarts.Add([string]$Psi.FileName); throw 'no process may start here' }
$agWasExe = $env:CHATQ_ANTIGRAVITY
$agWasFind = ${function:Find-ChatqExe}
$agJob = { param($Provider, $Mode = 'default', $RunModel = $null, $Effort = $null)
    $j = [pscustomobject]@{ id = 'agyjob01'; seq = 7; provider = $Provider; sessionId = '11111111-2222-4333-8444-555555555555'
        mode = $Mode; runModel = $RunModel; title = 'agy'; cwd = $newDir; home = $null; kind = 'resume' }
    if ($Effort) { Add-Member -InputObject $j -NotePropertyName effort -NotePropertyValue $Effort }
    $j
}
try {
    $env:CHATQ_ANTIGRAVITY = 'C:\fake\agy.exe'
    $gx = Invoke-ChatqRun (& $agJob 'gemini') 'hello'
    Check 'an unknown provider fails as "no <p> CLI found", the exe lookup answering nothing, and no process starts' (
        $gx.kind -eq 'failed' -and $gx.reason -eq 'no gemini CLI found - install it or set CHATQ_GEMINI' -and $agStarts.Count -eq 0 -and
        $null -eq (Find-ChatqExe 'gemini') -and $null -eq (Get-ChatqExePick '')) "$($gx.kind) $($gx.reason)"
    # a seam that finds an exe for it anyway still gets no claude argv
    Set-Item function:Find-ChatqExe { param([string]$Provider) 'C:\fake\other.exe' }
    $gl = New-ChatqRunLaunch (& $agJob 'gemini') 'hello' @() $null
    Set-Item function:Find-ChatqExe $agWasFind
    Check 'and a provider the lookup was made to find a CLI for still has no run built: failed, no argv' (
        $gl.Out.kind -eq 'failed' -and $gl.Out.reason -like 'no gemini CLI found*' -and -not $gl.Args.Count -and $agStarts.Count -eq 0) "$($gl.Out.kind) $($gl.Out.reason)"

    $env:CHATQ_ANTIGRAVITY = 'C:\fake\agy.exe'
    $al = New-ChatqRunLaunch (& $agJob 'antigravity') "fix the build`nplease" @() $null
    Check 'antigravity: -p with the prompt, stream-json, --conversation with the chat''s id, and no --mode on default; nothing on stdin' (
        -not $al.Out -and $al.Exe -eq 'C:\fake\agy.exe' -and $al.StdIn -eq '' -and
        ($al.Args -join '|') -eq "-p|fix the build`nplease|--output-format|stream-json|--conversation|11111111-2222-4333-8444-555555555555") ($al.Args -join '|')
    $nulls = @($al.SetEnv.Keys | Where-Object { $null -eq $al.SetEnv[$_] })
    Check 'antigravity: the Gemini and Google API keys are removed from its environment, and no Claude or Codex variable is set' (
        ($nulls -join ',') -eq 'GEMINI_API_KEY,GOOGLE_API_KEY' -and $al.SetEnv.Count -eq 2 -and -not $al.OwnSet) ($al.SetEnv.Keys -join ',')
    $ap = New-ChatqRunLaunch (& $agJob 'antigravity' 'plan') 'look first' @() $null
    $ae = New-ChatqRunLaunch (& $agJob 'antigravity' 'acceptEdits' 'gemini-4-hydrogen-low') 'go' @() $null
    $af = New-ChatqRunLaunch (& $agJob 'antigravity' 'default' $null 'high') 'go' @() $null
    Check 'antigravity: plan is --mode plan, acceptEdits is --mode accept-edits, a -Model is --model, an effort is --effort' (
        ($ap.Args -join '|') -like '*--conversation|11111111-2222-4333-8444-555555555555|--mode|plan' -and
        ($ae.Args -join '|') -like '*--mode|accept-edits|--model|gemini-4-hydrogen-low' -and
        ($af.Args -join '|') -like '*--conversation|11111111-2222-4333-8444-555555555555|--effort|high' -and $af.Args -notcontains '--mode') "$($ap.Args -join '|') // $($ae.Args -join '|') // $($af.Args -join '|')"
    $ab = New-ChatqRunLaunch (& $agJob 'antigravity' 'bypassPermissions') 'go' @() $null
    $ax = New-ChatqRunLaunch (& $agJob 'antigravity' 'auto') 'go' @() $null
    Check 'antigravity: bypassPermissions and every other word it has no mode for fail, not run' (
        $ab.Out.kind -eq 'failed' -and $ab.Out.reason -like '*bypassPermissions*' -and $ax.Out.kind -eq 'failed' -and -not $ab.Args.Count) "$($ab.Out.reason) / $($ax.Out.reason)"
    $big = New-ChatqRunLaunch (& $agJob 'antigravity') ('x' * 33000) @() $null
    $ok = New-ChatqRunLaunch (& $agJob 'antigravity') ('x' * 30000) @() $null
    Check 'antigravity: a prompt that cannot go on one Windows command line is refused, one that can is not' (
        $big.Out.kind -eq 'failed' -and $big.Out.reason -eq 'prompt too long for one Windows command line' -and -not $ok.Out -and $ok.CmdLine.Length -gt 30000) "$($big.Out.reason) $($ok.CmdLine.Length)"
    $att = Join-Path $sb 'agy-note.txt'
    [System.IO.File]::WriteAllText($att, 'x', $utf8)
    $aa = New-ChatqRunLaunch (& $agJob 'antigravity') 'read it' @((Get-Item -LiteralPath $att)) $null
    Check 'antigravity: a file named under the prompt is listed after it, as it is for the other CLIs' (
        $aa.Args[1] -like "read it*$att*" -and $aa.StdIn -eq '') $aa.Args[1]

    Remove-Item env:CHATQ_ANTIGRAVITY
    $pj = Invoke-ChatqProbe 'antigravity' (& $agJob 'antigravity')
    $pu = Invoke-ChatqProbe 'gemini' (& $agJob 'gemini')
    Check 'the probe allows antigravity without a turn, and refuses an unknown provider as "no <p> CLI found"' (
        $pj.Allowed -and -not $pj.Limited -and -not $pj.Auth -and -not $pj.Error -and
        -not $pu.Allowed -and $pu.Error -eq 'no gemini CLI found' -and $agStarts.Count -eq 0) "$($pj | ConvertTo-Json -Compress) / $($pu.Error)"
}
finally {
    Set-Item function:Start-ChatqProcess $agRealStart
    Set-Item function:Find-ChatqExe $agWasFind
    if ($null -eq $agWasExe) { Remove-Item env:CHATQ_ANTIGRAVITY -EA SilentlyContinue } else { $env:CHATQ_ANTIGRAVITY = $agWasExe }
}
