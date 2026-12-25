# tests/sections/show-fresh.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'show fresh'
# A chat in a folder of its own, its live processes in a Claude home of their
# own (only the registry lives there - the transcript is found through the
# index). Ending a process is the stop seam: it records the pid, and takes
# the process out of the fake claude agents and the registry, as ending it
# would.
# by $sb: $work was taken for a screen rect in the overlay section
$projS = Join-Path (Join-Path $sb 'work') 'projS'
$null = New-Item -ItemType Directory -Path $projS -Force
$idS = '5f5f5f5f-5f5f-4f5f-8f5f-5f5f5f5f5f5f'
$pS = New-FakeChat $projS $idS 'Show fresh chat' 1 @('first thing')
$null = @(Sync-ChatIndex)
$sfHome = Join-Path $sb 'claude-sf'
$sfSess = Join-Path $sfHome 'sessions'
$null = New-Item -ItemType Directory -Path $sfSess -Force
$script:ChatqAliveSeam = { param($e) $true }
$sfStart = [DateTimeOffset]::UtcNow.AddMinutes(-60).ToUnixTimeMilliseconds()
function Set-SfSession([int]$ProcId, [string]$Status = 'idle', [string]$Kind = 'interactive', [string]$Entrypoint = 'claude-vscode', [int64]$StartedAt = $sfStart) {
    $o = [ordered]@{ pid = $ProcId; sessionId = $idS; cwd = $projS; startedAt = $StartedAt; kind = $Kind; entrypoint = $Entrypoint
        pidDomain = "win32:$([Environment]::MachineName)"; status = $Status; updatedAt = $sfStart }
    [System.IO.File]::WriteAllText((Join-Path $sfSess "$ProcId.json"), ($o | ConvertTo-Json -Compress), $utf8)
}
function New-SfLive([int]$ProcId, [string]$Status = 'idle', [string]$Kind = 'interactive', [string]$Entrypoint = 'claude-vscode') {
    [pscustomobject]@{ SessionId = $idS; Pid = $ProcId; Status = $Status; Kind = $Kind; WaitingFor = $null; ProcStart = $null; StartedAt = $sfStart; Entrypoint = $Entrypoint }
}
function Set-SfAgents([object[]]$Live) {
    # what the fake claude agents says: the same entries, as JSON
    $env:FAKE_AGENTS = '[' + ((@($Live) | ForEach-Object { [ordered]@{ pid = $_.Pid; sessionId = $_.SessionId; kind = $_.Kind; status = $_.Status; startedAt = $_.StartedAt; entrypoint = $_.Entrypoint } | ConvertTo-Json -Compress }) -join ',') + ']'
}
function Clear-SfLive { Remove-Item env:FAKE_AGENTS -EA SilentlyContinue; Get-ChildItem -LiteralPath $sfSess -File | Remove-Item -Force }
function Set-SfLive([int]$ProcId, [string]$Status = 'idle') {
    # the process in the registry, and claude agents listing it
    Set-SfSession $ProcId $Status
    Set-SfAgents @(New-SfLive $ProcId $Status)
}
$script:SfStops = [System.Collections.Generic.List[int]]::new()
$script:ChatStopSeam = { param($e) $script:SfStops.Add([int]$e.Pid); Remove-Item env:FAKE_AGENTS -EA SilentlyContinue; Remove-Item -LiteralPath (Join-Path $sfSess "$($e.Pid).json") -Force -EA SilentlyContinue; 'ended' }
$script:SfCode = [System.Collections.Generic.List[string]]::new()
$script:ChatCodeSeam = { param($f) $script:SfCode.Add($f); [pscustomobject]@{ Ok = $true; Code = 'ok'; Why = $null; Slow = $false } }
$terminalParent = { param($e) @{ Pid = 9; Name = 'pwsh'; StartTime = [datetime]::MinValue } }
function Add-SfLaunch([string]$Path, [string]$TaskId, [datetime]$At, [string]$Entrypoint = 'claude-vscode') {
    # as each writer stamps it: claude-vscode a window's process, sdk-cli a
    # print-mode run's (claude -p, a queued run)
    $r = [ordered]@{ type = 'user'; timestamp = $At.ToUniversalTime().ToString('o'); sessionId = $idS; entrypoint = $Entrypoint
        message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'tool_result'; tool_use_id = 'toolu_x'; content = 'launched' }) }
        toolUseResult = [ordered]@{ status = 'async_launched'; taskId = $TaskId } } | ConvertTo-Json -Compress -Depth 6
    [System.IO.File]::AppendAllText($Path, $r + "`n", $utf8)
}
function Add-SfDone([string]$Path, [string]$TaskId) {
    $r = [ordered]@{ type = 'user'; timestamp = (Get-Date).ToUniversalTime().ToString('o'); sessionId = $idS
        message = [ordered]@{ role = 'user'; content = "<task-notification>`n<task-id>$TaskId</task-id>`n<status>completed</status>`n</task-notification>" } }
    [System.IO.File]::AppendAllText($Path, (ConvertTo-NodeJson $r) + "`n", $utf8)
}

# the registry: which program a process is, read; its secret never
$keyS = Join-Path $sfSess '901.0fb15029164cbeb453ceb405db09b1caeff7424a77491bfef6e933a8e0cc3172.key'
[System.IO.File]::WriteAllText($keyS, 'secret', $utf8)
Set-SfSession 901 'idle' 'interactive' 'cli'
Set-SfSession 902
$keyHold = [System.IO.File]::Open($keyS, 'Open', 'ReadWrite', 'None')
try { $regS = @(Read-ChatqSessionRegistry $sfSess); $liveR = @(Get-ChatqLiveSessions $sfHome -RegistryOnly) } finally { $keyHold.Dispose() }
Check 'the registry says which program each process is, and its .key is never opened' (
    (@($regS | Where-Object { $_.Pid -eq 901 })[0].Entrypoint -eq 'cli') -and (@($regS | Where-Object { $_.Pid -eq 902 })[0].Entrypoint -eq 'claude-vscode') -and
    $liveR.Count -eq 2 -and (@($liveR | Where-Object { $_.Pid -eq 901 })[0].Entrypoint -eq 'cli')) "$(@($regS | ForEach-Object { "$($_.Pid)=$($_.Entrypoint)" }) -join ' ')"
Remove-Item -LiteralPath $keyS -Force
$seenS = Join-Path $sb 'agents-seen.txt'
$env:FAKE_AGENTS_SEEN = $seenS
$null = Get-ChatqLiveSessions $sfHome -RegistryOnly
$seen0 = Test-Path -LiteralPath $seenS
$null = Get-ChatqLiveSessions $sfHome
$seen1 = Test-Path -LiteralPath $seenS
Remove-Item env:FAKE_AGENTS_SEEN
Check '-RegistryOnly never starts claude agents; without it, it does' (-not $seen0 -and $seen1)
Clear-SfLive

$t0s = Get-Date '2026-09-24T10:00:00'
Check 'VS Code''s own: claude-vscode under Code, or Code - Insiders; unnamed counts; a terminal''s, a shell''s child, or a parent younger than it is not' (
    (Test-ChatVsCodeOwned 'claude-vscode' 'Code' $t0s $t0s.AddMinutes(1)) -and -not (Test-ChatVsCodeOwned 'cli' 'Code' $t0s $t0s.AddMinutes(1)) -and
    (Test-ChatVsCodeOwned '' 'Code' $t0s $t0s.AddMinutes(1)) -and -not (Test-ChatVsCodeOwned 'claude-vscode' 'pwsh' $t0s $t0s.AddMinutes(1)) -and
    (Test-ChatVsCodeOwned 'claude-vscode' 'Code - Insiders' $null $null) -and -not (Test-ChatVsCodeOwned 'claude-vscode' 'Code' $t0s.AddMinutes(2) $t0s.AddMinutes(1)))

# Stop-ChatIdleProcess, case by case
$SfStop = { param([object[]]$Live, [hashtable]$More = @{}) Stop-ChatIdleProcess -SessionId $idS -Transcript $pS -ConfigDir $sfHome -Live $Live @More }
$script:SfStops.Clear(); Set-SfSession 1101
Remove-Item -LiteralPath $script:ChatIdleEndedPath -Force -EA SilentlyContinue
$s1 = & $SfStop @(New-SfLive 1101)
Check 'idle, a window''s, its registry file there: ended, and the window named' ($s1.OldProcess -eq 'ended' -and (@($s1.HostPids) -join ',') -eq '4242' -and ($script:SfStops -join ',') -eq '1101') "$($s1.OldProcess) $(@($s1.HostPids) -join ',') $($script:SfStops -join ',')"
# the window it was ended in, noted for that window's reload to wait on a
# claude -p going into the chat later (Get-ChatHostWork)
$sfNoted = @(Read-ChatIdleEnded)
$script:SfStops.Clear()
$null = & $SfStop @(New-SfLive 1102 'busy')
$sfNoted2 = @(Read-ChatIdleEnded)
Remove-Item -LiteralPath $script:ChatIdleEndedPath -Force -EA SilentlyContinue
Check 'the chat and its window''s host noted in data/idle-ended.json as it is ended - and nothing more for one held' (
    $sfNoted.Count -eq 1 -and $sfNoted[0].sessionId -eq $idS -and [int]$sfNoted[0].hostPid -eq 4242 -and $null -eq $sfNoted[0].hostStart -and
    $sfNoted2.Count -eq 1 -and $sfNoted2[0].at -eq $sfNoted[0].at) ($sfNoted2 | ConvertTo-Json -Compress)
# two windows' processes: the first ended, the second busy by the time its
# file is read again - held, yet the first window is noted all the same, with
# when its host started, which a later look matches back to that window
# long before any process here, so no real one of those pids looks younger
$script:SfHostT = Get-Date '2000-01-01T00:00:00'
$script:ChatParentSeam = { param($e) if ($e.Pid -eq 1121) { @{ Pid = 5151; Name = 'Code'; StartTime = $script:SfHostT } } else { @{ Pid = 4242; Name = 'Code'; StartTime = [datetime]::MinValue } } }
$script:SfStops.Clear()
Set-SfSession 1121
Set-SfSession 1122 'busy'
$s1b = & $SfStop @((New-SfLive 1121), (New-SfLive 1122))
$script:ChatParentSeam = $script:SeamsAtStart.Parent
$sfNoted3 = @(Read-ChatIdleEnded)
Remove-Item -LiteralPath $script:ChatIdleEndedPath -Force -EA SilentlyContinue
Remove-Item -LiteralPath (Join-Path $sfSess '1121.json'), (Join-Path $sfSess '1122.json') -Force -EA SilentlyContinue
$sfMatch = if ($sfNoted3.Count) { @((Test-ChatIdleEndedHost $sfNoted3[0] @{ 5151 = @{ Pid = 5151; Start = $script:SfHostT } }),
        (Test-ChatIdleEndedHost $sfNoted3[0] @{ 5151 = @{ Pid = 5151; Start = $script:SfHostT.AddMinutes(5) } })) -join ',' } else { '' }
Check 'one ended, the next busy on its second read: held, and the window of the one ended noted once, its host''s start kept and matched back' (
    $s1b.OldProcess -eq 'held' -and ($script:SfStops -join ',') -eq '1121' -and $sfNoted3.Count -eq 1 -and [int]$sfNoted3[0].hostPid -eq 5151 -and
    $sfNoted3[0].hostStart -and $sfMatch -eq 'True,False') "$($s1b.OldProcess) $($script:SfStops -join ',') $($sfNoted3 | ConvertTo-Json -Compress) $sfMatch"
$script:SfStops.Clear()
$s2 = & $SfStop @(New-SfLive 1102 'busy')
$s3 = & $SfStop @(New-SfLive 1103 'waiting')
Check 'busy or waiting: held, nothing ended' ($s2.OldProcess -eq 'held' -and $s3.OldProcess -eq 'held' -and -not $script:SfStops.Count) "$($s2.OldProcess) $($s3.OldProcess)"
$bgT = Join-Path $sb 'bg-chat.jsonl'
Copy-Item -LiteralPath $pS -Destination $bgT
$launchAt = (Get-Date).AddMinutes(-10)
Add-SfLaunch $bgT 'wsf0001' $launchAt
Set-SfSession 1104
$s4 = Stop-ChatIdleProcess -SessionId $idS -Transcript $bgT -ConfigDir $sfHome -Live @(New-SfLive 1104)
$bgP = Join-Path $sb 'bg-print-chat.jsonl'
Copy-Item -LiteralPath $pS -Destination $bgP
Add-SfLaunch $bgP 'wsf0101' $launchAt 'sdk-cli'
$s5 = Stop-ChatIdleProcess -SessionId $idS -Transcript $bgP -ConfigDir $sfHome -Live @(New-SfLive 1104)
Check 'a workflow the window''s process started: held; one a print-mode run started, that run gone: dead with it, ended' (
    $s4.OldProcess -eq 'held' -and $s5.OldProcess -eq 'ended' -and ($script:SfStops -join ',') -eq '1104') "$($s4.OldProcess) $($s5.OldProcess)"
$script:SfStops.Clear()
Set-SfSession 1105 'idle' 'print'
$s6 = & $SfStop @(New-SfLive 1105 'idle' 'print')
Set-SfSession 1112
$s6b = Stop-ChatIdleProcess -SessionId $idS -Transcript $bgP -ConfigDir $sfHome -Live @((New-SfLive 1112), (New-SfLive 1105 'idle' 'print'))
Check 'a print-mode claude going into the chat now: held, and the window''s process beside it not ended' (
    $s6.OldProcess -eq 'held' -and $s6b.OldProcess -eq 'held' -and -not $script:SfStops.Count) "$($s6.OldProcess) $($s6b.OldProcess)"
# a claude -p as Claude Code 2.1.283 registers it (S38 item 5): the kind
# interactive, an SDK's entrypoint - someone's own, not chatq's, as much as
# a queued run's
Set-SfSession 1113 'busy' 'interactive' 'sdk-cli'
$s6c = Stop-ChatIdleProcess -SessionId $idS -Transcript $bgP -ConfigDir $sfHome -Live @((New-SfLive 1112), (New-SfLive 1113 'busy' 'interactive' 'sdk-cli'))
Remove-Item -LiteralPath (Join-Path $sfSess '1113.json') -Force
$pl = @((Test-ChatPrintLive @(New-SfLive 1 'busy' 'interactive' 'sdk-cli') $idS), (Test-ChatPrintLive @(New-SfLive 1 'idle' 'interactive' 'sdk-ts') $idS),
    (Test-ChatPrintLive @(New-SfLive 1 'busy' 'interactive' 'claude-vscode') $idS), (Test-ChatPrintLive @(New-SfLive 1 'busy' 'interactive' 'cli') $idS),
    (Test-ChatPrintLive @(New-SfLive 1 'busy' 'interactive' '') $idS), (Test-ChatPrintLive @(New-SfLive 1 'busy' 'interactive' 'SDK-CLI') $idS)) -join ','
Check 'a claude -p registered as interactive, sdk-cli: print-mode all the same - held, the window''s process beside it not ended; a window''s, a terminal''s or an unnamed one is not' (
    $s6c.OldProcess -eq 'held' -and -not $script:SfStops.Count -and $pl -eq 'True,True,False,False,False,False') "$($s6c.OldProcess) $pl"
Set-SfSession 1106
$script:ChatParentSeam = $terminalParent
$s7 = & $SfStop @(New-SfLive 1106)
$script:ChatParentSeam = { param($e) if ($e.Pid -eq 1108) { @{ Pid = 9; Name = 'pwsh'; StartTime = [datetime]::MinValue } } else { @{ Pid = 4242; Name = 'Code'; StartTime = [datetime]::MinValue } } }
Set-SfSession 1107
Set-SfSession 1108 'idle' 'interactive' 'cli'
$s8 = & $SfStop @((New-SfLive 1107), (New-SfLive 1108 'idle' 'interactive' 'cli'))
$script:ChatParentSeam = $script:SeamsAtStart.Parent
Check 'a terminal''s claude: other, and nothing ended - not even the window''s beside it' ($s7.OldProcess -eq 'other' -and $s8.OldProcess -eq 'other' -and -not $script:SfStops.Count) "$($s7.OldProcess) $($s8.OldProcess) $($script:SfStops -join ',')"
Clear-SfLive
Set-SfSession 1109
$s9 = & $SfStop @(New-SfLive 1109) @{ JudgeOnly = $true }
Check '-JudgeOnly: live, the window named, nothing ended' ($s9.OldProcess -eq 'live' -and (@($s9.HostPids) -join ',') -eq '4242' -and -not $script:SfStops.Count) $s9.OldProcess
Set-SfSession 1110 'busy'
$s10 = & $SfStop @(New-SfLive 1110)
$s11 = & $SfStop @(New-SfLive 1111)
Check 'busy by the time its file is read again: held; no file to read: kept - neither ended' ($s10.OldProcess -eq 'held' -and $s11.OldProcess -eq 'kept' -and -not $script:SfStops.Count) "$($s10.OldProcess) $($s11.OldProcess)"
Clear-SfLive

# Show it closes the tab first, then ends what outlived the close: judged
# only, then given a grace, in its own window, never a tab opened since
$sfLog = Join-Path $script:ChatqLogDir 'watcher.log'
$sfLogN = { @(if (Test-Path -LiteralPath $sfLog) { [System.IO.File]::ReadAllLines($sfLog, $utf8) }).Count }
Set-SfSession 1120
$script:SfStops.Clear()
$jo1 = @(Show-ChatFresh -Via button -JudgeOnly -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
$vjo = ConvertTo-ChatFreshVerdict $jo1
$vjoO = $vjo | ConvertFrom-Json
$vplain = ConvertTo-ChatFreshVerdict ([pscustomobject]@{ Busy = $false; OldProcess = 'ended'; Outcome = 'ok'; HostPids = @(4242) }) | ConvertFrom-Json
Check 'Show it asked only to judge (-JudgeOnly): its idle process live, its window named, nothing ended - and the verdict says judged only' (
    $jo1.Outcome -eq 'ok' -and $jo1.OldProcess -eq 'live' -and (@($jo1.HostPids) -join ',') -eq '4242' -and -not $script:SfStops.Count -and
    $vjoO.judged -eq 'only' -and -not $vplain.PSObject.Properties['judged']) "$($jo1.OldProcess) $vjo"
# what the extension's parseVerdict takes: busy null or a boolean, a known
# oldProcess, an outcome, whole numbers for hostPids - an extra field is left alone
Check 'the judged-only verdict still reads as a verdict to an extension from before it: the same four fields, of the same types' (
    ($null -eq $vjoO.busy -or $vjoO.busy -is [bool]) -and $vjoO.oldProcess -in 'none', 'ended', 'live', 'held', 'other', 'kept' -and $vjoO.outcome -is [string] -and
    @(@($vjoO.hostPids) | Where-Object { $_ -isnot [int] -and $_ -isnot [long] }).Count -eq 0 -and $vjo -notmatch '[^\x20-\x7E]') $vjo
Clear-SfLive
Set-SfSession 1121
$script:SfStops.Clear()
$script:SfSleeps = 0
$script:ChatGraceSleepSeam = { param($ms) $script:SfSleeps++; if ($script:SfSleeps -eq 3) { Remove-Item -LiteralPath (Join-Path $sfSess '1121.json') -Force } }
$gl0 = & $sfLogN
$g1 = & $SfStop @(New-SfLive 1121) @{ GraceSeconds = 8 }
$glNew = @([System.IO.File]::ReadAllLines($sfLog, $utf8) | Select-Object -Skip $gl0)
Check 'with a grace: a process that leaves by itself as its tab closes counts as ended, nothing is taken down, and watcher.log says it left' (
    $g1.OldProcess -eq 'ended' -and -not $script:SfStops.Count -and $script:SfSleeps -eq 3 -and
    @($glNew | Where-Object { $_ -like '*show: idle chat process 1121 (5f5f5f5f) left by itself' }).Count -eq 1) "$($g1.OldProcess) $($script:SfSleeps) $($glNew -join ' | ')"
Set-SfSession 1122
$script:SfSleeps = 0
$script:ChatGraceSleepSeam = { param($ms) $script:SfSleeps++ }
$g2 = & $SfStop @(New-SfLive 1122) @{ GraceSeconds = 8 }
$g2Stops = $script:SfStops -join ','
$g2Sleeps = $script:SfSleeps
Set-SfSession 1122
$g0 = & $SfStop @(New-SfLive 1122) @{ GraceSeconds = 0 }
$script:ChatGraceSleepSeam = $null
Check 'one that stays through the 8 s is ended after them, not before; with no grace, at once' (
    $g2.OldProcess -eq 'ended' -and $g2Stops -eq '1122' -and $g2Sleeps -eq 32 -and $g0.OldProcess -eq 'ended' -and $script:SfSleeps -eq 32 -and
    ($script:SfStops -join ',') -eq '1122,1122') "$($g2.OldProcess) $g2Stops $g2Sleeps $($g0.OldProcess) $($script:SfStops -join ',')"
Clear-SfLive
# gone before the grace's first look - its file and its process: it left by
# itself, not kept; one still running with no file to check it by (this very
# process) is kept. The gone pid is a multiple of 4 no process has: Windows
# drops a pid's low two bits when it opens one, so under pwsh (.NET's
# OpenProcess) 1127 answered as 1124 whenever the runner had a 1124.
$sfLiveIds = @(Get-Process | ForEach-Object { $_.Id })
$sfGonePid = 61440
while ($sfGonePid -in $sfLiveIds) { $sfGonePid += 4 }
$script:SfStops.Clear()
$script:ChatGraceSleepSeam = { param($ms) $script:SfSleeps++ }
$gl3 = & $sfLogN
$g3 = & $SfStop @(New-SfLive $sfGonePid) @{ GraceSeconds = 8 }
$g4 = & $SfStop @(New-SfLive $PID) @{ GraceSeconds = 8 }
$script:ChatGraceSleepSeam = $null
$gl3New = @([System.IO.File]::ReadAllLines($sfLog, $utf8) | Select-Object -Skip $gl3)
Check 'with a grace: a process gone with its file before the first look left by itself (ended, said so); one running with no file is kept' (
    $g3.OldProcess -eq 'ended' -and $g4.OldProcess -eq 'kept' -and -not $script:SfStops.Count -and
    @($gl3New | Where-Object { $_ -like "*show: idle chat process $sfGonePid (5f5f5f5f) left by itself" }).Count -eq 1) "$($g3.OldProcess) $($g4.OldProcess) $($gl3New -join ' | ')"
$script:SfStops.Clear()
$script:ChatParentSeam = { param($e) if ($e.Pid -eq 1124) { @{ Pid = 5353; Name = 'Code'; StartTime = [datetime]::MinValue } } else { @{ Pid = 4242; Name = 'Code'; StartTime = [datetime]::MinValue } } }
Set-SfSession 1123
Set-SfSession 1124
$hp1 = & $SfStop @((New-SfLive 1123), (New-SfLive 1124)) @{ HostPid = 4242 }
$hp2 = @(Show-ChatFresh -Via button -HostPid 7777 -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
$script:ChatParentSeam = $script:SeamsAtStart.Parent
Check '-HostPid: only that window''s process of the chat ended, another window''s left; a window holding none ends none' (
    $hp1.OldProcess -eq 'ended' -and ($script:SfStops -join ',') -eq '1123' -and (@($hp1.HostPids) -join ',') -eq '4242' -and
    $hp2.OldProcess -eq 'none' -and $script:SfStops.Count -eq 1) "$($hp1.OldProcess) $($script:SfStops -join ',') $($hp2.OldProcess)"
Clear-SfLive
$script:SfStops.Clear()
$sfNowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
Set-SfSession 1125
Set-SfSession 1126 'busy' -StartedAt $sfNowMs
$sfNew = New-SfLive 1126 'busy'
$sfNew.StartedAt = $sfNowMs
$sb1 = & $SfStop @((New-SfLive 1125), $sfNew) @{ StartedBefore = (Get-Date).AddSeconds(-5).ToUniversalTime().ToString('o') }
Check '-StartedBefore: the process a tab opened since is never ended, nor its loading turn taken for the chat''s - the old one is' (
    $sb1.OldProcess -eq 'ended' -and ($script:SfStops -join ',') -eq '1125') "$($sb1.OldProcess) $($script:SfStops -join ',')"
Clear-SfLive

# liveIdle stop, before the run, by the same checks
$cfgWas = [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8)
$cfgS = Get-ChatqConfig
Set-ChatqProp $cfgS 'liveIdle' 'stop'
Save-ChatqJson $script:ChatqConfigPath $cfgS
$jS = New-TestJob 'Show fresh chat' 'stop first' -Cwd $projS
Set-ChatqProp $jS 'home' $sfHome; Save-ChatqJob $jS
$script:SfStops.Clear()
Set-SfLive 1201
$sfAlerts = Join-Path $script:ChatqLogDir 'alerts.log'
$sfAlertN = if (Test-Path -LiteralPath $sfAlerts) { [System.IO.File]::ReadAllLines($sfAlerts, $utf8).Count } else { 0 }
Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $jS.id)
$jS = Find-ChatqJob $jS.id
$rqS = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
$stS = @([System.IO.File]::ReadAllLines($sfAlerts, $utf8) | Select-Object -Skip $sfAlertN | Where-Object { $_ -like "*`tstarted`t*" })
Check 'liveIdle stop: the idle process ended once, the run done, and the window told' ($jS.state -eq 'done' -and ($script:SfStops -join ',') -eq '1201' -and
    $rqS.kind -eq 'ran' -and $rqS.sessionId -eq $idS -and $rqS.oldProcess -eq 'none') "$($jS.state) stops=$($script:SfStops -join ',') $($rqS.kind) $($rqS.oldProcess)"
# its process ended, the window's tab still shows the chat (S29): typed
# into, it starts a second agent on it - the started alert says not to
Check 'liveIdle stop, the process ended: the started alert still says not to type in the chat''s tab until done' (
    $stS.Count -eq 1 -and $stS[0] -like "*stop first $($script:ChatqDot) open in VS Code: do not type in it until done") ($stS -join ' | ')
$jS2 = New-TestJob 'Show fresh chat' 'not while it works' -Cwd $projS
Set-ChatqProp $jS2 'home' $sfHome; Save-ChatqJob $jS2
Add-SfLaunch $pS 'wsf0002' (Get-Date).AddMinutes(-5)
Set-SfLive 1202
$script:SfStops.Clear()
Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $jS2.id)
$jS2 = Find-ChatqJob $jS2.id
Check 'liveIdle stop with a workflow in flight: the job waits, as for a busy chat, and nothing is ended' ($jS2.state -eq 'queued' -and $jS2.deferUntil -and -not $script:SfStops.Count) "$($jS2.state) $($jS2.deferUntil)"
$null = Remove-ChatqJob $jS2 'test'
Add-SfDone $pS 'wsf0002'
# Cancel clicked while liveIdle stop ends the process (the job running): the
# prompt never goes in - cancelled, not run
$jS3 = New-TestJob 'Show fresh chat' 'cancelled at the stop' -Cwd $projS
Set-ChatqProp $jS3 'home' $sfHome
# requeued after a first go: the cancel puts that go's start and count back
$s3Start = (Get-Date).ToUniversalTime().AddHours(-1).ToString('o')
Set-ChatqProp $jS3 'attempts' 1; Set-ChatqProp $jS3 'startedAt' $s3Start
Save-ChatqJob $jS3
Set-SfLive 1203
$script:SfStops.Clear()
$stopWas = $script:ChatStopSeam
$script:ChatStopSeam = { param($e) Save-ChatqText (Join-Path $script:ChatqQueueDir "$($jS3.id).cancel") 'cancel'; & $stopWas $e }
Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $jS3.id)
$script:ChatStopSeam = $stopWas
$jS3 = Find-ChatqJob $jS3.id
Check 'liveIdle stop, cancelled meanwhile: failed as cancelled, the cancel file gone, the prompt never sent' (
    $jS3.state -eq 'failed' -and $jS3.result.reason -eq 'cancelled' -and ($script:SfStops -join ',') -eq '1203' -and
    -not (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir "$($jS3.id).cancel")) -and
    -not (Test-Path -LiteralPath (Join-Path $script:ChatqLogDir "$($jS3.id).jsonl"))) "$($jS3.state) $($jS3.result.reason) stops=$($script:SfStops -join ',')"
$s3At = ConvertTo-ChatqDate $jS3.startedAt
Check 'and its first go''s start and count put back, as a cancel during the handover does' (
    [int]$jS3.attempts -eq 1 -and $s3At -and [Math]::Abs(($s3At - (ConvertTo-ChatqDate $s3Start)).TotalSeconds) -lt 1) "$($jS3.attempts) $($jS3.startedAt) / $s3Start"
[System.IO.File]::WriteAllText($script:ChatqConfigPath, $cfgWas, $utf8)
Clear-SfLive

# Show-ChatFresh after a run
Set-SfLive 1301
$script:SfStops.Clear()
$f1 = @(Show-ChatFresh -Via run -SessionId $idS -Cwd $projS -Title 'Show fresh chat' -ConfigDir $sfHome -Transcript $pS -Away $true)[-1]
$rq1 = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
Check 'after a run, nobody at the PC: nothing ended any more - live, and the request says so, naming its window' ($f1.OldProcess -eq 'live' -and $f1.Busy -eq $false -and
    -not $script:SfStops.Count -and $rq1.oldProcess -eq 'live' -and $rq1.busy -eq $false -and $rq1.away -eq $true -and (@($rq1.hostPids) -join ',') -eq '4242' -and
    $rq1.home -eq $sfHome -and -not $rq1.PSObject.Properties['jobId']) ($rq1 | ConvertTo-Json -Compress)
Set-SfLive 1302
$script:SfStops.Clear()
$f2 = @(Show-ChatFresh -Via run -SessionId $idS -Cwd $projS -Title 'Show fresh chat' -ConfigDir $sfHome -Transcript $pS -Away $false)[-1]
Check 'someone at the PC: left running (live), nothing ended' ($f2.OldProcess -eq 'live' -and -not $script:SfStops.Count) $f2.OldProcess
Set-SfAgents @(New-SfLive 1302 'busy')
$f3 = @(Show-ChatFresh -Via run -SessionId $idS -Cwd $projS -Title 'Show fresh chat' -ConfigDir $sfHome -Transcript $pS -Away $true)[-1]
$rq3 = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
Check 'the chat itself working: held, and busy' ($f3.OldProcess -eq 'held' -and $f3.Busy -eq $true -and $rq3.busy -eq $true -and -not $script:SfStops.Count) "$($f3.OldProcess) $($f3.Busy)"
Clear-SfLive
# after a handover: the chat's process left with its tab, and the request
# names the window that closed it all the same, and the job
$env:FAKE_AGENTS = '[]'
$f6 = @(Show-ChatFresh -Via run -SessionId $idS -Cwd $projS -Title 'Show fresh chat' -ConfigDir $sfHome -Transcript $pS -Away $false -HandoverPids @(4242) -JobId 'job-after-handover')[-1]
$rq6 = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
Set-SfLive 1303
$script:ChatParentSeam = { param($e) @{ Pid = 6161; Name = 'Code'; StartTime = [datetime]::MinValue } }
$f7 = @(Show-ChatFresh -Via run -SessionId $idS -Cwd $projS -Title 'Show fresh chat' -ConfigDir $sfHome -Transcript $pS -Away $false -HandoverPids @(4242) -JobId 'job-2')[-1]
$script:ChatParentSeam = $script:SeamsAtStart.Parent
$rq7 = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
Check 'after a handover the run''s request names the windows it asked when none holds the chat now, and the job; one that holds it still is named instead' (
    $f6.OldProcess -eq 'none' -and $rq6.oldProcess -eq 'none' -and (@($rq6.hostPids) -join ',') -eq '4242' -and $rq6.jobId -eq 'job-after-handover' -and
    $f7.OldProcess -eq 'live' -and (@($rq7.hostPids) -join ',') -eq '6161' -and $rq7.jobId -eq 'job-2') "$($rq6 | ConvertTo-Json -Compress) | $($rq7 | ConvertTo-Json -Compress)"
Clear-SfLive

# Background work, told apart by who started it, never by when. The run left
# a workflow behind in the chat that never reported back - it died with the
# headless process - and the window's own process started one of its own
# while the run went on.
Add-SfLaunch $pS 'wsf0003' (Get-Date).AddSeconds(-20) 'sdk-cli'
$i1 = Test-ChatIdle -Cwd $projS -Except $pS -Seconds 5 -ConfigDir $sfHome -Live @(New-SfLive 1310)
$i2 = Test-ChatIdle -Cwd $projS -Except $pS -Seconds 5 -ConfigDir $sfHome -Live @((New-SfLive 1310), (New-SfLive 1311 'idle' 'print'))
Check 'Test-ChatIdle: a print-mode run''s leftover work is dead once no such run is alive; while one is, it counts' ($i1 -eq $true -and $i2 -eq $false) "$i1 $i2"
Set-SfLive 1312
$script:SfStops.Clear()
$f4 = @(Show-ChatFresh -Via run -SessionId $idS -Cwd $projS -Title 'Show fresh chat' -ConfigDir $sfHome -Transcript $pS -Away $true)[-1]
Check 'after a run that left work of its own behind: not held - live, not busy, nothing ended' ($f4.OldProcess -eq 'live' -and $f4.Busy -eq $false -and -not $script:SfStops.Count) "$($f4.OldProcess) $($f4.Busy)"
Clear-SfLive
Set-SfSession 1313
$script:SfStops.Clear()
$b1 = @(Show-ChatFresh -Via button -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
Set-SfLive 1318
$script:ChatWindowTitlesSeam = { @('notes.md - projS - Visual Studio Code') }
$c0 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
$script:ChatWindowTitlesSeam = $script:SeamsAtStart.Titles
Remove-Item -LiteralPath $script:ChatOpenPath -Force -EA SilentlyContinue
Check 'Show it and the chip after such a run: the leftover holds nothing - Show it ends the process, the chip leaves it live, neither held' (
    $b1.Outcome -eq 'ok' -and $b1.OldProcess -eq 'ended' -and $c0.ExitCode -eq 0 -and $c0.OldProcess -eq 'live' -and ($script:SfStops -join ',') -eq '1313') "$($b1.OldProcess) $($c0.OldProcess) $($script:SfStops -join ',')"
Add-SfLaunch $pS 'wsf0004' (Get-Date).AddSeconds(-10) 'claude-vscode'
Set-SfLive 1314
$script:SfStops.Clear()
$f5 = @(Show-ChatFresh -Via run -SessionId $idS -Cwd $projS -Title 'Show fresh chat' -ConfigDir $sfHome -Transcript $pS -Away $true)[-1]
Check 'a workflow the window''s process started during the run: held, busy, nothing ended' ($f5.OldProcess -eq 'held' -and $f5.Busy -eq $true -and -not $script:SfStops.Count) "$($f5.OldProcess) $($f5.Busy)"
Add-SfDone $pS 'wsf0003'
Add-SfDone $pS 'wsf0004'
Clear-SfLive

# Show it while a queued prompt goes into the chat - the next one queued
# for it, say - or any print-mode claude: nothing ended, nothing shown
Set-SfSession 1315
$jR2 = New-TestJob 'Show fresh chat' 'running while you click' -Cwd $projS
Set-ChatqJobState $jR2 'running' 'test'
$script:SfStops.Clear()
$b2 = @(Show-ChatFresh -Via button -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
Set-ChatqJobState $jR2 'queued' 'test'
$null = Remove-ChatqJob (Find-ChatqJob $jR2.id) 'test'
Set-SfSession 1316 'busy' 'print'
$b3 = @(Show-ChatFresh -Via button -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
$vb2 = ConvertTo-ChatFreshVerdict $b2 | ConvertFrom-Json
Check 'Show it while a queued prompt runs into the chat, or a print-mode claude does: running, held, busy - nothing ended' (
    $b2.Outcome -eq 'running' -and $b2.OldProcess -eq 'held' -and $b2.Busy -eq $true -and $b3.Outcome -eq 'running' -and
    $vb2.outcome -eq 'running' -and -not $script:SfStops.Count) "$($b2.Outcome) $($b2.OldProcess) $($b3.Outcome) $($script:SfStops -join ',')"
Clear-SfLive
$b4 = @(Show-ChatFresh -Via button -SessionId '5e5e5e5e-5e5e-4e5e-8e5e-5e5e5e5e5e5e' -Cwd $projS -ConfigDir $sfHome)[-1]
Check 'a check that judged nothing (missing) does not say none of the process' ($b4.Outcome -eq 'missing' -and $b4.OldProcess -eq 'kept') "$($b4.Outcome) $($b4.OldProcess)"

# after a request for the chat, the next run into it waits the show out -
# its hold read against when the request was made, not the clock at the
# check, which a slow machine has moved on by then
$script:ChatShowHoldSeconds = 30
$hT = Get-Date
Write-ChatReloadRequest -Title 'Show fresh chat' -Cwd $projS -Kind 'ran' -Busy $false -Away $true -SessionId $idS -OldProcess 'ended'
$h1 = Get-ChatShowHold $idS
$h2 = Get-ChatShowHold '5e5e5e5e-5e5e-4e5e-8e5e-5e5e5e5e5e5e'
$h3 = Get-ChatShowHold $idS (Get-Date).AddSeconds(31)
$jH = New-TestJob 'Show fresh chat' 'right after the last' -Cwd $projS
Set-ChatqProp $jH 'home' $sfHome; Save-ChatqJob $jH
Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $jH.id)
$jH = Find-ChatqJob $jH.id
Write-ChatReloadRequest -Title 'another' -Cwd $projS -Kind 'deleted'
Write-ChatOpenRequest -SessionId $idS -Cwd $projS -Title 'Show fresh chat' -Busy $false -OldProcess 'ended'
$h4 = Get-ChatShowHold $idS
Remove-Item -LiteralPath $script:ChatOpenPath -Force
$script:ChatShowHoldSeconds = 0
Check 'a run into a chat a window was just asked to show waits 30 s, not counted as busy; another chat''s, or an older request, does not' (
    $h1 -and $null -eq $h2 -and $null -eq $h3 -and $h4 -and $jH.state -eq 'queued' -and -not $jH.startedAt -and -not $jH.deferredSince -and
    [int]$jH.attempts -eq 0 -and (ConvertTo-ChatqDate $jH.deferUntil) -gt $hT.AddSeconds(29)) "$h1 $h2 $h3 $h4 $($jH.state) $($jH.deferUntil)"
$null = Remove-ChatqJob $jH 'test'

# Two requests inside one of the extension's polls: the file is the newest,
# whole, as an older extension reads it, and the few just before it ride
# under earlier - at most ChatSignalCarryMax, none a minute old
$script:ChatShowHoldSeconds = 30
Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
Write-ChatReloadRequest -Title 'Show fresh chat' -Cwd $projS -Kind 'ran' -Busy $false -Away $true -SessionId $idS -OldProcess 'ended' -HostPids @(4242)
$cr1 = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8)
$cr1Id = ($cr1 | ConvertFrom-Json).id
Write-ChatReloadRequest -Title 'gone chat' -Cwd $projS -Kind 'deleted'
$cr2Raw = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8)
$cr2 = $cr2Raw | ConvertFrom-Json
$hC = Get-ChatShowHold $idS
Check 'a request alone is the file as before, no earlier; the next one on top of it, the first carried whole under earlier' (
    $cr1 -notlike '*earlier*' -and $cr2.kind -eq 'deleted' -and $cr2.title -eq 'gone chat' -and @($cr2.earlier).Count -eq 1 -and
    $cr2.earlier[0].id -eq $cr1Id -and $cr2.earlier[0].kind -eq 'ran' -and $cr2.earlier[0].sessionId -eq $idS -and
    (@($cr2.earlier[0].hostPids) -join ',') -eq '4242' -and $cr2Raw -like '*"hostPids":`[4242`]*' -and -not $cr2.earlier[0].PSObject.Properties['earlier']) ($cr2 | ConvertTo-Json -Compress -Depth 5)
Check 'a run''s request carried under a delete still holds the next run into its chat' ($null -ne $hC) "$hC"
$crMax = $script:ChatSignalCarryMax
$script:ChatSignalCarryMax = 7
foreach ($n in 1..7) { Write-ChatReloadRequest -Title "more $n" -Cwd $projS -Kind 'deleted' }
$crAll = @(Read-ChatRequests $script:ChatReloadPath)
$script:ChatSignalCarryMax = $crMax
Check 'at most ChatSignalCarryMax carried (99; 7 here), the oldest dropped first; read oldest first, the file''s own last' (
    $crMax -eq 99 -and ($crAll.title -join ',') -eq 'gone chat,more 1,more 2,more 3,more 4,more 5,more 6,more 7' -and $null -eq (Get-ChatShowHold $idS)) ($crAll.title -join ',')
# an older script's file - one request, no earlier - is carried like any;
# one a minute old is not, nor is what it carried
$recentAt = (Get-Date).AddSeconds(-5).ToString('o')
$oldAt = (Get-Date).AddSeconds(-61).ToString('o')
[System.IO.File]::WriteAllText($script:ChatReloadPath, '{"id":"sf-old2","kind":"deleted","title":"recent","at":"' + $recentAt +
    '","earlier":[{"id":"sf-old1","kind":"deleted","title":"stale","at":"' + $oldAt + '"},{"kind":"deleted","title":"no id","at":"' + $recentAt + '"}]}', $utf8)
Write-ChatReloadRequest -Title 'after' -Cwd $projS -Kind 'deleted'
$crAged = @(Read-ChatRequests $script:ChatReloadPath)
[System.IO.File]::WriteAllText($script:ChatReloadPath, '{"id":"sf-plain","kind":"deleted","title":"plain","at":"' + $recentAt + '"}', $utf8)
$crPlain = @(Read-ChatRequests $script:ChatReloadPath)
[System.IO.File]::WriteAllText($script:ChatReloadPath, "$([char]0xFEFF)[{`"id`":`"sf-arr`"}]", $utf8)
$crArr = @(Read-ChatRequests $script:ChatReloadPath)
Remove-Item -LiteralPath $script:ChatReloadPath -Force
Write-ChatReloadRequest -Title 'another' -Cwd $projS -Kind 'deleted'
$script:ChatShowHoldSeconds = 0
Check 'a request a minute old, or with no id, is not carried; an older script''s file is its one request; an array is none' (
    ($crAged.title -join ',') -eq 'recent,after' -and ($crPlain.id -join ',') -eq 'sf-plain' -and $crArr.Count -eq 0) "$($crAged.title -join ',') | $($crPlain.id -join ',') | $($crArr.Count)"

# data/signal.lock held from the read to the write: held by another writer
# past its 3 s, the request is written alone, what was there dropped; let
# go, the next write takes it, carries what is there, and lets it go again
$lkFree = { try { $h = [System.IO.File]::Open($script:ChatSignalLockPath, 'OpenOrCreate', 'ReadWrite', 'None'); $h.Dispose(); $true } catch { $false } }
$lk = [System.IO.File]::Open($script:ChatSignalLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { Write-ChatReloadRequest -Title 'under lock' -Cwd $projS -Kind 'deleted' } finally { $lk.Dispose() }
$lkRaw = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8)
$lkHeld = @(Read-ChatRequests $script:ChatReloadPath)
Write-ChatReloadRequest -Title 'after lock' -Cwd $projS -Kind 'deleted'
$lkAfter = @(Read-ChatRequests $script:ChatReloadPath)
$lkLetGo = & $lkFree
Check 'signal.lock held by another writer: the request written alone, no earlier; let go, the next write carries it and lets the lock go' (
    $lkRaw -notlike '*earlier*' -and ($lkHeld.title -join ',') -eq 'under lock' -and ($lkAfter.title -join ',') -eq 'under lock,after lock' -and
    $lkLetGo) "$lkRaw | $($lkAfter.title -join ',') | $lkLetGo"
# a second writer while the first holds it for a moment: it waits, and
# keeps the first one's request under earlier
$lkPs = [powershell]::Create()
$null = $lkPs.AddScript({
        param($p)
        $h = $null
        $until = (Get-Date).AddSeconds(20)
        while (-not $h -and (Get-Date) -lt $until) { try { $h = [System.IO.File]::Open($p, 'OpenOrCreate', 'ReadWrite', 'None') } catch { Start-Sleep -Milliseconds 5 } }
        if ($h) { Start-Sleep -Milliseconds 1200; $h.Dispose() }
    }).AddArgument($script:ChatSignalLockPath)
$lkRun = $lkPs.BeginInvoke()
$lkUntil = (Get-Date).AddSeconds(20)
$lkSeen = $false
while ((Get-Date) -lt $lkUntil -and -not $lkRun.IsCompleted) {
    if (-not (& $lkFree)) { $lkSeen = $true; break }
    Start-Sleep -Milliseconds 10
}
$lkWatch = [System.Diagnostics.Stopwatch]::StartNew()
Write-ChatReloadRequest -Title 'second writer' -Cwd $projS -Kind 'deleted'
$lkWaited = $lkWatch.Elapsed.TotalMilliseconds
$null = $lkPs.EndInvoke($lkRun)
$lkPs.Dispose()
$lkSecond = @(Read-ChatRequests $script:ChatReloadPath)
Check 'a second writer while the first holds signal.lock: it waits, and keeps the first one''s request' (
    $lkSeen -and $lkWaited -ge 300 -and ($lkSecond.title -join ',') -eq 'under lock,after lock,second writer') "seen $lkSeen, waited $([int]$lkWaited) ms | $($lkSecond.title -join ',')"
# the open chip's file the same: an open, then the chip on a chat a queued
# prompt goes into - the open carried under the watch
Remove-Item -LiteralPath $script:ChatOpenPath -Force -EA SilentlyContinue
Write-ChatOpenRequest -SessionId $idS -Cwd $projS -Title 'Show fresh chat' -OldProcess 'live' -HostPids @(4242)
$opFirst = [System.IO.File]::ReadAllText($script:ChatOpenPath, $utf8) | ConvertFrom-Json
Write-ChatWatchRequest -SessionId $idS -Cwd $projS -Title 'Show fresh chat' -JobId 'job-x' -Seq 7
$opTwo = [System.IO.File]::ReadAllText($script:ChatOpenPath, $utf8) | ConvertFrom-Json
Remove-Item -LiteralPath $script:ChatOpenPath -Force
Check 'data/open-request: an open, then a watch inside one poll - the watch the file, the open carried whole under earlier' (
    $opTwo.kind -eq 'watch' -and $opTwo.jobId -eq 'job-x' -and @($opTwo.earlier).Count -eq 1 -and $opTwo.earlier[0].id -eq $opFirst.id -and
    $opTwo.earlier[0].kind -eq 'open' -and $opTwo.earlier[0].oldProcess -eq 'live' -and (@($opTwo.earlier[0].hostPids) -join ',') -eq '4242') ($opTwo | ConvertTo-Json -Compress -Depth 5)
Remove-Item -LiteralPath $script:ChatReloadPath -Force
Write-ChatReloadRequest -Title 'another' -Cwd $projS -Kind 'deleted'

# Show-ChatFresh for the overlay's chip, with a VS Code window on exactly
# its folder, by that window's title
$exactTitles = { @('notes.md - projS - Visual Studio Code') }
$script:ChatWindowTitlesSeam = $exactTitles
$reloadBytes = [System.IO.File]::ReadAllBytes($script:ChatReloadPath)
Remove-Item -LiteralPath $script:ChatOpenPath -Force -EA SilentlyContinue
Set-SfLive 1401
$script:SfCode.Clear()
$script:SfStops.Clear()
$wlPath = Join-Path $script:ChatqLogDir 'watcher.log'
$wlShow = { @(if (Test-Path -LiteralPath $wlPath) { [System.IO.File]::ReadAllLines($wlPath, $utf8) | Where-Object { $_ -like '*  show (*' } }) }
$wl0 = @(& $wlShow).Count
$c1 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -TitleB64 ([Convert]::ToBase64String($utf8.GetBytes($tSel))) -ConfigDir $sfHome)[-1]
$wl1 = @(& $wlShow)
$oBytes = [System.IO.File]::ReadAllBytes($script:ChatOpenPath)
$oq = [System.IO.File]::ReadAllText($script:ChatOpenPath, $utf8) | ConvertFrom-Json
$sameReload = [Convert]::ToBase64String($reloadBytes) -eq [Convert]::ToBase64String([System.IO.File]::ReadAllBytes($script:ChatReloadPath))
Check 'the chip: data/open-request, no BOM, with the chat, its folder, title, verdict and window' ($c1.ExitCode -eq 0 -and $oBytes[0] -eq [byte][char]'{' -and
    $oq.kind -eq 'open' -and $oq.sessionId -eq $idS -and $oq.cwd -eq $projS -and $oq.title -eq $tSel -and $oq.oldProcess -eq 'live' -and $null -eq $oq.busy -and
    (@($oq.hostPids) -join ',') -eq '4242' -and $oq.id -and $oq.at) ($oq | ConvertTo-Json -Compress)
Check 'the chip ends nothing: its idle process left running (live), and busy not judged' (
    $c1.OldProcess -eq 'live' -and $null -eq $c1.Busy -and -not @($c1.Stopped).Count -and -not $script:SfStops.Count) "$($c1.OldProcess) $($c1.Busy) $($script:SfStops -join ',')"
Check 'watcher.log: one ASCII line for the show - how, which chat, the process, busy, the windows, the outcome, the ms of each step' (
    $wl1.Count -eq $wl0 + 1 -and $wl1[-1] -match '  show \(chip\) 5f5f5f5f: live, busy unjudged, hosts 4242 -> ok in \d+ ms \(start \d+, find \d+, live \d+, jobs \d+, judge \d+, request \d+, windows \d+, code \d+, head \d+\)$' -and
    $wl1[-1] -notmatch '[^\x20-\x7E]') "$($wl1.Count - $wl0): $(@($wl1)[-1])"
Check 'code is asked once, for the folder; a run''s request beside it is left byte for byte' (($script:SfCode -join '|') -eq $projS -and $sameReload) ($script:SfCode -join '|')
Remove-Item -LiteralPath $script:ChatOpenPath -Force
$script:SfCode.Clear()
Set-SfLive 1402
$script:ChatParentSeam = $terminalParent
$c2 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
$script:ChatParentSeam = $script:SeamsAtStart.Parent
Check 'the chip on a terminal''s chat: 20, nothing written, code not asked' ($c2.ExitCode -eq 20 -and -not (Test-Path -LiteralPath $script:ChatOpenPath) -and -not $script:SfCode.Count) $c2.ExitCode
# mid-turn in a terminal: whose it is comes before held, or a tab would open
# beside a terminal that is writing to the chat. The chip reads the registry
# alone, as the panel does: busy is said there
Set-SfLive 1402 'busy'
$script:ChatParentSeam = $terminalParent
$c2b = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
$script:ChatParentSeam = $script:SeamsAtStart.Parent
Check 'the chip on a terminal''s chat mid-turn: other (20), not held - nothing written, code not asked' (
    $c2b.ExitCode -eq 20 -and $c2b.OldProcess -eq 'other' -and -not (Test-Path -LiteralPath $script:ChatOpenPath) -and -not $script:SfCode.Count) "$($c2b.ExitCode) $($c2b.OldProcess)"
$c3 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
$oq3 = if (Test-Path -LiteralPath $script:ChatOpenPath) { [System.IO.File]::ReadAllText($script:ChatOpenPath, $utf8) | ConvertFrom-Json } else { $null }
Remove-Item -LiteralPath $script:ChatOpenPath -Force -EA SilentlyContinue
Check 'the chip on a window''s working chat: 10, a request to focus it naming its window, nothing ended' (
    $c3.ExitCode -eq 10 -and $c3.OldProcess -eq 'held' -and (@($c3.HostPids) -join ',') -eq '4242' -and $oq3 -and $oq3.oldProcess -eq 'held' -and
    (@($oq3.hostPids) -join ',') -eq '4242' -and -not $script:SfStops.Contains(1402)) "$($c3.ExitCode) $($c3.OldProcess) $($oq3 | ConvertTo-Json -Compress)"
Clear-SfLive
$jR = New-TestJob 'Show fresh chat' 'running now' -Cwd $projS
Set-ChatqJobState $jR 'running' 'test'
$script:SfCode.Clear()
Remove-Item -LiteralPath $script:ChatOpenPath -Force -EA SilentlyContinue
$c4 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
$wq4 = [System.IO.File]::ReadAllText($script:ChatOpenPath, $utf8) | ConvertFrom-Json
$code4 = $script:SfCode.Count
# a live view opening holds no run back, as a chat opening does
$script:ChatShowHoldSeconds = 30
$hold4 = Get-ChatShowHold $idS
$script:ChatShowHoldSeconds = 0
# the run's handover asked a window, and none is on exactly the folder
$null = Write-ChatRunState $jR 'running' @{ HostPids = @(4242); OldProcess = 'live'; HandoverId = 'h-test' }
$script:ChatWindowTitlesSeam = { @('notes.md - my-workspace (Workspace) - Visual Studio Code') }
$c4b = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome -TitleB64 ([Convert]::ToBase64String($utf8.GetBytes($tSel))))[-1]
$wq4b = [System.IO.File]::ReadAllText($script:ChatOpenPath, $utf8) | ConvertFrom-Json
$script:ChatWindowTitlesSeam = $exactTitles
$code4b = $script:SfCode.Count
# another job's write has since replaced the slot: the chip reads this run's own file
$null = Write-ChatRunState ([pscustomobject]@{ id = 'other-run'; seq = 99; provider = 'claude'; kind = 'prompt'; title = 'other'; cwd = $projS; state = 'running' }) 'running' @{ HostPids = @(7777) }
Remove-Item -LiteralPath $script:ChatOpenPath -Force -EA SilentlyContinue
$script:ChatWindowTitlesSeam = { @('notes.md - my-workspace (Workspace) - Visual Studio Code') }
$null = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome -TitleB64 ([Convert]::ToBase64String($utf8.GetBytes($tSel))))[-1]
$wq4d = [System.IO.File]::ReadAllText($script:ChatOpenPath, $utf8) | ConvertFrom-Json
$script:ChatWindowTitlesSeam = $exactTitles
Set-ChatqJobState $jR 'queued' 'test'
$null = Remove-ChatqJob (Find-ChatqJob $jR.id) 'test'
Remove-Item -LiteralPath $script:ChatOpenPath -Force -EA SilentlyContinue
Check 'the chip while a queued prompt runs in that chat: watch (16) - its live view asked for, by job, and the window brought forward' (
    $c4.ExitCode -eq 16 -and $c4.Outcome -eq 'watch' -and $wq4.kind -eq 'watch' -and $wq4.jobId -eq $jR.id -and [int]$wq4.seq -eq [int]$jR.seq -and
    $wq4.sessionId -eq $idS -and $wq4.cwd -eq $projS -and $wq4.title -eq 'Show fresh chat' -and $wq4.home -eq $sfHome -and @($wq4.hostPids).Count -eq 0 -and
    $wq4.id -and $wq4.at -and $code4 -eq 1 -and $null -eq $hold4) "$($c4.ExitCode) $($wq4 | ConvertTo-Json -Compress) code $code4 hold $hold4"
Check 'with the run''s handover window named and none exactly on the folder: that window in the request, and 25 - no code -n' (
    $c4b.ExitCode -eq 25 -and $wq4b.kind -eq 'watch' -and (@($wq4b.hostPids) -join ',') -eq '4242' -and $wq4b.title -eq $tSel -and $code4b -eq 1) "$($c4b.ExitCode) $($wq4b | ConvertTo-Json -Compress) code $code4b"
Check 'the chip while another job''s write holds the slot: this run''s handover window still, from its own file' (
    $wq4d.kind -eq 'watch' -and $wq4d.jobId -eq $jR.id -and (@($wq4d.hostPids) -join ',') -eq '4242') ($wq4d | ConvertTo-Json -Compress)
Set-SfAgents @(New-SfLive 1406 'busy' 'print')
# the chip reads the registry alone, where Claude Code 2.1.283 writes a
# claude -p as interactive, stamped sdk-cli
Set-SfSession 1406 'busy' 'interactive' 'sdk-cli'
$c4c = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
Check 'someone''s own claude -p going into it, no job of chatq''s: 15, as before - nothing asked of the window' (
    $c4c.ExitCode -eq 15 -and -not (Test-Path -LiteralPath $script:ChatOpenPath)) $c4c.ExitCode
Clear-SfLive
Set-SfLive 1403
$script:SfCode.Clear()
$script:ChatWindowTitlesSeam = { @('notes.md - my-workspace (Workspace) - Visual Studio Code') }
$c5 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
Set-SfLive 1404
$script:ChatWindowTitlesSeam = $exactTitles
$c6 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
Check 'held in a window, none exactly its folder: 25, and no code -n to open a second; one exactly it: code' (
    $c5.ExitCode -eq 25 -and $c6.ExitCode -eq 0 -and $script:SfCode.Count -eq 1) "$($c5.ExitCode) $($c6.ExitCode) $($script:SfCode.Count)"
Clear-SfLive
$c7 = @(Show-ChatFresh -Via chip -SessionId '5e5e5e5e-5e5e-4e5e-8e5e-5e5e5e5e5e5e' -Cwd $projS -ConfigDir $sfHome)[-1]
$script:ChatCodeSeam = { param($f) [pscustomobject]@{ Ok = $false; Code = 'no-code'; Why = 'none'; Slow = $false } }
$c8 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
$script:ChatCodeSeam = $script:SeamsAtStart.Code
$wl2 = @(& $wlShow).Count
$c9 = @(Show-ChatFresh -Via chip -SessionId "x'; exit 0; '" -Cwd $projS -ConfigDir $sfHome)[-1]
$wl3 = @(& $wlShow).Count
$script:ChatWindowTitlesSeam = $script:SeamsAtStart.Titles
Check 'a chat not started yet: 30; no code command: 40; no session id: 50, and no line in watcher.log for it' (
    $c7.ExitCode -eq 30 -and $c8.ExitCode -eq 40 -and $c9.ExitCode -eq 50 -and $wl3 -eq $wl2) "$($c7.ExitCode) $($c8.ExitCode) $($c9.ExitCode) $wl2 $wl3"
# a chat Claude Code never lists - its head says an SDK started it, as every
# one + New chat made: the request still goes, for the window's terminal
# offer, and the code is unlisted (21), which the overlay does not take as
# shown. Its window not brought forward as well - code not found, code
# failing, a window of several folders - says both (42, 43, 26), so the tray
# keeps saying why. Hidden only by its tail, it is mended as the window
# opens it: ok.
$sdkLine = { param($v) '{"type":"user","entrypoint":"' + $v + '","sessionId":"' + $idS + '","message":{"role":"user","content":"x"}}' + "`n" }
$unT = Join-Path $sb 'unlisted-chat.jsonl'
[System.IO.File]::WriteAllText($unT, (& $sdkLine 'sdk-cli') + (& $sdkLine 'claude-vscode'), $utf8)
$tailT = Join-Path $sb 'tail-hidden-chat.jsonl'
[System.IO.File]::WriteAllText($tailT, (& $sdkLine 'claude-vscode') + (& $sdkLine 'sdk-cli'), $utf8)
Set-SfLive 1405
$script:ChatWindowTitlesSeam = $exactTitles
$script:SfCode.Clear()
$script:ChatCodeSeam = { param($f) $script:SfCode.Add($f); [pscustomobject]@{ Ok = $true; Code = 'ok'; Why = $null; Slow = $false } }
Remove-Item -LiteralPath $script:ChatOpenPath -Force -EA SilentlyContinue
$cU = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome -Transcript $unT)[-1]
$codeU = $script:SfCode.Count
$oqU = if (Test-Path -LiteralPath $script:ChatOpenPath) { [System.IO.File]::ReadAllText($script:ChatOpenPath, $utf8) | ConvertFrom-Json } else { $null }
Remove-Item -LiteralPath $script:ChatOpenPath -Force -EA SilentlyContinue
$script:ChatCodeSeam = { param($f) [pscustomobject]@{ Ok = $false; Code = 'no-code'; Why = 'none'; Slow = $false } }
$cU2 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome -Transcript $unT)[-1]
$script:ChatCodeSeam = { param($f) [pscustomobject]@{ Ok = $false; Code = 'code-failed'; Why = 'exit 1'; Slow = $false } }
$cU3 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome -Transcript $unT)[-1]
$script:ChatCodeSeam = $script:SeamsAtStart.Code
$script:ChatWindowTitlesSeam = { @('notes.md - my-workspace (Workspace) - Visual Studio Code') }
$cU4 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome -Transcript $unT)[-1]
$script:ChatWindowTitlesSeam = $exactTitles
$cT = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome -Transcript $tailT)[-1]
Remove-Item -LiteralPath $script:ChatOpenPath -Force -EA SilentlyContinue
$script:ChatWindowTitlesSeam = $script:SeamsAtStart.Titles
Clear-SfLive
Check 'the chip on a chat Claude Code never lists: unlisted (21), the request written all the same, the window brought forward; hidden by its tail only: 0' (
    $cU.ExitCode -eq 21 -and $cU.Outcome -eq 'unlisted' -and $oqU -and $oqU.kind -eq 'open' -and $oqU.sessionId -eq $idS -and $codeU -eq 1 -and
    $cT.ExitCode -eq 0) "$($cU.ExitCode) $($cT.ExitCode) code $codeU $($oqU | ConvertTo-Json -Compress)"
Check 'unlisted and its window not brought forward: code not found 42, code failing 43, a window of several folders 26 - both said, never 21' (
    $cU2.ExitCode -eq 42 -and $cU2.Outcome -eq 'unlisted-no-code' -and $cU3.ExitCode -eq 43 -and $cU3.Outcome -eq 'unlisted-code-failed' -and
    $cU4.ExitCode -eq 26 -and $cU4.Outcome -eq 'unlisted-not-raised') "$($cU2.ExitCode) $($cU3.ExitCode) $($cU4.ExitCode) $($cU4.Outcome)"
$v = ConvertTo-ChatFreshVerdict ([pscustomobject]@{ Busy = $false; OldProcess = 'ended'; Outcome = 'ok'; HostPids = @(1234) })
$vo = $v | ConvertFrom-Json
Check 'Show it''s verdict: one ASCII line, the four fields' ($v -notmatch '[^\x20-\x7E]' -and $vo.busy -eq $false -and $vo.oldProcess -eq 'ended' -and $vo.outcome -eq 'ok' -and
    (@($vo.hostPids) -join ',') -eq '1234' -and (ConvertTo-ChatFreshVerdict ([pscustomobject]@{ Busy = $null; OldProcess = 'none'; Outcome = 'ok'; HostPids = @() })) -eq '{"busy":null,"oldProcess":"none","outcome":"ok","hostPids":[]}') $v

# a queued run end to end, and what the alert says
$lastAlert = { @([System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'alerts.log'), $utf8) | Where-Object { $_ -match "`tdone`t" })[-1] }
$runS = {
    param([string]$Say)
    $j = New-TestJob 'Show fresh chat' $Say -Cwd $projS
    Set-ChatqProp $j 'home' $sfHome; Save-ChatqJob $j
    Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $j.id)
    return (Find-ChatqJob $j.id)
}
$script:SfStops.Clear()
Set-SfLive 1501
$e1 = & $runS 'nobody here'
$rqE = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
$a1 = & $lastAlert
Check 'a run into a chat a window holds, nobody at the PC: its process left running - the window closes its tab first - and the request names the chat, its window and the job' (
    $e1.state -eq 'done' -and -not $script:SfStops.Count -and $rqE.sessionId -eq $idS -and $rqE.oldProcess -eq 'live' -and (@($rqE.hostPids) -join ',') -eq '4242' -and
    $rqE.jobId -eq $e1.id) ($rqE | ConvertTo-Json -Compress)
Check 'and the alert says to show it before typing' ($a1 -like '*Show it in VS Code before typing*') $a1
Clear-SfLive
$script:ChatqIdleSeam = 30
Set-SfLive 1502
$script:SfStops.Clear()
$null = & $runS 'someone here'
$a2 = & $lastAlert
$script:ChatqIdleSeam = 99999
Check 'someone at the PC: left running, and the alert says to show it before typing' ($a2 -like '*before typing*' -and -not $script:SfStops.Count) $a2
Clear-SfLive
Set-SfLive 1503
$script:ChatParentSeam = $terminalParent
$null = & $runS 'terminal'
$script:ChatParentSeam = $script:SeamsAtStart.Parent
$a3 = & $lastAlert
Check 'open in a terminal: the alert says to type there' ($a3 -like '*open in a terminal too*') $a3
Clear-SfLive
# nothing held the chat as the run began, but a window opened it meanwhile:
# the fake run writes that window's process into the registry as it goes,
# and claude agents lists it from then on
Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
$env:FAKE_AGENTS_FILE = Join-Path $sb 'agents-late.json'
Remove-Item -LiteralPath $env:FAKE_AGENTS_FILE -Force -EA SilentlyContinue
$env:FAKE_REGISTER = Join-Path $sfSess '1504.json'
$env:FAKE_REGISTER_BODY = ([ordered]@{ pid = 1504; sessionId = $idS; cwd = $projS; startedAt = 0; kind = 'interactive'; entrypoint = 'claude-vscode'
        pidDomain = "win32:$([Environment]::MachineName)"; status = 'idle'; updatedAt = 0 } | ConvertTo-Json -Compress).Replace('"startedAt":0', '"startedAt":{{NOW}}')
$script:SfStops.Clear()
$e4 = & $runS 'opened meanwhile'
Remove-Item -LiteralPath $env:FAKE_AGENTS_FILE -Force -EA SilentlyContinue
Remove-Item env:FAKE_REGISTER, env:FAKE_REGISTER_BODY, env:FAKE_AGENTS_FILE
$rqL = if (Test-Path -LiteralPath $script:ChatReloadPath) { [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json } else { $null }
$a4 = & $lastAlert
Check 'a window that opened the chat during the run: treated as holding it - its process left to the window, the window told, the alert says so' (
    $e4.state -eq 'done' -and $rqL -and $rqL.kind -eq 'ran' -and $rqL.sessionId -eq $idS -and $rqL.oldProcess -eq 'live' -and
    -not $script:SfStops.Count -and $a4 -like '*Show it in VS Code*') "$($e4.state) $($rqL | ConvertTo-Json -Compress) $($script:SfStops -join ',') $a4"
# that window's process, gone as a closed tab's would be
Remove-Item -LiteralPath (Join-Path $sfSess '1504.json') -Force -EA SilentlyContinue
# one in the registry from before the run, which claude agents did not list
# (another chat's is all it names): not opened meanwhile, so not this
Set-SfSession 1505
$env:FAKE_AGENTS = '[{"pid":77,"sessionId":"00000000-0000-4000-8000-000000000077","kind":"interactive","status":"idle","startedAt":0}]'
$script:SfStops.Clear()
$null = & $runS 'opened before'
$rqN = if (Test-Path -LiteralPath $script:ChatReloadPath) { [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json } else { $null }
Check 'one open from before that nothing reported live is no late opener: no request' (-not ($rqN -and $rqN.kind -eq 'ran' -and $rqN.id -ne $rqL.id) -and -not $script:SfStops.Count) ($rqN | ConvertTo-Json -Compress)
Clear-SfLive
# someone's own claude -p into the chat while the run went on: registered
# interactive as Claude Code 2.1.283 does, but stamped sdk-cli - no window
Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
$env:FAKE_REGISTER = Join-Path $sfSess '1506.json'
$env:FAKE_REGISTER_BODY = ([ordered]@{ pid = 1506; sessionId = $idS; cwd = $projS; startedAt = 0; kind = 'interactive'; entrypoint = 'sdk-cli'
        pidDomain = "win32:$([Environment]::MachineName)"; status = 'busy'; updatedAt = 0 } | ConvertTo-Json -Compress).Replace('"startedAt":0', '"startedAt":{{NOW}}')
$lgAt = & $sfLogN   # from here on: a done job before it may have had its number
$e6 = & $runS 'a claude -p meanwhile'
Remove-Item env:FAKE_REGISTER, env:FAKE_REGISTER_BODY
$rqP = if (Test-Path -LiteralPath $script:ChatReloadPath) { [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json } else { $null }
$lgP = @([System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'watcher.log'), $utf8) | Select-Object -Skip $lgAt | Where-Object { $_ -like "*#$($e6.seq) a window opened the chat during the run*" })
Check 'a claude -p into the chat during the run, stamped sdk-cli: no window that opened it - no request, nothing stale' (
    $e6.state -eq 'done' -and -not ($rqP -and $rqP.kind -eq 'ran') -and -not $lgP.Count -and -not (Get-ChatField $e6.result 'stale')) "$($e6.state) $($rqP | ConvertTo-Json -Compress) $($lgP -join ' | ')"
Clear-SfLive

# the code CLI: what it inherits, how it is started, where it is found
$drops = @(Get-ChatCodeEnvDrops @('PATH', 'CLAUDE_CONFIG_DIR', 'VSCODE_PID', 'vscode_cwd', 'ELECTRON_RUN_AS_NODE', 'electron_no_attach_console'))
Check 'code: VS Code''s and Electron''s variables dropped, in any case; the rest kept' (($drops -join ',') -eq 'VSCODE_PID,vscode_cwd,ELECTRON_RUN_AS_NODE,electron_no_attach_console') ($drops -join ',')
$lc = Get-ChatCodeLaunch 'C:\VS Code\bin\code.cmd' 'D:\a & b' $true
$lp = Get-ChatCodeLaunch 'C:\VS Code\bin\code.cmd' 'D:\100%' $true
$lx = Get-ChatCodeLaunch 'C:\VS Code\Code.exe' 'D:\a b' $true
Check 'code.cmd through cmd, & kept literal; a % refused; an .exe started itself, with -n' (
    $lc.Exe -like '*cmd*' -and $lc.Arguments -eq '/d /s /v:off /c ""C:\VS Code\bin\code.cmd" -n "D:\a & b""' -and $null -eq $lp -and
    $lx.Exe -eq 'C:\VS Code\Code.exe' -and $lx.Arguments -eq '-n "D:\a b"') "$($lc.Arguments) | $($lx.Arguments)"
$env:CHATQ_CODE = 'C:\x\code.cmd'
$fc1 = Find-ChatCodeCommand
Remove-Item env:CHATQ_CODE
$pfWas = $env:ProgramFiles; $laWas = $env:LOCALAPPDATA; $pathWas = $env:PATH
$pfS = Join-Path $sb 'pf'
$null = New-Item -ItemType Directory -Path (Join-Path $pfS 'Microsoft VS Code\bin') -Force
[System.IO.File]::WriteAllText((Join-Path $pfS 'Microsoft VS Code\bin\code.cmd'), '@echo off', $utf8)
$env:ProgramFiles = $pfS; $env:LOCALAPPDATA = Join-Path $sb 'no-local'; $env:PATH = Join-Path $env:SystemRoot 'System32'
try { $fc2 = Find-ChatCodeCommand } finally { $env:ProgramFiles = $pfWas; $env:LOCALAPPDATA = $laWas; $env:PATH = $pathWas }
Check 'code found: CHATQ_CODE first, else where the system installer puts it' ($fc1 -eq 'C:\x\code.cmd' -and $fc2 -eq (Join-Path $pfS 'Microsoft VS Code\bin\code.cmd')) "$fc1 | $fc2"
# two installs, as on the machine this was found on: the one running wins
# over PATH and the installers' places, and a Code.exe with no bin\ beside
# it is passed over
$codeRun = Join-Path $sb 'code-running'
$null = New-Item -ItemType Directory -Path (Join-Path $codeRun 'bin') -Force
[System.IO.File]::WriteAllText((Join-Path $codeRun 'bin\code.cmd'), '@echo off', $utf8)
$env:ProgramFiles = $pfS; $env:LOCALAPPDATA = Join-Path $sb 'no-local'; $env:PATH = Join-Path $env:SystemRoot 'System32'
try {
    $script:ChatCodeExesSeam = { @((Join-Path $sb 'code-bare\Code.exe'), (Join-Path $codeRun 'Code.exe')) }
    $fc3 = Find-ChatCodeCommand
    $script:ChatCodeExesSeam = { @(Join-Path $sb 'code-bare\Code.exe') }
    $fc4 = Find-ChatCodeCommand
}
finally { $env:ProgramFiles = $pfWas; $env:LOCALAPPDATA = $laWas; $env:PATH = $pathWas; $script:ChatCodeExesSeam = { @() } }
Check 'code found beside the running Code.exe first; one with no bin\ beside it passed over' ($fc3 -eq (Join-Path $codeRun 'bin\code.cmd') -and $fc4 -eq (Join-Path $pfS 'Microsoft VS Code\bin\code.cmd')) "$fc3 | $fc4"

# the chip's child: every value quoted, the title only as base64
$script:SfSpawn = $null
$script:ChatShowSpawnSeam = { param($c) $script:SfSpawn = $c; 'spawned' }
$Hs = @{ Ctx = @{ ClaudeHome = $sfHome } }
$evil = "Evil'; Remove-Item x; '"
$rowS = { param($cwd, $sid = $idS) [pscustomobject]@{ provider = 'claude'; sessionId = $sid; cwd = $cwd; title = $evil; key = "s:$sid" } }
$cmd1 = $script:SfSpawn
$script:SfSpawn = $null
$script:ChatShowSpawnSeam = { param($c) $null }

# the chip's timing, placing and rows - the pure parts
Check 'the chip''s rest is 400 ms unless set - the config''s default' ((Get-ChatOverlayConfig ([pscustomobject]@{})).chipDelayMs -eq 400)
$cdLo = (Get-ChatOverlayConfig ([pscustomobject]@{ overlay = [pscustomobject]@{ chipDelayMs = 20 } })).chipDelayMs
$cdHi = (Get-ChatOverlayConfig ([pscustomobject]@{ overlay = [pscustomobject]@{ chipDelayMs = 9000 } })).chipDelayMs
$cdSet = (Get-ChatOverlayConfig ([pscustomobject]@{ overlay = [pscustomobject]@{ chipDelayMs = 250 } })).chipDelayMs
Check 'a rest set in config.json: 250 ms as set; held to 100 to 3000' ($cdSet -eq 250 -and $cdLo -eq 100 -and $cdHi -eq 3000) "$cdSet $cdLo $cdHi"
Check 'the tray''s words for how an open went: every end but 0 says something - held, a bad id or folder, and a code it does not know (a crash) too' (
    (Get-ChatOverlayOpenBalloon 20) -like '*open in a terminal*' -and (Get-ChatOverlayOpenBalloon 25) -like '*bring it forward yourself*' -and
    $null -eq (Get-ChatOverlayOpenBalloon 0) -and (Get-ChatOverlayOpenBalloon 10) -like '*at work*' -and (Get-ChatOverlayOpenBalloon 50) -like 'Not opened*' -and
    (Get-ChatOverlayOpenBalloon 1) -like '*code 1*' -and (Get-ChatOverlayOpenBalloon -1) -like '*code -1*')
$osB = Get-ChatOverlayOpenSay 'A chat' 'busy' -Seconds 7
$osOk = Get-ChatOverlayOpenSay 'A chat' 'done' 0
$osF = Get-ChatOverlayOpenSay 'A chat' 'done' 20
$osL = Get-ChatOverlayOpenSay 'A chat' 'late'
$osN = Get-ChatOverlayOpenSay 'A chat' 'nostart'
Check 'the panel''s line for an open: busy with its seconds, kept while it runs; opened, briefly; a failure, a timeout or a child that did not start said in warn''s tone, and kept longer' (
    $osB.Text -eq "opening 'A chat'" -and $osB.Tone -eq 'dim' -and $osB.Keep -eq 0 -and $osOk.Text -eq "now tracking 'A chat'" -and $osOk.Keep -eq 5 -and
    $osF.Text -like "'A chat' - *terminal*" -and $osF.Tone -eq 'warn' -and $osL.Text -like '*no answer in 60 s*' -and $osL.Tone -eq 'warn' -and
    $osN.Text -like '*did not start*' -and $osN.Tone -eq 'warn' -and $osF.Keep -gt $osOk.Keep) "$($osB.Text) / $($osOk.Text) / $($osF.Text) / $($osL.Text) / $($osN.Text)"
$osU = Get-ChatOverlayOpenSay 'A chat' 'done' 21
Check 'a chat Claude Code never lists (21): the tray says its window offers a terminal, and the panel''s line says so in dim, as for a live view - no failure' (
    (Get-ChatOverlayOpenBalloon 21) -like '*does not list that chat*terminal*' -and $osU.Text -like "'A chat' - *terminal*" -and $osU.Tone -eq 'dim' -and $osU.Keep -eq 8) "$(Get-ChatOverlayOpenBalloon 21) / $($osU.Text) $($osU.Tone)"
$osU43 = Get-ChatOverlayOpenSay 'A chat' 'done' 43
Check 'never listed and its window not brought forward: the terminal offer and why it may be behind, in warn''s tone - 43 still points at watcher.log' (
    (Get-ChatOverlayOpenBalloon 26) -like '*does not list that chat*bring it forward yourself*' -and
    (Get-ChatOverlayOpenBalloon 42) -like '*does not list that chat*code command was not found*' -and
    (Get-ChatOverlayOpenBalloon 43) -like '*does not list that chat*code failed*watcher.log*' -and $osU43.Tone -eq 'warn') "$(Get-ChatOverlayOpenBalloon 26) / $(Get-ChatOverlayOpenBalloon 42) / $($osU43.Text) $($osU43.Tone)"
Check 'a window exactly on the folder, from its title' ((Test-ChatWindowExact 'D:\w\projS' @('a.ps1 - projS - Visual Studio Code')) -and
    (Test-ChatWindowExact 'D:\w\projS' @('projS - Visual Studio Code [Administrator]')) -and -not (Test-ChatWindowExact 'D:\w\projS' @('a.ps1 - projS-Mobile - Visual Studio Code')) -and
    -not (Test-ChatWindowExact 'D:\w\projS' @('x - ws (Workspace) - Visual Studio Code')))
Check 'with a profile other than Default, its name after the folder''s: still exactly it - only a real profile''s name is taken off' (
    (Test-ChatWindowExact 'D:\w\projS' @('a.ps1 - projS - Work - Visual Studio Code') @('Work')) -and
    (Test-ChatWindowExact 'D:\w\projS' @('projS - Work - Visual Studio Code') @('Work')) -and
    -not (Test-ChatWindowExact 'D:\w\projS' @('a.ps1 - projS - Work - Visual Studio Code')) -and
    -not (Test-ChatWindowExact 'D:\w\projS' @('projS - ws (Workspace) - Visual Studio Code') @('Work')) -and
    (Test-ChatWindowExact 'D:\w\projS' @('a.ps1 - projS - Visual Studio Code') @('Work')))
$apWas = $env:APPDATA
$apS = Join-Path $sb 'appdata'
$null = New-Item -ItemType Directory -Path (Join-Path $apS 'Code\User\globalStorage') -Force
[System.IO.File]::WriteAllText((Join-Path $apS 'Code\User\globalStorage\storage.json'),
    '{"userDataProfilesMigration":true,"userDataProfiles":[{"location":"a1b2","name":"Work"},{"location":"c3d4","name":"Play","icon":"x"}]}', $utf8)
$script:ChatCodeProfilesSeam = $null
$env:APPDATA = $apS
try { $profS = @(Get-ChatCodeProfileNames) } finally { $env:APPDATA = $apWas; $script:ChatCodeProfilesSeam = { @() } }
Check 'VS Code''s profile names, read from its storage.json' (($profS -join ',') -eq 'Work,Play') ($profS -join ',')
$script:ChatCodeProfilesSeam = { @('Work') }
$script:ChatWindowTitlesSeam = { @('notes.md - projS - Work - Visual Studio Code') }
Set-SfLive 1405
$script:SfCode.Clear()
$script:ChatCodeSeam = { param($f) $script:SfCode.Add($f); [pscustomobject]@{ Ok = $true; Code = 'ok'; Why = $null; Slow = $false } }
$c10 = @(Show-ChatFresh -Via chip -SessionId $idS -Cwd $projS -ConfigDir $sfHome)[-1]
$script:ChatCodeSeam = $script:SeamsAtStart.Code
$script:ChatWindowTitlesSeam = $script:SeamsAtStart.Titles
$script:ChatCodeProfilesSeam = { @() }
Remove-Item -LiteralPath $script:ChatOpenPath -Force -EA SilentlyContinue
Clear-SfLive
Check 'the chip on a chat whose window has a profile: the window brought forward, not 25' ($c10.ExitCode -eq 0 -and $script:SfCode.Count -eq 1) "$($c10.ExitCode) $($script:SfCode.Count)"

$script:ChatStopSeam = $script:SeamsAtStart.Stop
$script:ChatParentSeam = $script:SeamsAtStart.Parent
$script:ChatCodeSeam = $script:SeamsAtStart.Code
$script:ChatqAliveSeam = $null
Clear-SfLive
# the windows its stops were noted in: no section after this one's
Remove-Item -LiteralPath $script:ChatIdleEndedPath -Force -EA SilentlyContinue
