# tests/sections/native-step.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# --- a pick's own failure (Invoke-ChatqPick, native/SPEC.md 3.6) -------------
Section 'native helper steps'

# A run that throws, through the loop and through Invoke-ChatqPick alone:
# the same error line, the job failed, and its failed alert sent while
# ChatqAlertJob still names it. Only the jobs made here are seen, and every
# other call the loop makes is stubbed.
$nsFnWas = @{}
foreach ($k in 'Get-ChatqJobs', 'Restore-ChatqWatchState', 'Repair-ChatqInterrupted', 'Test-ChatqHeldWaiting', 'Test-ChatqReplyOpen', 'Invoke-ChatqWatchAutoScan',
    'Clear-ChatqStrayFiles', 'Update-ChatqBlock', 'Set-ChatqKeepAwake', 'Save-ChatqWatchState', 'Write-ChatqBoard', 'Confirm-ChatqAllowed', 'Invoke-ChatqJob',
    'Send-ChatqAlert', 'Write-ChatqWatchLog') { $nsFnWas[$k] = (Get-Item "function:$k").ScriptBlock }
$nsSentWas = $script:ChatqAskSent
$nsAlertWas = $script:ChatqAlertJob
$nsLoopJob = New-TestJob 'plugin' 'a pick that throws, in the loop'
$nsPickJob = New-TestJob 'plugin' 'a pick that throws, on its own'
$script:nsIds = @($nsLoopJob.id)
$script:nsLog = New-Object System.Collections.Generic.List[string]
$script:nsAlerts = New-Object System.Collections.Generic.List[object]
try {
    $script:ChatqAskSent = @{}
    Set-Item function:Get-ChatqJobs { @(& $nsFnWas['Get-ChatqJobs'] | Where-Object { $script:nsIds -contains $_.id }) }
    Set-Item function:Restore-ChatqWatchState { param($W) $false }
    Set-Item function:Repair-ChatqInterrupted { }
    Set-Item function:Test-ChatqHeldWaiting { $false }
    Set-Item function:Test-ChatqReplyOpen { param($Cfg) $false }
    Set-Item function:Invoke-ChatqWatchAutoScan { param($W) 0 }
    Set-Item function:Clear-ChatqStrayFiles { @() }
    Set-Item function:Update-ChatqBlock { param($W, $Job, [switch]$Force) }
    Set-Item function:Set-ChatqKeepAwake { param([bool]$On) }
    Set-Item function:Save-ChatqWatchState { param($W) }
    Set-Item function:Write-ChatqBoard { }
    Set-Item function:Confirm-ChatqAllowed { param($W, $Job) $true }
    # the loop leaves through its stop path on the next pass
    Set-Item function:Invoke-ChatqJob { param($W, $Job) Set-Content -LiteralPath $script:ChatqStopPath -Value 'stop' -Encoding ASCII; throw 'the run broke' }
    Set-Item function:Send-ChatqAlert { param([string]$Kind, [string]$Text, [int]$Priority, $Job) $script:nsAlerts.Add([pscustomobject]@{ Kind = $Kind; Text = $Text; Priority = $Priority; Job = $Job.id; AlertJob = $script:ChatqAlertJob }); $true }
    Set-Item function:Write-ChatqWatchLog { param([string]$Text) $script:nsLog.Add($Text) }

    Invoke-ChatqWatchLoop -Foreground *> $null
    $nsLoopAfter = $script:ChatqAlertJob
    $nsLoopLog = @($script:nsLog | Where-Object { $_ -like '#* error: *' })

    $script:nsIds = @($nsPickJob.id)
    $script:nsLog.Clear()
    $nsW = New-ChatqWatchState
    $nsW.current = 'something'
    $script:ChatqAlertJob = "#$($nsPickJob.seq)"
    Invoke-ChatqPick $nsW (Find-ChatqJob $nsPickJob.id -Exact)
    $nsPickLog = @($script:nsLog | Where-Object { $_ -like '#* error: *' })
    Remove-Item -LiteralPath $script:ChatqStopPath -Force -EA SilentlyContinue
}
finally {
    foreach ($k in $nsFnWas.Keys) { Set-Item "function:$k" $nsFnWas[$k] }
    $script:ChatqAskSent = $nsSentWas
    $script:ChatqAlertJob = $nsAlertWas
}
$nsBad = @()
$nsLines = @()
foreach ($c in @(@{ Name = 'loop'; Job = $nsLoopJob; Log = $nsLoopLog; Alert = $script:nsAlerts[0] }, @{ Name = 'pick'; Job = $nsPickJob; Log = $nsPickLog; Alert = $script:nsAlerts[1] })) {
    $s = $c.Job.seq
    $f = Find-ChatqJob $c.Job.id -Exact
    if ($c.Log.Count -ne 1 -or $c.Log[0] -notmatch "^#$s error: the run broke @ at .+native-step\.ps1: line \d+\r?$") { $nsBad += "$($c.Name): log '$($c.Log -join ' | ')'" }
    else { $nsLines += $c.Log[0].Substring("#$s".Length) }
    if ($f.state -ne 'failed' -or $f.result.kind -ne 'failed' -or $f.result.reason -ne 'chatq error: the run broke' -or @($f.history)[-1].why -ne 'chatq error') { $nsBad += "$($c.Name): job $($f.state) $($f.result | ConvertTo-Json -Compress)" }
    $a = $c.Alert
    if (-not $a -or $a.Kind -ne 'failed' -or $a.Text -ne "$($c.Job.title) $($script:ChatqDot) chatq error: the run broke" -or $a.Priority -ne 2 -or $a.Job -ne $c.Job.id -or $a.AlertJob -ne "#$s") { $nsBad += "$($c.Name): alert $($a | ConvertTo-Json -Compress)" }
}
if ($script:nsAlerts.Count -ne 2) { $nsBad += "$($script:nsAlerts.Count) alerts" }
if ($nsLines.Count -eq 2 -and $nsLines[0] -cne $nsLines[1]) { $nsBad += "lines differ: '$($nsLines[0])' / '$($nsLines[1])'" }
if ($null -ne $nsLoopAfter) { $nsBad += "the loop left ChatqAlertJob '$nsLoopAfter'" }
if ($null -ne $nsW.current) { $nsBad += "Invoke-ChatqPick left current '$($nsW.current)'" }
Check 'a pick that throws: the same error line, the job failed and its failed alert while ChatqAlertJob names it, through the loop or Invoke-ChatqPick' (-not $nsBad) ($nsBad -join '; ')
# gone again, their numbers free: the sections after count the queue as it was
foreach ($c in $nsLoopJob, $nsPickJob) { $null = Remove-ChatqJob (Find-ChatqJob $c.id -Exact) 'test' }

# --- the pid seams (Get-ChatqRunnerPid, native/SPEC.md 3.6) -----------------
# A step names chatqd wherever the watcher's identity is written: a run's
# job and run-state, state.json and the permit.log/ask.log tags. The seam
# values here are no live process; with them gone, every site says $PID.
$nsSeamPid = 987654
if ($nsSeamPid -eq $PID) { $nsSeamPid++ }
$nsSeamAt = (Get-Date).AddHours(-1).ToString('o')
$nsStateWas = Read-TestFile $script:ChatqStatePath
$nsRsSeamWas = $script:ChatRunStateSeam
$script:nsSeen = $null
$nsRunJob = New-TestJob 'plugin' 'a run under the pid seams'
try {
    $script:ChatqWatcherPid = $nsSeamPid
    $script:ChatqWatcherStartedAt = $nsSeamAt
    $script:ChatqRunnerPid = $nsSeamPid
    # what is on disk as the run goes in: the job, the run-state, state.json
    $script:ChatRunStateSeam = {
        param($s)
        if ($s.phase -eq 'running') {
            $script:nsSeen = @{ Job = (Find-ChatqJob ([string]$s.jobId) -Exact).runnerPid; RunState = $s.runnerPid; State = (Read-TestFile $script:ChatqStatePath) }
        }
    }
    Invoke-ChatqJob (New-ChatqWatchState) (Find-ChatqJob $nsRunJob.id -Exact) *> $null
    Write-ChatqPermitLog 'native-step: the seam tag'
    Write-ChatqAskLog 'native-step: the seam tag'
    $nsTagged = @(foreach ($n in 'permit.log', 'ask.log') { @([System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir $n), $utf8))[-1] })
}
finally {
    $script:ChatqWatcherPid = $null
    $script:ChatqWatcherStartedAt = $null
    $script:ChatqRunnerPid = $null
    $script:ChatRunStateSeam = $nsRsSeamWas
}
Write-ChatqPermitLog 'native-step: no seam'
$nsUntagged = @([System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'permit.log'), $utf8))[-1]
$nsBad = @()
$nsDone = Find-ChatqJob $nsRunJob.id -Exact
if (-not $script:nsSeen) { $nsBad += "no running run-state ($($nsDone.state))" }
else {
    if ([int]$script:nsSeen.Job -ne $nsSeamPid) { $nsBad += "job runnerPid $($script:nsSeen.Job)" }
    if ([int]$script:nsSeen.RunState -ne $nsSeamPid) { $nsBad += "run-state runnerPid $($script:nsSeen.RunState)" }
    if ($script:nsSeen.State -notmatch "`"pid`":\s*$nsSeamPid\b" -or $script:nsSeen.State -notmatch "`"startedAt`":\s*`"$([regex]::Escape($nsSeamAt))`"") { $nsBad += "state.json $($script:nsSeen.State)" }
}
foreach ($l in $nsTagged) { if ($l -notmatch "  \[$nsSeamPid\] native-step: the seam tag$") { $nsBad += "log line '$l'" } }
if ($nsUntagged -notmatch "  \[$PID\] native-step: no seam$") { $nsBad += "no seam: '$nsUntagged'" }
if ((Get-ChatqRunnerPid) -ne $PID) { $nsBad += "no seam: Get-ChatqRunnerPid $(Get-ChatqRunnerPid)" }
Check 'the pid seams set: the job''s and the run-state''s runnerPid, state.json''s pid and startedAt and the permit.log/ask.log tags name them; unset, $PID again' (
    -not $nsBad -and $nsDone.state -eq 'done') "$($nsDone.state) $($nsBad -join '; ')"
Restore-TestFile $script:ChatqStatePath $nsStateWas
$null = Remove-ChatqJob $nsDone 'test'

# Repair-ChatqInterrupted leaves alone a job whose runnerPid is the seam's:
# chatqd holds the lock and runs it. The same job, with the seam gone, is
# one a dead watcher left.
$nsFnWas = @{}
foreach ($k in 'Get-ChatqJobs', 'Send-ChatqAlert') { $nsFnWas[$k] = (Get-Item "function:$k").ScriptBlock }
$nsRep = New-TestJob 'plugin' 'running under chatqd'
Set-ChatqProp $nsRep 'runnerPid' $nsSeamPid; Set-ChatqProp $nsRep 'startedAt' (Get-ChatqStamp); Set-ChatqJobState $nsRep 'running' 'test'
$script:nsIds = @($nsRep.id)
try {
    Set-Item function:Get-ChatqJobs { @(& $nsFnWas['Get-ChatqJobs'] | Where-Object { $script:nsIds -contains $_.id }) }
    Set-Item function:Send-ChatqAlert { $true }
    $script:ChatqRunnerPid = $nsSeamPid
    try { Repair-ChatqInterrupted } finally { $script:ChatqRunnerPid = $null }
    $nsRepSet = Find-ChatqJob $nsRep.id -Exact
    Repair-ChatqInterrupted
    $nsRepUnset = Find-ChatqJob $nsRep.id -Exact
}
finally { foreach ($k in $nsFnWas.Keys) { Set-Item "function:$k" $nsFnWas[$k] } }
Check 'Repair-ChatqInterrupted skips a job whose runnerPid is the seam''s, and repairs it once the seam is gone' (
    $nsRepSet.state -eq 'running' -and [int]$nsRepSet.runnerPid -eq $nsSeamPid -and $nsRepUnset.state -eq 'failed' -and $nsRepUnset.result.reason -like 'interrupted*') "$($nsRepSet.state) / $($nsRepUnset.state)"
$null = Remove-ChatqJob $nsRepUnset 'test'

# The parent check in Invoke-ChatqProcess's $check, only ever in a child:
# its Stop-Process takes whichever process has the seam set. Each child
# runs a 7 s command; one whose parent test says alive sees it to the end,
# one whose test says dead ends itself at the first 5 s check, leaving
# the command to finish on its own. Killed, not failed: Stop-Process's exit
# code is -1 on Windows and 137 (SIGKILL) elsewhere.
$nsKid = Join-Path $sb 'native-step-parent.ps1'
$nsKidOut = Join-Path $sb 'native-step-parent'
$nsPs = (Get-Process -Id $PID).Path
[System.IO.File]::WriteAllText($nsKid, @"
param([string]`$Say)
`$ErrorActionPreference = 'Stop'
. '$(Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')'
`$script:ChatqStepParent = if (`$Say -eq 'alive') { { `$true } } else { { `$false } }
`$r = Invoke-ChatqProcess -Exe '$nsPs' -ArgList @('-NoProfile', '-NonInteractive', '-Command', 'Start-Sleep -Seconds 7')
[System.IO.File]::WriteAllText('$nsKidOut.' + `$Say, "returned `$(`$r.ExitCode)")
"@, [System.Text.UTF8Encoding]::new($true))
$nsKids = @{}
foreach ($say in 'alive', 'dead') {
    Remove-Item -LiteralPath "$nsKidOut.$say" -Force -EA SilentlyContinue
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $nsPs
    $psi.Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$nsKid`" $say"
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $nsKids[$say] = [System.Diagnostics.Process]::Start($psi)
}
foreach ($say in 'alive', 'dead') { $null = $nsKids[$say].WaitForExit(90000) }
$nsAlive = Read-TestFile "$nsKidOut.alive"
$nsDead = Read-TestFile "$nsKidOut.dead"
Check 'a step whose parent is gone ends itself at the next check of a run; one whose parent lives runs it to the end' (
    $nsKids['alive'].HasExited -and $nsAlive -eq 'returned 0' -and $nsKids['dead'].HasExited -and $null -eq $nsDead -and $nsKids['dead'].ExitCode -in -1, 137) "alive: '$nsAlive' / dead: '$nsDead' exit $(if ($nsKids['dead'].HasExited) { $nsKids['dead'].ExitCode })"
Remove-Item -LiteralPath $nsKid, "$nsKidOut.alive", "$nsKidOut.dead" -Force -EA SilentlyContinue

# --- the audit: what a step reaches (native/SPEC.md 3.6) --------------------
# Every function an op reaches from its entry, by the commands it calls and
# the ${function:...} it names, over the parts a step loads (the watcher's:
# all but the overlay's three). Not by a function's name in a string: that is
# a command line another process runs, as Get-ChatqWatcherLaunch names
# Invoke-ChatqWatchLoop. In them, each $script: variable, each $W.<key> (in a
# function with a $W parameter: the watch state) and each $PID must be in
# exactly one class below. One in none fails, so a new one is looked at
# before a step carries it wrong. The carry rows are what carry.clixml holds.
$nsAuEntries = 'Repair-ChatqInterrupted', 'Update-ChatqBlock', 'Invoke-ChatqWatchAutoScan', 'Clear-ChatqStrayFiles', 'Send-ChatqUsageSoon',
'Send-ChatqHeldSummary', 'Test-ChatqAskLanded', 'Send-ChatqAlert', 'Save-ChatqJob', 'Invoke-ChatqReplyPoll', 'Write-ChatqBoard', 'Invoke-ChatqNativeStep'
$nsAuW = @{
    native = 'blocked', 'lastAllowed', 'probeFails', 'scannedAt', 'outage', 'authAlerted', 'current', 'next', 'handoff', 'listening', 'startedAt'
    carry  = 'CutCache'
}
$nsAuVars = @{
    shared     = 'ChatqReplyHandled', 'ChatqReplySeen', 'ChatqAskSent', 'ChatqReplyJunkLog', 'ChatqReplyPolledAt', 'ChatqReplyErrAt', 'ChatqReplyBadIdAt',
    'ChatqReplySavedAt', 'ChatqUsageSent', 'ChatqSummaryTriedAt', 'ChatqSoonTriedAt'
    # process-lifetime caches and throttles nothing native reads
    carry      = 'ChatqBoardCutCache', 'ChatqCliVersions', 'ChatqAskAliveCache', 'ChatqBoardCache', 'ChatqAutoCache', 'ChatAgentDoneCache',
    'ChatHostFilesSeen', 'ChatOverlayLogSeen', 'ChatqAskCache', 'ChatqAutoSaid', 'ChatqBoardBgCache', 'ChatqBoardRegCache',
    'ChatqPhoneMetaCache', 'ChatShellChildList', 'ChatqDownErrAt', 'ChatqPhoneWakeAt', 'ChatqAskTidiedAt', 'ChatqPhoneLimitedAt', 'ChatAgySums', 'ChatAgySumsAt'
    # reset by each call, built on first use, or read only by the tests (the
    # read counters); ChatqJobFile, which each Get-ChatqJobs fills as its jobs
    # are read; ChatGhostWatcher never starts under CHATQ_WATCHER; the
    # index's rows read again by its stamp, cheaper than carried;
    # ChatqConfigLockDepth/Handle, 0 and $null whenever no call is inside
    # Lock-ChatqConfig (every caller unlocks in a finally), so a fresh step
    # starts as a held one ends; ChatqNativeLockHeld the same, $false whenever
    # no call is inside Invoke-ChatqNativeLocked; ChatqLastPairVia, reset by
    # each Send-ChatqAlert; ChatqReplyKept*, the relay's cursor and rests: one
    # begun afresh fetches its messages again, and their nonces drop the repeats
    recomputed = 'ChatIndexCache', 'ChatIndexStamp', 'ChatqSendingSummary', 'ChatqLastAlertError', 'ChatqAlertReport', 'ChatqLastAlertAid', 'ChatqLastPairVia', 'ChatqConfigLockDepth', 'ChatqConfigLockHandle', 'ChatqNativeLockHeld', 'ChatqJobFile', 'ChatqReplyTextWhy', 'ChatqReplyKeptId', 'ChatqReplyKeptRest', 'ChatqReplyKeptErrAt', 'ChatqAskDateKind', 'ChatSayRx',
    'ChatSessionRx', 'ChatGhostWatcher', 'ChatOverlayBytesRead', 'ChatOverlayRecentReads', 'ChatOverlayRecentLists', 'ChatqCutOffReads',
    # an index exe that refused: a fresh step asks it once again
    'ChatIndexExeRefused'
    # what the tests (and native-step.ps1's seams file) set; the last five
    # are the step's own, from In and the command line
    seam       = 'ChatCloseRequestSeam', 'ChatCodeExesSeam','ChatCodeProfilesSeam', 'ChatCodeSeam', 'ChatGraceSleepSeam', 'ChatHandoverAckSeconds', 'ChatHandoverOff', 'ChatHandoverPollMs', 'ChatIndexExeSeconds', 'ChatNoGhostWatch', 'ChatOverlayFolderSeam',
    'ChatOverlayNetDriveSeam', 'ChatParentSeam', 'ChatProcessTableSeam', 'ChatRunStateSeam', 'ChatShellChildSeam', 'ChatStopSeam', 'ChatWindowTitlesSeam',
    'ChatqAliveSeam', 'ChatqAskAliveSeam', 'ChatCodexSidebarProcsSeam', 'ChatqClockSeam', 'ChatqDownSeam', 'ChatqExtHomeSeam', 'ChatqFooterSeam', 'ChatqHookTimeoutSec', 'ChatqIdleSeam',
    'ChatqJoinSeam', 'ChatqNtfySeam', 'ChatqNtfyMaxBytes', 'ChatqPermitExeSeam', 'ChatqPermitWaitSeconds', 'ChatqPushSeam', 'ChatqReplyPollSeam', 'ChatqReplyServer', 'ChatqSpawn', 'ChatqStatusUrl',
    'ChatqToastSeam', 'ChatqCharacterViewSeam', 'ChatqAskCliSeam', 'ChatqGitBashSeam', 'ChatqWatcherPid', 'ChatqWatcherStartedAt', 'ChatqRunnerPid', 'ChatqStepParent', 'ChatqAlertJob'
    # paths, regexes, tables and numbers set at load; ChatqForeground too,
    # since only the loop sets it and a step is never in the foreground
    constant   = 'ChatArchiveDir', 'ChatCodexTurnStaleHours', 'ChatOverlayCmdPath', 'ChatBackgroundWords', 'ChatClaudeHome', 'ChatCloseAckDir', 'ChatCloseAckPollMs', 'ChatCloseAckSeconds', 'ChatCloseRequestPath','ChatCodeWindowsCode', 'ChatCodexHome', 'ChatCopilotCliHome', 'ChatConsoleStatePath', 'ChatEffortLevels', 'ChatGeminiHome', 'ChatAgyHome', 'ChatAgyStores', 'ChatAgyCleanSeconds',
    'ChatHandoverLeaveSeconds', 'ChatIdleEndedPath', 'ChatIdleSeconds', 'ChatIndexFormat', 'ChatIndexPath', 'ChatIndexRead',
    'ChatIndexSep', 'ChatIsMac', 'ChatListSpan', 'ChatOpenPath', 'ChatOverlayFolderTtlSeconds', 'ChatOverlayOpenTabsDir', 'ChatOverlayPath',
    'ChatOverlayPendingText', 'ChatOverlayScanBudget', 'ChatOverlaySliceMs', 'ChatProcSnapCode', 'ChatProcTableCode', 'ChatProviders', 'ChatqAlertMark',
    'ChatqAskCaps', 'ChatqAskDir', 'ChatqAskMarketName', 'ChatqAskPluginName', 'ChatqAuthRx', 'ChatqAutoDir', 'ChatqAutoHoldMinutes', 'ChatqAutoLateMinutes', 'ChatqAutoLockPath', 'ChatqAutoMarkerDays',
    'ChatqAutoMaxAgeHours', 'ChatqAutoMaxResetHours', 'ChatqAutoPath', 'ChatqAutoStreakCap', 'ChatqBoardPath', 'ChatqClaudeMin', 'ChatqCodexAppServerMin',
    'ChatqCodexLimitRx', 'ChatqCodexOverloadRx', 'ChatqCodexWriterRx', 'ChatqCodexSandboxes', 'ChatqComposeActs', 'ChatqComposeLimits', 'ChatqComposeQuiet', 'ChatqConfigLockPath', 'ChatqConfigPath', 'ChatqContinueText',
    'ChatqData', 'ChatqDot', 'ChatqDownAttachMax', 'ChatqDownInline', 'ChatqEllipsis', 'ChatqEnvDrop', 'ChatqForeground', 'ChatqHeldLockPath', 'ChatqHeldPath',
    'ChatqHeldTitlesPath', 'ChatqHookDenyRx', 'ChatqImageExt', 'ChatqIsWindows', 'ChatqJoinIcon', 'ChatqKeepMode', 'ChatqLimitRx', 'ChatqLockPath', 'ChatqLogDir',
    'ChatqModeLadder', 'ChatqNativeTarget', 'ChatqNetworkRx', 'ChatqOverloadRx', 'ChatqPermitDefaultTools', 'ChatqPermitDir', 'ChatqPermitFailPath', 'ChatqPermitLive', 'ChatqPermitLiveDir',
    'ChatqPermitMin', 'ChatqPermitModes', 'ChatqPermitTool', 'ChatqPidPath', 'ChatqQueueDir', 'ChatqReplyActAge', 'ChatqReplyActAgeDefault',
    'ChatqReplyLockPath', 'ChatqReplyPage', 'ChatqReplyPath', 'ChatqRunEnv', 'ChatqRunSettingsDir', 'ChatqRunTimeoutSec', 'ChatqSafeSandboxes', 'ChatqSayKo', 'ChatqScriptPath',
    'ChatqSeqLockPath', 'ChatqShellWaitMinutes', 'ChatqSpareRecheck','ChatqStatePath', 'ChatqStatusComponent', 'ChatqStatusWords', 'ChatqStopPath', 'ChatqStrayHours', 'ChatqTunnelNameRx', 'ChatqUsageAlertLockPath',
    'ChatqUsageAlertPath', 'ChatqWakePath', 'ChatqWideLimits', 'ChatqWorktreesPath','ChatReloadPath', 'ChatRoot', 'ChatRunAckDir', 'ChatRunStatePath', 'ChatRunStatesDir', 'ChatRunStateKeepHours', 'ChatSdkEntrypoints',
    'ChatSessionScanBudget', 'ChatShellChildTtlSeconds', 'ChatShowHoldSeconds', 'ChatSignalCarryMax', 'ChatSignalCarrySeconds', 'ChatSignalLockPath',
    'ChatTombPath', 'ChatVersion', 'ChatqStepFields', 'ChatqStepCaches', 'ChatqStepCarry', 'ChatqCheckpointDir', 'ChatqCheckpointMark', 'ChatqCheckpointNoteMax', 'ChatqCheckpointLookSeconds'
}
# by the function a $PID is in: chatqd's identity, through the seams, or the
# step's own process (the PowerShell to launch with; the parent check's end)
$nsAuPid = @{
    watcher = 'Save-ChatqWatchState', 'Get-ChatqRunnerPid'
    own     = 'Invoke-ChatqAlertCommand', 'Get-ChatqPermitLaunch', 'Get-ChatqOutboxLaunch', 'Get-ChatqAskHookPsLine', 'Get-ChatqWatcherLaunch',
    'Get-ChatOverlayLaunch', 'Receive-ChatOverlayCommands', 'Invoke-ChatOverlayCycle', 'Start-ChatqAskHook', 'Invoke-ChatqProcess', 'Invoke-ChatqNativeStep'
}
$nsAuBad = @()
$nsAuOf = @{}
foreach ($t in @{ W = $nsAuW; Var = $nsAuVars; Pid = $nsAuPid }.GetEnumerator()) {
    $nsAuOf[$t.Key] = @{}
    foreach ($c in $t.Value.GetEnumerator()) {
        foreach ($n in $c.Value) { if ($nsAuOf[$t.Key].ContainsKey($n)) { $nsAuBad += "$n in two classes" }; $nsAuOf[$t.Key][$n] = $c.Key }
    }
}
$nsAuP = [System.Management.Automation.Language.Parser]
$nsAuRoot = $nsAuP::ParseFile((Join-Path $root 'Chat-Session-Agent-Mk5.ps1'), [ref]$null, [ref]$null)
$nsAuFn = @{}
foreach ($p in @($nsAuRoot.Find({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -eq '$chatParts' }, $true).Right.FindAll(
            { param($n) $n -is [System.Management.Automation.Language.StringConstantExpressionAst] }, $true) | ForEach-Object { $_.Value } | Where-Object { $_ -ne 'overlay-mac' })) {
    foreach ($f in $nsAuP::ParseFile((Join-Path $root "src\$p.ps1"), [ref]$null, [ref]$null).FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) {
        if (-not $nsAuFn.ContainsKey($f.Name)) { $nsAuFn[$f.Name] = $f }
    }
}
$nsAuSeen = @{}; $nsAuFound = @{ W = @{}; Var = @{}; Pid = @{} }
$nsAuTodo = [System.Collections.Generic.Queue[string]]::new()
foreach ($e in $nsAuEntries) { if (-not $nsAuFn.ContainsKey($e)) { $nsAuBad += "no entry $e" }; $nsAuTodo.Enqueue($e) }
while ($nsAuTodo.Count) {
    $n = $nsAuTodo.Dequeue()
    if ($nsAuSeen.ContainsKey($n) -or -not $nsAuFn.ContainsKey($n)) { continue }
    $nsAuSeen[$n] = 1
    $f = $nsAuFn[$n]
    foreach ($c in $f.FindAll({ param($x) $x -is [System.Management.Automation.Language.CommandAst] }, $true)) { $t = $c.GetCommandName(); if ($t) { $nsAuTodo.Enqueue($t) } }
    foreach ($v in $f.FindAll({ param($x) $x -is [System.Management.Automation.Language.VariableExpressionAst] }, $true)) {
        $up = $v.VariablePath.UserPath
        if ($up -like 'function:*') { $nsAuTodo.Enqueue($up.Substring(9)) }
        elseif ($up -like 'script:*') { $nsAuFound.Var[$up.Substring(7)] = $n }
        elseif ($up -eq 'PID') { $nsAuFound.Pid[$n] = '$PID' }
    }
    if (-not @($f.FindAll({ param($x) $x -is [System.Management.Automation.Language.ParameterAst] -and $x.Name.VariablePath.UserPath -eq 'W' }, $true)).Count) { continue }
    # $W.key, $W['key'] and $W.ContainsKey('key'); anything else on $W (a
    # computed key, another method) is listed as written, so it fails
    foreach ($x in $f.FindAll({ param($x) ($x -is [System.Management.Automation.Language.MemberExpressionAst] -and $x.Expression -is [System.Management.Automation.Language.VariableExpressionAst] -and
                    $x.Expression.VariablePath.UserPath -eq 'W') -or ($x -is [System.Management.Automation.Language.IndexExpressionAst] -and $x.Target -is [System.Management.Automation.Language.VariableExpressionAst] -and
                    $x.Target.VariablePath.UserPath -eq 'W') }, $true)) {
        $k = if ($x -is [System.Management.Automation.Language.IndexExpressionAst]) { $x.Index }
        elseif ($x -isnot [System.Management.Automation.Language.InvokeMemberExpressionAst]) { $x.Member }
        elseif ($x.Member.Extent.Text -eq 'ContainsKey' -and @($x.Arguments).Count -eq 1) { $x.Arguments[0] }
        $nsAuFound.W[$(if ($k -is [System.Management.Automation.Language.StringConstantExpressionAst]) { $k.Value } else { $x.Extent.Text })] = $n
    }
}
foreach ($t in 'W', 'Var', 'Pid') {
    foreach ($kv in $nsAuFound[$t].GetEnumerator()) { if (-not $nsAuOf[$t].ContainsKey($kv.Key)) { $nsAuBad += "$t $($kv.Key) ($($kv.Value))" } }
}
# what step 4's carry.clixml holds: the carry rows
$nsAuCarry = @($nsAuVars.carry)
Check 'the audit: every $script: variable, $W key and $PID a step''s ops reach is in exactly one class - native W, shared, carry, recomputed, seam or constant; chatqd''s identity or the step''s own' (
    -not $nsAuBad -and $nsAuSeen.ContainsKey('Invoke-ChatqPermitReply') -and $nsAuFound.Var.Count -ge 100) "$($nsAuSeen.Count) functions, $($nsAuFound.Var.Count) variables / $($nsAuBad -join '; ')"

# --- the parent-name audit (native/SPEC.md 5.6) ------------------------------
# chatqd is the parent of a probe's CLI from M4 (of a run's from M5), where a
# PowerShell was. Nothing may test a process by its name or walk a parent
# chain without being looked at first. Every function (or, at script level,
# the variable assigned) in src\ that does one of these is listed, with the
# class that says why it is safe:
#   .ProcessName        a member read (Get-Process's, or a table's entry's)
#   Get-Process -Name   a process looked up by name
#   a process name      a literal made to be matched against a name: Code or
#                       Code - Insiders, powershell or pwsh, claude or node,
#                       explorer, sihost
#   ParentProcessId     a parent's pid read (the CIM class's, the snapshot's)
#   calls Get-ChatProcessTable / Get-ChatParentProcess
#                       a reader of the process table or of a chat's parent
# One not listed fails, so a new name-keyed test cannot slip past the chatqd
# parent; one listed and gone fails too, so the list stays what the code is.
$nsPnScan = {
    param([string[]]$Files)
    $found = @{}
    $nameRx = 'Code\( - Insiders\)\?|\(powershell\|pwsh\)|\(claude\|node\)|^(explorer|sihost)$'
    foreach ($file in $Files) {
        $ast = [System.Management.Automation.Language.Parser]::ParseFile($file, [ref]$null, [ref]$null)
        foreach ($n in $ast.FindAll({ param($x) $x -is [System.Management.Automation.Language.MemberExpressionAst] -or $x -is [System.Management.Automation.Language.CommandAst] -or
                    $x -is [System.Management.Automation.Language.StringConstantExpressionAst] }, $true)) {
            $m = $null
            if ($n -is [System.Management.Automation.Language.MemberExpressionAst]) {
                if ($n.Member -is [System.Management.Automation.Language.StringConstantExpressionAst]) {
                    if ($n.Member.Value -eq 'ProcessName') { $m = '.ProcessName' } elseif ($n.Member.Value -eq 'ParentProcessId') { $m = 'ParentProcessId' }
                }
            }
            elseif ($n -is [System.Management.Automation.Language.CommandAst]) {
                $c = $n.GetCommandName()
                if ($c -eq 'Get-Process' -and @($n.CommandElements | Where-Object { $_ -is [System.Management.Automation.Language.CommandParameterAst] -and 'Name' -like "$($_.ParameterName)*" }).Count) { $m = 'Get-Process -Name' }
                elseif ($c -in 'Get-ChatProcessTable', 'Get-ChatParentProcess') { $m = "calls $c" }
            }
            elseif ($n.Value -match $nameRx) { $m = 'a process name' }
            elseif ($n.Value -match 'ParentProcessI[dD]') { $m = 'ParentProcessId' }
            if (-not $m) { continue }
            # the function it is in; at script level, the variable it is assigned to
            $o = $n.Parent; $owner = $null; $asg = $null
            while ($o) {
                if ($o -is [System.Management.Automation.Language.FunctionDefinitionAst]) { $owner = $o.Name; break }
                if (-not $asg -and $o -is [System.Management.Automation.Language.AssignmentStatementAst] -and $o.Left -is [System.Management.Automation.Language.VariableExpressionAst]) { $asg = '$' + $o.Left.VariablePath.UserPath }
                $o = $o.Parent
            }
            if (-not $owner) { $owner = $asg }
            $found["$(Split-Path -Leaf $file): $owner $m"] = $true
        }
    }
    $found
}
$nsPnWant = [ordered]@{
    # walk up from a chat's claude to its VS Code window or Explorer, by the
    # parents' names; a chatqd link is one more parent in them, answered as a
    # powershell one is (the fake chains below)
    chain   = 'live-chats.ps1: Get-ChatParentProcess .ProcessName', 'live-chats.ps1: Get-ChatParentProcess ParentProcessId', 'live-chats.ps1: Test-ChatVsCodeOwned a process name',
    'live-chats.ps1: Stop-ChatIdleProcess calls Get-ChatParentProcess', 'watcher.ps1: Invoke-ChatqHandover calls Get-ChatParentProcess',
    'overlay-data.ps1: Get-ChatProcessTable ParentProcessId', 'overlay-data.ps1: $script:ChatProcSnapCode ParentProcessId', 'overlay-data.ps1: $script:ChatProcTableCode ParentProcessId',
    'overlay-data.ps1: Get-ChatOverlayProcessChain a process name', 'overlay-data.ps1: Get-ChatOverlayProcessChain calls Get-ChatProcessTable', 'overlay-step.ps1: $stepTable ParentProcessId',
    'host-work.ps1: Get-ChatEntryHost a process name', 'host-work.ps1: Get-ChatEntryHost calls Get-ChatProcessTable', 'host-work.ps1: Get-ChatHostWork calls Get-ChatProcessTable',
    'host-work.ps1: Get-ChatIdleEndedHosts calls Get-ChatProcessTable'
    # a codex app-server under Code: the VS Code Codex sidebar (no chatqd above it)
    sidebar = 'codex-appserver.ps1: Test-ChatCodexSidebar calls Get-ChatProcessTable'
    # is this process a chat's claude or copilot (or its node): the process itself
    cli     = 'watcher.ps1: Test-ChatqClaudeProcess .ProcessName', 'watcher.ps1: Test-ChatqClaudeProcess a process name', 'watcher.ps1: Test-ChatqCopilotCliOpen .ProcessName'
    # the question hook is a PowerShell of its own, not the watcher
    hook    = 'ask.ps1: Test-ChatqAskHookAlive .ProcessName', 'ask.ps1: Test-ChatqAskHookAlive a process name'
    # the Code processes themselves, by name, with no parent in it
    window  = 'chatrm.ps1: Remove-ChatSessionById Get-Process -Name', 'chatrm.ps1: Write-ChatGhostAdvice Get-Process -Name', 'live-chats.ps1: Get-ChatCodePids Get-Process -Name',
    'live-chats.ps1: Get-ChatRunningCodeExes Get-Process -Name', 'live-chats.ps1: Test-ChatWindowTitleOn a process name', 'overlay-data.ps1: Invoke-ChatOverlayCycle Get-Process -Name'
    # the watcher's or the overlay's own image, from the pid in its pid file: never an ancestor,
    # so a chatqd above a CLI changes nothing for them
    watcher = 'watcher.ps1: Test-ChatqNativeAlive .ProcessName', 'discoverability.ps1: Get-ChatDoctorChecks .ProcessName',
    'overlay.ps1: Test-ChatOverlayRustPanel .ProcessName'
    # no test at all: a sum by name, the sign-in's start
    other   = 'overlay-data.ps1: Get-ChatMemorySums .ProcessName', 'shell.ps1: Get-ChatShellSignInAt a process name'
}
$nsPnList = @{}
foreach ($c in $nsPnWant.GetEnumerator()) { foreach ($k in $c.Value) { $nsPnList[$k] = $c.Key } }
$nsPnGot = & $nsPnScan @(Get-ChildItem -LiteralPath (Join-Path $root 'src') -Filter '*.ps1' | ForEach-Object { $_.FullName })
$nsPnNew = @($nsPnGot.Keys | Where-Object { -not $nsPnList.ContainsKey($_) } | Sort-Object)
$nsPnGone = @($nsPnList.Keys | Where-Object { -not $nsPnGot.ContainsKey($_) } | Sort-Object)
Check 'the parent-name audit: every test of a process by its name, and every read of a parent, in src\ is listed with its class; one not listed, or listed and gone, fails' (
    -not $nsPnNew -and -not $nsPnGone -and $nsPnGot.Count -ge 20) "$($nsPnGot.Count) found; new: $($nsPnNew -join '; ') / gone: $($nsPnGone -join '; ')"

# the check itself: each way of testing a name or reading a parent, planted in
# a file, is found, and found as not listed
$nsPnPlant = Join-Path $sb 'native-step-planted.ps1'
[System.IO.File]::WriteAllText($nsPnPlant, @'
function Test-Planted { param($P) $P.ProcessName -eq 'chatqd' }
function Test-PlantedByName { Get-Process -Name 'tmux' -EA SilentlyContinue }
function Get-PlantedParent { param($Id) (Get-CimInstance Win32_Process -Filter "ProcessId = $Id").ParentProcessId }
function Test-PlantedShell { param($Name) $Name -match '^(powershell|pwsh)$' }
function Get-PlantedTable { Get-ChatProcessTable }
'@, [System.Text.UTF8Encoding]::new($true))
$nsPnPlanted = & $nsPnScan @($nsPnPlant)
Remove-Item -LiteralPath $nsPnPlant -Force -EA SilentlyContinue
$nsPnPlantWant = 'native-step-planted.ps1: Test-Planted .ProcessName', 'native-step-planted.ps1: Test-PlantedByName Get-Process -Name', 'native-step-planted.ps1: Get-PlantedParent ParentProcessId',
'native-step-planted.ps1: Test-PlantedShell a process name', 'native-step-planted.ps1: Get-PlantedTable calls Get-ChatProcessTable'
Check 'a name test, a Get-Process by name, a parent read, a shell-name pattern and a process-table read planted in a file are each found, and none is listed' (
    @($nsPnPlantWant | Where-Object { $nsPnPlanted.ContainsKey($_) -and -not $nsPnList.ContainsKey($_) }).Count -eq $nsPnPlantWant.Count -and $nsPnPlanted.Count -eq $nsPnPlantWant.Count) ($nsPnPlanted.Keys -join '; ')

# the chain tests against a fake chain with a chatqd link: the answers are those
# of the same chain with a powershell in its place, which is what a chatqd-run
# CLI has today (a PowerShell step under the watcher's PowerShell). Three
# chatqd starts: from a VS Code terminal's shell, from Explorer, and by an
# extension host.
$nsPcT0 = Get-Date '2026-09-27T08:00:00'
$nsPcSeamWas = $script:ChatProcessTableSeam
# the readers run over the chain, and the answers they give. -Extra is one
# more reader (a scriptblock of the link, the table and the claude's pid, giving
# lines): the real run has none; the planted run below has one that keys on
# powershell as the CLI's parent, and the compare must fail on it
$nsPcRun = {
    param([scriptblock]$Extra)
    $res = @{}
    foreach ($nsPcLink in 'powershell', 'chatqd') {
        $nsPcTable = @(
            foreach ($r in @(@(10, 1, 'explorer', 0), @(100, 10, 'Code', 1), @(200, 100, 'Code', 2), @(500, 100, 'pwsh', 3), @(900, 500, $nsPcLink, 4), @(901, 10, $nsPcLink, 4),
                    @(902, 200, $nsPcLink, 4), @(2001, 900, 'claude', 5), @(2002, 901, 'claude', 5), @(2003, 902, 'claude', 5))) {
                [pscustomobject]@{ ProcessId = [int]$r[0]; ParentProcessId = [int]$r[1]; Name = "$($r[2]).exe"; CreationDate = $nsPcT0.AddMinutes([int]$r[3]) }
            })
        $script:ChatProcessTableSeam = { $nsPcTable }.GetNewClosure()
        $ctx = @{ Chains = @{}; HostWork = @{ Hosts = @{} } }
        $procs = @{}
        $out = New-Object System.Collections.Generic.List[string]
        foreach ($id in 2001, 2002, 2003) {
            $e = [pscustomobject]@{ Pid = $id; ProcStart = ''; StartedAt = '' }
            $h = Get-ChatEntryHost $ctx $e $procs
            $out.Add("$id chain $(@(Get-ChatOverlayProcessChain $ctx $e $procs) -join '>') host $(if ($h) { $h.Pid } else { '-' })")
        }
        $t = $nsPcT0.AddMinutes(4); $c = $nsPcT0.AddMinutes(5)
        foreach ($ep in 'claude-vscode', '', 'sdk-cli') { $out.Add("owned '$ep' under link $(Test-ChatVsCodeOwned $ep $nsPcLink $t $c)") }
        $out.Add("owned by Code $(Test-ChatVsCodeOwned 'claude-vscode' 'Code' $t $c)")
        foreach ($pn in 'claude', 'node', $nsPcLink, 'pwsh') { $out.Add("claude process $pn $(Test-ChatqClaudeProcess ([pscustomobject]@{ ProcessName = $pn; StartTime = $c }) '')") }
        if ($Extra) { foreach ($id in 2001, 2002, 2003) { $out.Add((& $Extra $nsPcLink $nsPcTable $id)) } }
        $res[$nsPcLink] = $out.ToArray()
    }
    $res
}
$nsPcPlanted = {
    # a reader that takes a powershell parent for a terminal's CLI and any
    # other for a window's: right while a PowerShell runs the CLI, wrong once chatqd does
    param($Link, $Table, $Id)
    $up = @($Table | Where-Object { $_.ProcessId -eq $Id })[0].ParentProcessId
    $name = @($Table | Where-Object { $_.ProcessId -eq $up })[0].Name -replace '\.exe$'
    "$Id is $(if ($name -eq 'powershell') { 'a terminal''s' } else { 'a window''s' })"
}
$nsPcPlantedAns = $null
try {
    $nsPcAns = & $nsPcRun $null
    $nsPcPlantedAns = & $nsPcRun $nsPcPlanted
}
finally { $script:ChatProcessTableSeam = $nsPcSeamWas }
$nsPcWant = '2001 chain 2001>900>500>100 host 100', '2002 chain 2002>901 host -', '2003 chain 2003>902>200>100 host 200',
"owned 'claude-vscode' under link False", "owned '' under link False", "owned 'sdk-cli' under link False", 'owned by Code True',
'claude process claude True', 'claude process node True', 'claude process LINK False', 'claude process pwsh False'
foreach ($k in 'powershell', 'chatqd') { $nsPcAns[$k] = @($nsPcAns[$k] | ForEach-Object { $_ -replace "process $k ", 'process LINK ' }) }
Check 'a fake chain through a chatqd link: the chat''s chain, its extension host, who owns it and which process is a claude are the answers of the same chain through a powershell, and what they were before' (
    (($nsPcAns['powershell'] -join '|') -ceq ($nsPcWant -join '|')) -and (($nsPcAns['chatqd'] -join '|') -ceq ($nsPcWant -join '|'))) "ps: $($nsPcAns['powershell'] -join '|') / chatqd: $($nsPcAns['chatqd'] -join '|')"
# the compare itself: it must fail on a reader that keys on powershell as the
# CLI's parent, which answers differently per link, and pass the real readers
Check 'the chain compare fails on a planted reader that keys on powershell as the CLI''s parent, and not on the real readers' (
    (($nsPcPlantedAns['powershell'] -join '|') -cne ($nsPcPlantedAns['chatqd'] -join '|')) -and
    ($nsPcPlantedAns['powershell'] -contains "2001 is a terminal's") -and ($nsPcPlantedAns['chatqd'] -contains "2001 is a window's") -and
    (($nsPcAns['powershell'] -join '|') -ceq ($nsPcAns['chatqd'] -join '|'))) "planted ps: $($nsPcPlantedAns['powershell'] -join '|') / chatqd: $($nsPcPlantedAns['chatqd'] -join '|')"

# the hook exe's own two chains (native/SPEC.md 5.5.3), under a chat's claude: bash then
# `chatqd ask-hook` (the plugin's command, run by Git Bash), and `chatqd permit` straight
# from the claude (the MCP bridge). The claude's own chain, its host and which process is a claude are
# the answers of the same table with no hook at all; a hook child, bash or chatqd, is never a claude
$nsHkBase = @(@(10, 1, 'explorer', 0), @(100, 10, 'Code', 1), @(200, 100, 'Code', 2), @(500, 100, 'pwsh', 3), @(900, 500, 'chatqd', 4), @(2001, 900, 'claude', 5), @(2002, 200, 'claude', 5))
$nsHkKidsOf = { param($n) @(@(950, 2001, 'bash', 6), @(951, 950, $n, 7), @(952, 2002, $n, 6)) }; $nsHkKids = & $nsHkKidsOf 'chatqd'
$nsHkRun = {
    param($Rows, [scriptblock]$Reader, [string]$Link = 'chatqd')
    $table = @(foreach ($r in $Rows) { [pscustomobject]@{ ProcessId = [int]$r[0]; ParentProcessId = [int]$r[1]; Name = "$($r[2]).exe"; CreationDate = $nsPcT0.AddMinutes([int]$r[3]) } })
    $script:ChatProcessTableSeam = { $table }.GetNewClosure()
    $ctx = @{ Chains = @{}; HostWork = @{ Hosts = @{} } }
    $procs = @{}
    $out = New-Object System.Collections.Generic.List[string]
    foreach ($id in 2001, 2002) {
        $e = [pscustomobject]@{ Pid = $id; ProcStart = ''; StartedAt = '' }
        $h = Get-ChatEntryHost $ctx $e $procs
        $out.Add("$id chain $(@(Get-ChatOverlayProcessChain $ctx $e $procs) -join '>') host $(if ($h) { $h.Pid } else { '-' })")
    }
    foreach ($r in $Rows) { $out.Add("$($r[0]) claude $(Test-ChatqClaudeProcess ([pscustomobject]@{ ProcessName = [string]$r[2]; StartTime = $nsPcT0.AddMinutes(8) }) '')") }
    $out.Add("owned under link $Link $(Test-ChatVsCodeOwned 'claude-vscode' $Link $nsPcT0.AddMinutes(4) $nsPcT0.AddMinutes(5))")
    if ($Reader) { foreach ($r in $Rows) { $out.Add((& $Reader $table $r[0])) } }
    $out.ToArray()
}
# a reader that takes any child of a claude for the chat's own process: right of a table with no hook, wrong beside one
$nsHkPlanted = { param($Table, $Id) "$Id is $(if (@($Table | Where-Object { $_.ProcessId -eq $Id -and $_.ParentProcessId -in 2001, 2002 }).Count) { 'a chat''s' } else { 'a bystander''s' })" }
try {
    $nsHkWithout = & $nsHkRun $nsHkBase $null
    $nsHkWith = & $nsHkRun ($nsHkBase + $nsHkKids) $null
    $nsHkWithPs = & $nsHkRun (($nsHkBase | ForEach-Object { if ($_[2] -eq 'chatqd') { , @($_[0], $_[1], 'powershell', $_[3]) } else { , $_ } }) + (& $nsHkKidsOf 'powershell')) $null 'powershell'
    $nsHkPlantedWithout = & $nsHkRun $nsHkBase $nsHkPlanted
    $nsHkPlantedWith = & $nsHkRun ($nsHkBase + $nsHkKids) $nsHkPlanted
}
finally { $script:ChatProcessTableSeam = $nsPcSeamWas }
$nsHkSame = @($nsHkWith | Where-Object { $_ -notmatch '^(950|951|952) ' }) -join '|'
Check 'the hook exe''s fake chains, bash then chatqd ask-hook and chatqd permit under a claude: the claude''s chain, host and which process is a claude are those of the table with no hook, and neither the bash nor the chatqd is a claude' (
    $nsHkSame -ceq ($nsHkWithout -join '|') -and $nsHkWith -contains '950 claude False' -and $nsHkWith -contains '951 claude False' -and $nsHkWith -contains '952 claude False' -and $nsHkWith -contains '2001 claude True' -and
    (($nsHkWith -replace 'link chatqd', 'link LINK') -join '|') -ceq (($nsHkWithPs -replace 'link powershell', 'link LINK') -join '|')) "$($nsHkWith -join '|') / ps: $($nsHkWithPs -join '|')"
Check 'the hook chain compare fails on a planted reader that takes a claude''s child for the chat''s own process, and not on the real readers' (
    (($nsHkPlantedWith | Where-Object { $_ -match "^95\d is a chat's" }).Count -eq 2) -and (($nsHkPlantedWithout | Where-Object { $_ -match "^95\d" }).Count -eq 0) -and $nsHkSame -ceq ($nsHkWithout -join '|')) "$($nsHkPlantedWith -join '|')"

# --- the round trips: the carry and `w` (native/SPEC.md 3.6) ---------------
# Where $B is not $A all the way down: each value's type, an [ordered]'s key
# order and comparer, an array's element type, a List's argument, a date's
# Kind and ticks, every other value as itself
function Compare-NsSame($A, $B, [string]$At) {
    if ($null -eq $A -or $null -eq $B) { if (($null -eq $A) -ne ($null -eq $B)) { "$At null on one side" }; return }
    $t = $A.GetType()
    if ($t -ne $B.GetType()) { "$At $($t.FullName) came back $($B.GetType().FullName)"; return }
    if ($A -is [System.Collections.Specialized.OrderedDictionary]) {
        $f = $t.GetField('_comparer', [System.Reflection.BindingFlags]'NonPublic,Instance')
        if (-not [object]::Equals($f.GetValue($A), $f.GetValue($B))) { "$At comparer $($f.GetValue($B))" }
        if ((@($A.Keys) -join '|') -cne (@($B.Keys) -join '|')) { "$At keys $(@($B.Keys) -join '|')"; return }
        foreach ($k in @($A.Keys)) { Compare-NsSame $A[$k] $B[$k] "$At.$k" }
        return
    }
    if ($A -is [System.Collections.IDictionary]) {
        if ($A.Count -ne $B.Count) { "$At $($B.Count) keys"; return }
        foreach ($k in @($A.Keys)) { if (-not $B.Contains($k)) { "$At no $k" } else { Compare-NsSame $A[$k] $B[$k] "$At.$k" } }
        return
    }
    if ($A -is [System.Collections.IList]) {
        if ($A.Count -ne $B.Count) { "$At $($B.Count) items"; return }
        for ($i = 0; $i -lt $A.Count; $i++) { Compare-NsSame $A[$i] $B[$i] "$At[$i]" }
        return
    }
    if ($A -is [System.Management.Automation.PSCustomObject]) {
        $na = @($A.PSObject.Properties | ForEach-Object { $_.Name }); $nb = @($B.PSObject.Properties | ForEach-Object { $_.Name })
        if (($na -join '|') -cne ($nb -join '|')) { "$At properties $($nb -join '|')"; return }
        foreach ($n in $na) { Compare-NsSame $A.$n $B.$n "$At.$n" }
        return
    }
    if ($A -is [datetime]) { if ($A.Kind -ne $B.Kind -or $A.Ticks -ne $B.Ticks) { "$At $($B.Kind) $($B.ToString('o'))" }; return }
    if ($A -cne $B) { "$At '$B'" }
}

# Each carry row, and $W.CutCache, in a sample of the shape its writers
# leave, through carry.clixml and back over a value of another type: the
# same all the way down - Import-Clixml alone would give a List or an array
# back an ArrayList, and an [ordered] a Hashtable on 5.1, its order lost
# (some not made until first used: those are gone again after)
$nsCaVarsWas = @{}
# each value, not its variable: Set-Variable changes the variable in place
foreach ($n in $nsAuCarry) { $v = Get-Variable -Name $n -Scope Script -EA SilentlyContinue; if ($v) { $nsCaVarsWas[$n] = @{ Value = $v.Value } } }
$nsCaNow = Get-Date
$nsCaOrd = New-Object System.Collections.Specialized.OrderedDictionary ([StringComparer]::Ordinal)
$nsCaOrd['Which one?'] = 'B'; $nsCaOrd['which one?'] = 'a'
$nsCaSample = @{
    ChatqBoardCutCache  = @{ 'C:\chats\a.jsonl' = @{ Sig = '120|638000'; Cut = $true } }
    ChatqCliVersions    = @{ 'C:\bin\claude.exe' = '2.1.4'; 'C:\bin\codex.exe' = $null }
    ChatqAskAliveCache  = @{ 'pid|42' = $true; 'pid|43' = $false }
    ChatqBoardCache     = @{ At = $nsCaNow; Body = 'the board'; Scan = @([pscustomobject]@{ Id = 'a'; At = $nsCaNow; Lines = @() }); ScanAt = $nsCaNow.AddSeconds(-5) }
    ChatqAutoCache      = @{ Sig = 'x|1'; Value = [pscustomobject]@{ Enabled = $true; Hold = 30 } }
    ChatAgentDoneCache  = @{ 'a.jsonl|99' = $true }
    ChatHostFilesSeen   = @{ 'C:\work' = @{ 'one.txt' = [int64]1200; 'two.txt' = @{ Len = [int64]3; At = $nsCaNow } } }
    ChatOverlayLogSeen  = @{ 'a' = $nsCaNow }
    ChatqAskCache       = @{ 'C:\ask\r1.json' = @{ Len = [int64]88; Mtime = [int64]638000000000000001; Result = [pscustomobject]@{ Rid = 'r1'; Answers = $nsCaOrd } } }
    ChatqAutoSaid       = @{ 'job|1' = $true }
    ChatqBoardBgCache   = @{ 'C:\chats\b.jsonl' = @{ Path = 'C:\chats\b.jsonl'; Offset = [int64]512; Open = [ordered]@{ t1 = @{ Id = 't1'; At = $nsCaNow; Name = 'Bash' } }; Done = 2 } }
    ChatqBoardRegCache  = @{ 'b' = [pscustomobject]@{ Title = 'a chat'; At = $nsCaNow } }
    ChatqPhoneMetaCache = @{ 'b|3' = [pscustomobject]@{ Model = 'opus'; Tokens = 1200 } }
    ChatShellChildList  = @{ At = $nsCaNow; Rows = [string[]]@('1|2|pwsh', '3|1|node') }
    ChatqDownErrAt      = $nsCaNow.AddMinutes(-1)
    ChatqPhoneWakeAt    = $null
    ChatqAskTidiedAt    = $nsCaNow.ToUniversalTime()
}
$nsCaW = New-ChatqWatchState
$nsCaCut = @{ 'C:\chats\c.jsonl' = @{ Sig = '1|2'; Row = [pscustomobject]@{ Id = 'c'; Cut = 3 } } }
$nsCaBack = @{}
try {
    foreach ($n in $nsAuCarry) { Set-Variable -Name $n -Scope Script -Value $nsCaSample[$n] }
    $nsCaW.CutCache = $nsCaCut
    Export-ChatqStepCarry $nsCaW
    foreach ($n in $nsAuCarry) { Set-Variable -Name $n -Scope Script -Value 'not carried' }
    $nsCaW.CutCache = 'not carried'
    Import-ChatqStepCarry $nsCaW
    foreach ($n in $nsAuCarry) { $nsCaBack[$n] = (Get-Variable -Name $n -Scope Script).Value }
}
finally {
    foreach ($n in $nsAuCarry) {
        if ($nsCaVarsWas[$n]) { Set-Variable -Name $n -Scope Script -Value $nsCaVarsWas[$n].Value } else { Remove-Variable -Name $n -Scope Script -EA SilentlyContinue }
    }
    Remove-Item -LiteralPath (Get-ChatqNativeFile 'carry.clixml') -Force -EA SilentlyContinue
}
$nsCaBad = @(foreach ($n in $nsAuCarry) { Compare-NsSame $nsCaSample[$n] $nsCaBack[$n] $n }) + @(Compare-NsSame $nsCaCut $nsCaW.CutCache 'CutCache')
$nsCaRows = (@($script:ChatqStepCarry | Sort-Object) -join ',') -eq (@($nsAuCarry | Sort-Object) -join ',')
Check 'the carry: the audit''s carry rows are what carry.clixml holds, and each, with $W.CutCache, comes back its own type all the way down - a List[datetime], an array''s element type, a hashtable or an object, an [ordered] in its order' (
    $nsCaRows -and -not $nsCaBad) "rows the same $nsCaRows / $($nsCaBad -join '; ')"

# `w` through JSON and back, as chatqd carries it: entries of both types, a
# map's empty key, a question's answers in their order and by case, a
# stamp-shaped string still a string, a date Kind Local again
$nsWcWas = @{}
foreach ($n in $script:ChatqStepCaches.Keys) { $nsWcWas[$n] = (Get-Variable -Name $n -Scope Script).Value }
$nsWcNow = Get-Date
$nsWcAns = New-Object System.Collections.Specialized.OrderedDictionary ([StringComparer]::Ordinal)
$nsWcAns['Second?'] = 'no'; $nsWcAns['First?'] = 'yes'; $nsWcAns['first?'] = 'maybe'
$nsWcW = New-ChatqWatchState
$nsWcW.blocked = @{ 'claude' = [pscustomobject]@{ Until = $nsWcNow.AddHours(2); Type = 'limit'; Source = 'job'; At = $nsWcNow } }
$nsWcW.outage = @{ 'codex' = @{ Since = $nsWcNow; Attempts = 3; Status = 'major'; Alerted = $true; Reminded = $false; LastProbe = $nsWcNow; NextCheck = $null; AutoJob = $null } }
$nsWcW.lastAllowed = @{ '' = $nsWcNow; 'A' = $nsWcNow.AddSeconds(-1) }
$nsWcW.probeFails = @{ 'claude' = 2 }
$nsWcW.scannedAt = @{}
$nsWcW.authAlerted = @{ 'codex' = $true }
$nsWcW.current = 'job-1'
$nsWcW.next = $null
$nsWcW.startedAt = $nsWcNow.ToString('o')
$nsWcW.handoff = $false
$nsWcW.listening = $true
$nsWcCaches = @{
    ChatqReplyHandled = @{ 'm1' = $true; '2026-10-18T03:00:00.0000000Z' = $true }; ChatqReplySeen = @{}; ChatqUsageSent = @{ 'five|1' = $true }
    ChatqAskSent = @{ 'r1' = @{ Rid = 'r1'; At = $nsWcNow; ToolUseId = 't1'; Answers = $nsWcAns; Transcript = 'C:\a.jsonl'; SessionId = 's1'; Title = 'a chat' }
        # a named field holding another scalar than its kind travels as it is
        'r2' = @{ Rid = 'r2'; At = $nsWcNow; Answers = 'not a map' }
    }
    ChatqReplyJunkLog = @{ 'x' = [pscustomobject]@{ At = $nsWcNow; Count = 4 } }
    ChatqReplyPolledAt = $nsWcNow; ChatqReplyErrAt = $null; ChatqReplyBadIdAt = $null; ChatqReplySavedAt = $nsWcNow.AddMinutes(-9); ChatqSummaryTriedAt = $null; ChatqSoonTriedAt = $nsWcNow.AddMinutes(-1)
}
$nsWcErr = $null
try {
    foreach ($n in $script:ChatqStepCaches.Keys) { Set-Variable -Name $n -Scope Script -Value $nsWcCaches[$n] }
    $nsWcBack = ConvertFrom-ChatqStepW ((ConvertTo-ChatqStepW $nsWcW) | ConvertTo-Json -Depth 12 | ConvertFrom-Json)
}
catch { $nsWcErr = "$_" }
finally { foreach ($n in $script:ChatqStepCaches.Keys) { Set-Variable -Name $n -Scope Script -Value $nsWcWas[$n] } }
$nsWcBad = if ($nsWcErr) { @($nsWcErr) } else {
    @(foreach ($k in 'blocked', 'outage', 'lastAllowed', 'probeFails', 'scannedAt', 'authAlerted', 'current', 'next', 'startedAt', 'handoff', 'listening') { Compare-NsSame $nsWcW[$k] $nsWcBack.W[$k] $k }) +
    @(foreach ($n in $script:ChatqStepCaches.Keys) { Compare-NsSame $nsWcCaches[$n] $nsWcBack.Caches[$n] $n })
}
Check '`w` through JSON and back: the watch state and the shared caches as they were - each entry''s type, the answers in order, keys by case, dates Kind Local, a stamp-shaped string text' (
    -not $nsWcBad) ($nsWcBad -join '; ')

# The step itself, in a child as chatqd starts it: a copy of the tool on
# its own data, the reply op (with no phone paired there, so nothing is
# acted on), then In of an op not known, run here
$nsSmRoot = Join-Path $sb 'native-step-smoke'
Remove-Item -LiteralPath $nsSmRoot -Recurse -Force -EA SilentlyContinue
$null = New-Item -ItemType Directory -Path (Join-Path $nsSmRoot 'data\native') -Force
Copy-Item -LiteralPath (Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1') -Destination $nsSmRoot -Force
Copy-Item -LiteralPath (Join-Path $sb 'tool\src') -Destination $nsSmRoot -Recurse -Force
$nsSmEmpty = [ordered]@{ blocked = @(); outage = @(); lastAllowed = @(); probeFails = @(); scannedAt = @(); authAlerted = @(); current = $null; next = $null; startedAt = $null
    handoff = $false; listening = $false; caches = [ordered]@{}
}
foreach ($n in $script:ChatqStepCaches.Keys) { $nsSmEmpty.caches[$n] = if ($script:ChatqStepCaches[$n] -eq 'date') { $null } else { , @() } }
$nsSmStart = (Get-Process -Id $PID).StartTime.ToUniversalTime()
$nsSmIn = Join-Path $nsSmRoot 'data\native\step-1.in.json'
$nsSmOut = Join-Path $nsSmRoot 'data\native\step-1.out.json'
[System.IO.File]::WriteAllText($nsSmIn, ([ordered]@{ v = 1; op = 'reply'; watcherPid = $PID; startedAt = $nsSmStart.ToString('o'); alertJob = $null; w = $nsSmEmpty; args = [ordered]@{ text = ''; maxMessages = 10; quick = $false; timeoutSec = 8 } } | ConvertTo-Json -Depth 8), $utf8)
$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $nsPs
$psi.Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$(Join-Path $nsSmRoot 'src\native-step.ps1')`" -In `"$nsSmIn`" -Out `"$nsSmOut`" -Watcher $PID -WatcherStart $($nsSmStart.Ticks)"
$psi.UseShellExecute = $false
$psi.CreateNoWindow = $true
$psi.EnvironmentVariables['CHATQ_WATCHER'] = '1'
$nsSm = [System.Diagnostics.Process]::Start($psi)
$nsSmDone = $nsSm.WaitForExit(120000)
$nsSmR = Read-ChatqJson $nsSmOut
$nsSmW = try { $null = ConvertFrom-ChatqStepW $nsSmR.w; 'decodes' } catch { "$_" }
Check 'a helper step, run as chatqd runs one: the reply op on a copy of the tool, exit 0, Out ok with nothing acted on and a w that decodes' (
    $nsSmDone -and $nsSm.ExitCode -eq 0 -and $nsSmR.ok -eq $true -and $null -eq $nsSmR.error -and $nsSmR.result.acted -eq 0 -and $nsSmW -eq 'decodes') "exit $(if ($nsSmDone) { $nsSm.ExitCode }) / $(Read-TestFile $nsSmOut) / w $nsSmW"
[System.IO.File]::WriteAllText($nsSmIn, '{"v":1,"op":"nope","w":{},"args":{}}', $utf8)
Remove-Item -LiteralPath $nsSmOut -Force -EA SilentlyContinue
Invoke-ChatqNativeStep -In $nsSmIn -Out $nsSmOut
$nsSmR = Read-ChatqJson $nsSmOut
Check 'In naming an op not known: Out says bad step input, nothing run' ($nsSmR.ok -eq $false -and $nsSmR.error -eq 'bad step input' -and $null -eq $nsSmR.w) (Read-TestFile $nsSmOut)
# `block`, `auto` and `stray` are chatqd's own since M7 (docs/m7-spec.md 7):
# with a w that decodes (reply's In is accepted over the same one), a
# request for one is refused as an op not known, and no function is called
$nsGoneCalls = [System.Collections.Generic.List[string]]::new()
$nsGoneWas = @{}
foreach ($k in 'Update-ChatqBlock', 'Invoke-ChatqWatchAutoScan', 'Clear-ChatqStrayFiles', 'Find-ChatqExe', 'Write-ChatqBoard', 'Repair-ChatqInterrupted', 'Sync-ChatqAskHook', 'Invoke-ChatqReping', 'Test-ChatqAskLanded', 'Confirm-ChatqAllowed', 'Find-ChatqJob', 'Update-ChatqPermitRequests') { $nsGoneWas[$k] = (Get-Item "function:$k").ScriptBlock }
try {
    Set-Item function:Update-ChatqBlock { param($W, $Job, [switch]$Force) $nsGoneCalls.Add('block') }
    Set-Item function:Invoke-ChatqWatchAutoScan { param($W) $nsGoneCalls.Add('auto'); 0 }
    Set-Item function:Clear-ChatqStrayFiles { $nsGoneCalls.Add('stray'); @() }
    Set-Item function:Find-ChatqExe { param([string]$Provider) $nsGoneCalls.Add('run-exe'); $null }
    Set-Item function:Write-ChatqBoard { $nsGoneCalls.Add('board') }
    Set-Item function:Repair-ChatqInterrupted { $nsGoneCalls.Add('repair') }
    Set-Item function:Sync-ChatqAskHook { $nsGoneCalls.Add('hook'); $null }
    Set-Item function:Invoke-ChatqReping { $nsGoneCalls.Add('reping'); $null }
    Set-Item function:Test-ChatqAskLanded { param([switch]$Quick) $nsGoneCalls.Add('ask-landed') }
    Set-Item function:Confirm-ChatqAllowed { param($W, $Job) $nsGoneCalls.Add('gate'); $false }
    Set-Item function:Find-ChatqJob { param([string]$Id, [switch]$Exact) $nsGoneCalls.Add('job-write'); $null }
    Set-Item function:Update-ChatqPermitRequests { param($Job, $Run) $nsGoneCalls.Add('permit-tick'); $false }
    foreach ($nsGone in 'block', 'auto', 'stray', 'run-exe', 'board', 'repair', 'reping', 'ask-landed', 'gate', 'job-write', 'permit-tick') {
        [System.IO.File]::WriteAllText($nsSmIn, ([ordered]@{ v = 1; op = $nsGone; watcherPid = $PID; startedAt = $nsSmStart.ToString('o'); alertJob = $null; w = $nsSmEmpty; args = [ordered]@{ jobIds = @('x'); jobId = 'x'; set = [ordered]@{ deferUntil = $null } } } | ConvertTo-Json -Depth 8), $utf8)
        Remove-Item -LiteralPath $nsSmOut -Force -EA SilentlyContinue
        Invoke-ChatqNativeStep -In $nsSmIn -Out $nsSmOut
        $nsSmR = Read-ChatqJson $nsSmOut
        Check "In naming the op '$nsGone', native now, with a w that decodes: refused as an op not known, nothing run" (
            $nsSmR.ok -eq $false -and $nsSmR.error -eq 'bad step input' -and $null -eq $nsSmR.w -and $nsGoneCalls.Count -eq 0) "$(Read-TestFile $nsSmOut) / calls $($nsGoneCalls -join ',')"
    }
}
finally { foreach ($k in $nsGoneWas.Keys) { Set-Item "function:$k" $nsGoneWas[$k] } }
Remove-Item -LiteralPath $nsSmRoot -Recurse -Force -EA SilentlyContinue

# --- each op through Invoke-ChatqNativeStep (native/SPEC.md 3.6) -------------
# Where an Out's w is not the schema: the eleven keys and caches, each map a
# list of {k, v}, each entry tagged with its type, each date a UTC o string.
# A scalar is read as the step reads one: pwsh 7 makes a [datetime] of a stamp.
function Get-NsWBad($J) {
    $o = '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{7}Z$'
    $pairs = {
        param($L, [string]$Kind, [string]$At, $Fields)
        if ($L -isnot [array]) { "$At not a list"; return }
        foreach ($p in $L) {
            if ($p -isnot [System.Management.Automation.PSCustomObject] -or (@($p.PSObject.Properties | ForEach-Object { $_.Name }) -join ',') -cne 'k,v' -or
                (ConvertFrom-ChatqStepText $p.k) -isnot [string]) { "$At pair $($p | ConvertTo-Json -Compress -Depth 4)" }
            else { & $val $p.v $Kind "$At[$($p.k)]" $Fields }
        }
    }
    $val = {
        param($V, [string]$Kind, [string]$At, $Fields)
        if ($null -eq $V) { return }
        $s = ConvertFrom-ChatqStepText $V
        switch ($Kind) {
            'date' { if ($s -isnot [string] -or $s -notmatch $o) { "$At not a UTC o date: $s" } }
            'int' { if ($V -isnot [int] -and $V -isnot [long]) { "$At not an int: $V" } }
            'bool' { if ($V -isnot [bool]) { "$At not a bool: $V" } }
            'string' { if ($s -isnot [string]) { "$At not a string: $V" } }
            'answers' { & $pairs $V 'string' $At $null }
            'entry' {
                if ($V -isnot [System.Management.Automation.PSCustomObject] -or -not $V.PSObject.Properties['_type'] -or [string]$V._type -cnotin 'psobject', 'hashtable') { "$At no _type"; return }
                foreach ($p in $V.PSObject.Properties) {
                    if ($p.Name -cne '_type') { & $val $p.Value $(if ($Fields -and $Fields[$p.Name]) { $Fields[$p.Name] } else { 'scalar' }) "$At.$($p.Name)" $null }
                }
            }
            default { if ($V -is [System.Management.Automation.PSCustomObject] -or $V -is [array]) { "$At not a scalar" } }
        }
    }
    if ($J -isnot [System.Management.Automation.PSCustomObject]) { 'w not an object'; return }
    $keys = 'blocked', 'outage', 'lastAllowed', 'probeFails', 'scannedAt', 'authAlerted', 'current', 'next', 'startedAt', 'handoff', 'listening', 'caches'
    $names = @($J.PSObject.Properties | ForEach-Object { $_.Name })
    if ((@($names | Sort-Object) -join ',') -cne (@($keys | Sort-Object) -join ',')) { "w keys $($names -join ',')"; return }
    $f = $script:ChatqStepFields
    foreach ($k in 'blocked', 'outage') { & $pairs $J.$k 'entry' $k $f[$k] }
    foreach ($k in 'lastAllowed', 'scannedAt') { & $pairs $J.$k 'date' $k $null }
    & $pairs $J.probeFails 'int' 'probeFails' $null
    & $pairs $J.authAlerted 'bool' 'authAlerted' $null
    foreach ($k in 'current', 'next', 'startedAt') { & $val $J.$k 'string' $k $null }
    foreach ($k in 'handoff', 'listening') { if ($J.$k -isnot [bool]) { "$k not a bool: $($J.$k)" } }
    $c = $J.caches
    if ($c -isnot [System.Management.Automation.PSCustomObject]) { 'caches not an object'; return }
    $cn = @($c.PSObject.Properties | ForEach-Object { $_.Name })
    if ((@($cn | Sort-Object) -join ',') -cne (@($script:ChatqStepCaches.Keys | Sort-Object) -join ',')) { "caches $($cn -join ',')"; return }
    foreach ($n in $script:ChatqStepCaches.Keys) {
        if ($script:ChatqStepCaches[$n] -eq 'date') { & $val $c.$n 'date' $n $null } else { & $pairs $c.$n $script:ChatqStepCaches[$n] $n $f[$n] }
    }
}

# `w` as chatqd sends it: this W and these caches (the rest empty), encoded
# as a step encodes them, the caches here put back after
function ConvertTo-NsStepW($W, $Caches) {
    $was = @{}
    foreach ($n in $script:ChatqStepCaches.Keys) { $was[$n] = (Get-Variable -Name $n -Scope Script).Value }
    try {
        foreach ($n in $script:ChatqStepCaches.Keys) {
            Set-Variable -Name $n -Scope Script -Value $(if ($Caches.ContainsKey($n)) { $Caches[$n] } elseif ($script:ChatqStepCaches[$n] -eq 'date') { $null } else { @{} })
        }
        ConvertTo-ChatqStepW $W
    }
    finally { foreach ($n in $script:ChatqStepCaches.Keys) { Set-Variable -Name $n -Scope Script -Value $was[$n] } }
}
function Save-NsStepIn([string]$Path, [string]$Op, $WJ, $ArgsJ, $AlertJob) {
    $in = [ordered]@{ v = 1; op = $Op; watcherPid = $PID; startedAt = $WJ.startedAt; alertJob = $AlertJob; w = $WJ; args = $ArgsJ }
    [System.IO.File]::WriteAllText($Path, ($in | ConvertTo-Json -Depth 12), $utf8)
}

# One op run here, on In made of $script:nsOpWJ: the caches, the carry's
# variables and the step's seams put back after, carry.clixml gone again
$nsOpIn = Join-Path $sb 'native-step-op.in.json'
$nsOpOut = Join-Path $sb 'native-step-op.out.json'
function Invoke-NsOp([string]$Op, $ArgsJ, $AlertJob) {
    $keep = @{}
    foreach ($n in @($script:ChatqStepCaches.Keys) + @($script:ChatqStepCarry) + @('ChatqWatcherPid', 'ChatqWatcherStartedAt', 'ChatqRunnerPid', 'ChatqAlertJob')) {
        $v = Get-Variable -Name $n -Scope Script -EA SilentlyContinue
        $keep[$n] = if ($v) { @{ Value = $v.Value } } else { $null }
    }
    # a step is a process of its own: no Send now or rate limit toast of an
    # earlier section's
    $script:ChatqPhoneWakeAt = $null
    $script:ChatqPhoneLimitedAt = $null
    # a board an earlier step kept for a resend
    $script:ChatqBoardCache = 'kept'
    Save-NsStepIn $nsOpIn $Op $script:nsOpWJ $ArgsJ $AlertJob
    Remove-Item -LiteralPath $nsOpOut -Force -EA SilentlyContinue
    try { $null = Invoke-ChatqNativeStep -In $nsOpIn -Out $nsOpOut }
    finally {
        foreach ($n in $keep.Keys) { if ($keep[$n]) { Set-Variable -Name $n -Scope Script -Value $keep[$n].Value } else { Remove-Variable -Name $n -Scope Script -EA SilentlyContinue } }
        Remove-Item -LiteralPath (Get-ChatqNativeFile 'carry.clixml') -Force -EA SilentlyContinue
    }
    Read-ChatqJson $nsOpOut
}

# The reply op on one W and its caches, its entry function stubbed: the w out
# is the w in, but for what the stub changed, and the result holds the fields
# its row names.
$script:nsOpAt = (Get-Date).AddMinutes(-2)
$nsOpJob = New-TestJob 'plugin' 'an op''s job'
$nsOpLane = Get-ChatqLane $nsOpJob
$nsOpW = New-ChatqWatchState
$nsOpW.blocked[$nsOpLane] = [pscustomobject]@{ Until = $script:nsOpAt.AddHours(3); Type = 'five_hour'; Source = 'run'; At = $script:nsOpAt }
$nsOpW.outage['codex'] = @{ Since = $script:nsOpAt; Attempts = 2; Status = 'major'; Alerted = $true; LastProbe = $script:nsOpAt; NextCheck = $script:nsOpAt.AddMinutes(5); AutoJob = $null }
$nsOpW.lastAllowed["$nsOpLane|opus"] = $script:nsOpAt
$nsOpW.probeFails['codex'] = 3
$nsOpW.authAlerted['codex'] = $true
$nsOpW.startedAt = $script:nsOpAt.ToUniversalTime().ToString('o')
$script:nsOpWJ = ConvertTo-NsStepW $nsOpW @{
    ChatqAskSent       = @{ 'r1' = @{ Rid = 'r1'; At = $script:nsOpAt; ToolUseId = 't1'; Answers = $null; Transcript = $null; SessionId = 's1'; Title = 'a chat' } }
    ChatqUsageSent     = @{ 's|codex|1' = $true }
    ChatqReplyPolledAt = $script:nsOpAt
}
# the reply poll's stand-in takes one answer out of the caches, which the w out is to say
$nsOpTook = { param($d) $d.Caches.ChatqAskSent.Remove('r1') }
$nsOpWake = (Get-Date).AddSeconds(-90)
$nsOpWakeText = $nsOpWake.ToUniversalTime().ToString('o')
$nsOpLimitedText = (Get-Date).AddHours(-1).ToUniversalTime().ToString('o')
$nsOpCases = @(
    # chatqd's batch as -Text, or the step's own fetch; -Force either way
    @{ Op = 'reply'; Args = [ordered]@{ text = "{`"id`":`"m1`"}`n{`"id`":`"m2`"}"; maxMessages = 10; quick = $false; timeoutSec = 8 }
        Calls = "reply True|True|{`"id`":`"m1`"}`n{`"id`":`"m2`"}|10|False|8"; Result = 'acted=2'; Want = $nsOpTook }
    @{ Op = 'reply'; Name = 'reply, fetch'; Args = [ordered]@{ fetch = $true; maxMessages = 10; quick = $false; timeoutSec = 8 }; Calls = 'reply True|False||10|False|8'; Result = 'acted=2'; Want = $nsOpTook }
    # counts left out: the poll's own defaults (the stand-in's, copied), not 0
    @{ Op = 'reply'; Name = 'reply, no counts given'; Args = [ordered]@{ fetch = $true }; Calls = 'reply True|False||10|False|8'; Result = 'acted=2'; Want = $nsOpTook }
    # chatqd's last Send now holds back one the step takes, and goes back
    @{ Op = 'reply'; Name = 'reply, a wake chatqd sent'; Args = [ordered]@{ text = 'wake'; wakeAt = $nsOpWakeText }
        Calls = 'reply True|True|wake|10|False|8 / asked 1 min ago - the watcher is on it'; Result = "acted=2;wakeAt=$nsOpWakeText"; Want = $nsOpTook }
    # chatqd's rate limit toast of the day holds back the step's, and goes back
    @{ Op = 'reply'; Name = 'reply, a toast chatqd showed'; Args = [ordered]@{ text = 'limited'; limitedAt = $nsOpLimitedText }
        Calls = 'reply True|True|limited|10|False|8'; Result = "acted=2;limitedAt=$nsOpLimitedText"; Want = $nsOpTook }
    # chatqd queued from the phone since the last step: that board is not sent again
    @{ Op = 'reply'; Name = 'reply, a board kept'; Args = [ordered]@{ text = 'board' }; Calls = 'reply True|True|board|10|False|8 / board kept'; Result = 'acted=2'; Want = $nsOpTook }
    @{ Op = 'reply'; Name = 'reply, the board dropped'; Args = [ordered]@{ text = 'board'; dropBoard = $true }; Calls = 'reply True|True|board|10|False|8 / board '; Result = 'acted=2'; Want = $nsOpTook }
)
$nsFnWas = @{}
foreach ($k in 'Invoke-ChatqReplyPoll') { $nsFnWas[$k] = (Get-Item "function:$k").ScriptBlock }
$script:nsCalls = [System.Collections.Generic.List[string]]::new()
$nsOpBad = @()
try {
    Set-Item function:Invoke-ChatqReplyPoll {
        param([switch]$Force, [int]$TimeoutSec = 8, [int]$MinSeconds = 15, [int]$MaxMessages = 10, [switch]$Quick, [string]$Text)
        $script:nsCalls.Add("reply $Force|$($PSBoundParameters.ContainsKey('Text'))|$Text|$MaxMessages|$Quick|$TimeoutSec"); $script:ChatqAskSent.Remove('r1')
        if ($Text -ceq 'wake') { $script:nsCalls.Add((Invoke-ChatqReplyWake @{ event = 'usage'; usage = 'soon' })) }
        if ($Text -ceq 'board') { $script:nsCalls.Add("board $($script:ChatqBoardCache)") }
        if ($Text -ceq 'limited') {
            $toastWas = $script:ChatqToastSeam
            $script:ChatqToastSeam = { param($t, $x) $script:nsCalls.Add("toast $t") }
            try { Write-ChatqPhoneLimited 3 } finally { $script:ChatqToastSeam = $toastWas }
        }
        2
    }
    foreach ($c in $nsOpCases) {
        $name = if ($c.Name) { $c.Name } else { $c.Op }
        $script:nsCalls.Clear()
        $r = Invoke-NsOp $c.Op $c.Args $c.Alert
        if (-not $r -or $r.ok -ne $true -or $null -ne $r.error) { $nsOpBad += "${name}: $(Read-TestFile $nsOpOut)"; continue }
        $bad = @(Get-NsWBad $r.w)
        $want = ConvertFrom-ChatqStepW ($script:nsOpWJ | ConvertTo-Json -Depth 12 | ConvertFrom-Json)
        if ($c.Want) { & $c.Want $want }
        $got = try { ConvertFrom-ChatqStepW $r.w } catch { $bad += "w: $_"; $null }
        if ($got) {
            $bad += @(foreach ($k in 'blocked', 'outage', 'lastAllowed', 'probeFails', 'scannedAt', 'authAlerted', 'current', 'next', 'startedAt', 'handoff', 'listening') { Compare-NsSame $want.W[$k] $got.W[$k] $k })
            $bad += @(foreach ($n in $script:ChatqStepCaches.Keys) { Compare-NsSame $want.Caches[$n] $got.Caches[$n] $n })
        }
        $res = if ($r.result -is [System.Management.Automation.PSCustomObject]) { @($r.result.PSObject.Properties | ForEach-Object { "$($_.Name)=$(ConvertFrom-ChatqStepText $_.Value)" }) -join ';' } else { '(none)' }
        if ($res -cne $c.Result) { $bad += "result '$res'" }
        if (($script:nsCalls -join ' / ') -cne $c.Calls) { $bad += "calls '$($script:nsCalls -join ' / ')'" }
        if ($bad) { $nsOpBad += "${name}: $($bad -join '; ')" }
    }
}
finally { foreach ($k in $nsFnWas.Keys) { Set-Item "function:$k" $nsFnWas[$k] } }
$nsOpBad += @(Get-NsWBad ($script:nsOpWJ | ConvertTo-Json -Depth 12 | ConvertFrom-Json) | ForEach-Object { "In: $_" })
Check 'the reply op through Invoke-ChatqNativeStep: w in and out in the schema, the w in but for what the op changed, the result its row names' (
    -not $nsOpBad -and $null -eq $script:ChatqWatcherPid -and $null -eq $script:ChatqRunnerPid) ($nsOpBad -join ' || ')

# --- a real step, under the harness's seams ----------------------------------
# A child as chatqd starts one, on a copy of the tool with data of its own. The
# seams file's capture takes a toast and a push instead (src/native-step.ps1):
# nothing leaves the PC. (held, soon and alert are chatqd's own now; their
# records are the native sections'.)
$nsRpRoot = Join-Path $sb 'native-step-real'
$nsRpData = Join-Path $nsRpRoot 'data'
$nsRpCap = Join-Path $nsRpRoot 'capture'
Remove-Item -LiteralPath $nsRpRoot -Recurse -Force -EA SilentlyContinue
foreach ($d in (Join-Path $nsRpData 'native'), (Join-Path $nsRpData 'queue'), $nsRpCap) { $null = New-Item -ItemType Directory -Path $d -Force }
Copy-Item -LiteralPath (Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1') -Destination $nsRpRoot -Force
Copy-Item -LiteralPath (Join-Path $sb 'tool\src') -Destination $nsRpRoot -Recurse -Force
$nsRpSeams = Join-Path $nsRpRoot 'seams.json'
[System.IO.File]::WriteAllText($nsRpSeams, ([ordered]@{ capture = $nsRpCap; spawn = $true; idleSeconds = 99999; handoverOff = $true } | ConvertTo-Json), $utf8)
$nsRpW = New-ChatqWatchState
$nsRpW.startedAt = $nsSmStart.ToString('o')
$nsRpWJ = ConvertTo-NsStepW $nsRpW @{}
# one step in a child: its exit code, its Out, and what it captured
function Invoke-NsRealStep([string]$Root, [int]$N, [string]$Op, $ArgsJ, $AlertJob) {
    $in = Join-Path $Root "data\native\step-$N.in.json"
    $out = Join-Path $Root "data\native\step-$N.out.json"
    Save-NsStepIn $in $Op $nsRpWJ $ArgsJ $AlertJob
    $capWas = @(Get-ChildItem -LiteralPath $nsRpCap -File | ForEach-Object { $_.Name })
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $nsPs
    $psi.Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$(Join-Path $Root 'src\native-step.ps1')`" -In `"$in`" -Out `"$out`" -Watcher $PID -WatcherStart $($nsSmStart.Ticks) -Seams `"$nsRpSeams`""
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    # the watcher's parts, as chatqd's environment has them
    $psi.EnvironmentVariables['CHATQ_WATCHER'] = '1'
    $psi.EnvironmentVariables.Remove('CHATQ_ALLPARTS')
    $p = [System.Diagnostics.Process]::Start($psi)
    if (-not $p.WaitForExit(120000)) { $p.Kill(); $null = $p.WaitForExit(10000) }
    $new = @(Get-ChildItem -LiteralPath $nsRpCap -File | Where-Object { $capWas -notcontains $_.Name } | Sort-Object Name)
    [pscustomobject]@{
        Exit = $p.ExitCode; Out = Read-ChatqJson $out; Text = Read-TestFile $out
        Kinds = (@($new | ForEach-Object { $_.Name -replace '-\d+\.json$', '' }) -join ',')
        Join = @($new | Where-Object { $_.Name -like 'join-*' } | ForEach-Object { Get-JoinPush (Read-ChatqJson $_.FullName).url })
    }
}
# A loader that throws: the step exits 3, writing no Out
$nsBrRoot = Join-Path $sb 'native-step-broken'
Remove-Item -LiteralPath $nsBrRoot -Recurse -Force -EA SilentlyContinue
foreach ($d in (Join-Path $nsBrRoot 'src'), (Join-Path $nsBrRoot 'data\native')) { $null = New-Item -ItemType Directory -Path $d -Force }
Copy-Item -LiteralPath (Join-Path $sb 'tool\src\native-step.ps1') -Destination (Join-Path $nsBrRoot 'src') -Force
[System.IO.File]::WriteAllText((Join-Path $nsBrRoot 'Chat-Session-Agent-Mk5.ps1'), "throw 'a part that will not load'`n", $utf8)
$nsBr = Invoke-NsRealStep $nsBrRoot 1 'reply' ([ordered]@{}) $null
Check 'a step whose loader throws exits 3 and writes no Out' ($nsBr.Exit -eq 3 -and $null -eq $nsBr.Text -and -not $nsBr.Kinds) "exit $($nsBr.Exit) / $($nsBr.Text)"

# --- parent death, in real steps (native/SPEC.md 3.6) -----------------------
# A reply step as chatqd starts one, on a copy of the tool with data of its
# own, its Invoke-ChatqReplyPoll a stand-in that runs a fake CLI that sleeps:
# the step waits in Invoke-ChatqProcess's 5 s check. With a live pid whose
# start is 2 s off, as a reused pid's is, the step ends before its op: the
# job still queued, no CLI. With a parent of its own that exits once the CLI
# is in, it ends at the next check, with no Out and no carry, leaving what a
# killed watcher leaves: the CLI running on, and the job as it was. Never in
# the runner: ChatqStepParent stays unset here.
$nsPdRoot = Join-Path $sb 'native-step-parent-death'
$nsPdData = Join-Path $nsPdRoot 'data'
$nsPdRec = Join-Path $nsPdRoot 'fake'
Remove-Item -LiteralPath $nsPdRoot -Recurse -Force -EA SilentlyContinue
foreach ($d in (Join-Path $nsPdData 'native'), (Join-Path $nsPdData 'queue')) { $null = New-Item -ItemType Directory -Path $d -Force }
# answers from the phone off
[System.IO.File]::WriteAllText((Join-Path $nsPdData 'config.json'), '{"ask":{"on":false}}', $utf8)
Copy-Item -LiteralPath (Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1') -Destination $nsPdRoot -Force
Copy-Item -LiteralPath (Join-Path $sb 'tool\src') -Destination $nsPdRoot -Recurse -Force
$nsPdStepPs1 = Join-Path $nsPdRoot 'src\native-step.ps1'
$nsPdStandIn = "`${function:Invoke-ChatqReplyPoll} = { `$null = Invoke-ChatqProcess -Exe (Find-ChatqExe 'claude') -ArgList @('--nv-parent-death') -StdIn ''; 0 }`r`n"
[System.IO.File]::WriteAllText($nsPdStepPs1, [System.IO.File]::ReadAllText($nsPdStepPs1, $utf8).Replace("Invoke-ChatqNativeStep -In `$In -Out `$Out", "$($nsPdStandIn)Invoke-ChatqNativeStep -In `$In -Out `$Out"), $utf8)
$nsPdJob = New-TestJob 'plugin' 'a step whose chatqd goes'
foreach ($f in "$($nsPdJob.id).json", $nsPdJob.promptFile) { Copy-Item -LiteralPath (Join-Path $script:ChatqQueueDir $f) -Destination (Join-Path $nsPdData 'queue') -Force }
$nsPdW = New-ChatqWatchState
$nsPdW.startedAt = $nsSmStart.ToString('o')
$nsPdWJ = ConvertTo-NsStepW $nsPdW @{}
$null = Remove-ChatqJob (Find-ChatqJob $nsPdJob.id -Exact) 'test'
$nsPdFile = Join-Path $nsPdData "queue\$($nsPdJob.id).json"
$nsPdCarry = Join-Path $nsPdData 'native\carry.clixml'
# a step started, not waited for: In names -Watcher, as chatqd's does
function Start-NsPdStep([int]$N, [int]$Watcher, [int64]$Start) {
    $in = Join-Path $nsPdData "native\step-$N.in.json"
    $q = [ordered]@{ v = 1; op = 'reply'; watcherPid = $Watcher; startedAt = $nsPdWJ.startedAt; alertJob = $null; w = $nsPdWJ; args = [ordered]@{ text = '' } }
    [System.IO.File]::WriteAllText($in, ($q | ConvertTo-Json -Depth 12), $utf8)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $nsPs
    $psi.Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$(Join-Path $nsPdRoot 'src\native-step.ps1')`" -In `"$in`" -Out `"$(Join-Path $nsPdData "native\step-$N.out.json")`" -Watcher $Watcher -WatcherStart $Start -Seams `"$nsRpSeams`""
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.EnvironmentVariables['CHATQ_WATCHER'] = '1'
    $psi.EnvironmentVariables.Remove('CHATQ_ALLPARTS')
    $psi.EnvironmentVariables['FAKE_SLEEP'] = '60'
    $psi.EnvironmentVariables['FAKE_RECORD'] = $nsPdRec
    # the fake CLI reads its stdin to the end, and a hidden console's never
    # ends: this one is closed at once
    $psi.RedirectStandardInput = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    $p.StandardInput.Close()
    $p
}
$nsPdBad = @()
$nsPdFake = $null; $nsPdStep = $null; $nsPdCli = $null; $nsPdSecs = $null
try {
    $nsPdWas = Read-TestFile $nsPdFile
    $nsPdReused = Start-NsPdStep 1 $PID ($nsSmStart.Ticks + 20000000)
    if (-not $nsPdReused.WaitForExit(120000)) { $nsPdReused.Kill(); $nsPdBad += 'start 2 s off: the step ran on' }
    elseif ($nsPdReused.ExitCode -notin -1, 137) { $nsPdBad += "start 2 s off: exit $($nsPdReused.ExitCode)" }
    if ((Test-Path -LiteralPath (Join-Path $nsPdData 'native\step-1.out.json')) -or (Test-Path -LiteralPath $nsPdCarry) -or
        (Test-Path -LiteralPath $nsPdRec) -or (Read-TestFile $nsPdFile) -cne $nsPdWas) { $nsPdBad += 'start 2 s off: an Out, a carry, a CLI or the job written' }

    # chatqd's stand-in: a process of its own, ended once the run is in
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $nsPs
    $psi.Arguments = '-NoProfile -NonInteractive -Command Start-Sleep -Seconds 300'
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $nsPdFake = [System.Diagnostics.Process]::Start($psi)
    $nsPdFakeId = $nsPdFake.Id
    $nsPdStep = Start-NsPdStep 2 $nsPdFakeId $nsPdFake.StartTime.ToUniversalTime().Ticks
    # in: the fake CLI says the stand-in's own flag
    $until = (Get-Date).AddSeconds(120)
    while (-not $nsPdCli -and -not $nsPdStep.HasExited -and (Get-Date) -lt $until) {
        try { if ((Read-TestFile (Join-Path $nsPdRec 'argv.txt')) -match '--nv-parent-death') { $nsPdCli = [int]([regex]::Match((Read-TestFile (Join-Path $nsPdRec 'pid.txt')), '\d+').Value) } } catch {}
        if (-not $nsPdCli) { Start-Sleep -Milliseconds 250 }
    }
    if (-not $nsPdCli) { $nsPdBad += "parent gone: the CLI never went in (step $(if ($nsPdStep.HasExited) { "exited $($nsPdStep.ExitCode)" } else { 'running' }))" }
    else {
        $nsPdFake.Kill(); $null = $nsPdFake.WaitForExit(10000)
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $nsPdGone = $nsPdStep.WaitForExit(30000)
        $nsPdSecs = [math]::Round($sw.Elapsed.TotalSeconds, 1)
        if (-not $nsPdGone -or $nsPdSecs -gt 10) { $nsPdBad += "parent gone: the step still there after $nsPdSecs s" }
        elseif ($nsPdStep.ExitCode -notin -1, 137) { $nsPdBad += "parent gone: exit $($nsPdStep.ExitCode)" }
        if ((Test-Path -LiteralPath (Join-Path $nsPdData 'native\step-2.out.json')) -or (Test-Path -LiteralPath $nsPdCarry)) { $nsPdBad += 'parent gone: an Out or a carry' }
        if ((Read-TestFile $nsPdFile) -cne $nsPdWas -or (Get-Process -Id $nsPdFakeId -EA SilentlyContinue)) { $nsPdBad += 'parent gone: the job written, or the stand-in still there' }
        if (-not (Get-Process -Id $nsPdCli -EA SilentlyContinue)) { $nsPdBad += 'parent gone: the CLI went with the step' }
    }
}
finally {
    foreach ($pp in $nsPdFake, $nsPdStep) { if ($pp -and -not $pp.HasExited) { $pp.Kill(); $null = $pp.WaitForExit(10000) } }
    # the orphaned CLI is this test's: its cmd.exe ends with it
    if ($nsPdCli) { Stop-Process -Id $nsPdCli -Force -EA SilentlyContinue }
}
Check 'parent death: a step whose parent''s start is off ends before its op; one whose parent exits while its CLI runs ends at the next check, no Out, the job as it was and the CLI left running' (
    -not $nsPdBad -and $null -eq $script:ChatqStepParent) "$($nsPdBad -join ' || ') (gone in $nsPdSecs s)"
Remove-Item -LiteralPath $nsPdRoot -Recurse -Force -EA SilentlyContinue
Remove-Item -LiteralPath $nsRpRoot, $nsBrRoot, $nsOpIn, $nsOpOut -Recurse -Force -EA SilentlyContinue
$null = Remove-ChatqJob (Find-ChatqJob $nsOpJob.id -Exact) 'test'

# --- the handoff carry into PS (Restore-ChatqWatchState, native/SPEC.md 4.4) -
# chatqd handing over mid-life: handoff.json's watch state and caches, and
# the carry, taken whole in place of state.json's, each value its own type
# again. A file not chatqd's own, of another v, not JSON or that does not
# decode whole is ignored, for state.json's restore as before; both files
# are gone after either way. With no file, or no handoff in state.json,
# only state.json, as before, and a carry there left alone.
$nsHoState = Read-TestFile $script:ChatqStatePath
$nsHoFile = Get-ChatqNativeFile 'handoff.json'
$nsHoCarry = Get-ChatqNativeFile 'carry.clixml'
$nsHoCaWas = @{}
foreach ($n in $script:ChatqStepCaches.Keys) { $nsHoCaWas[$n] = (Get-Variable -Name $n -Scope Script).Value }
$nsHoCyWas = @{}
foreach ($n in $script:ChatqStepCarry) { $v = Get-Variable -Name $n -Scope Script -EA SilentlyContinue; if ($v) { $nsHoCyWas[$n] = @{ Value = $v.Value } } }
$nsHoNow = Get-Date
$nsHoAns = New-Object System.Collections.Specialized.OrderedDictionary ([StringComparer]::Ordinal)
$nsHoAns['Which?'] = 'B'; $nsHoAns['which?'] = 'a'
# every native-owned field and every cache, none of them empty; an entry
# past its time too, which state.json's restore would drop
$nsHoW = New-ChatqWatchState
$nsHoW.blocked = @{ 'claude' = [pscustomobject]@{ Until = $nsHoNow.AddHours(2); Type = 'limit'; Source = 'job'; At = $nsHoNow.AddMinutes(-40) }
    'codex|C:\h' = @{ Until = $nsHoNow.AddMinutes(-5); Type = 'overloaded'; Source = 'probe' }
}
$nsHoW.outage = @{ 'codex' = @{ Since = $nsHoNow.AddMinutes(-30); Attempts = 3; Status = 'major_outage'; Alerted = $true; Reminded = $false; LastProbe = $nsHoNow.AddMinutes(-2); NextCheck = $nsHoNow.AddMinutes(3); AutoJob = 'j-7' } }
$nsHoW.lastAllowed = @{ 'claude' = $nsHoNow.AddMinutes(-7); '' = $nsHoNow }
$nsHoW.probeFails = @{ 'codex' = 2 }
$nsHoW.scannedAt = @{ 'claude' = $nsHoNow.AddMinutes(-3); 'codex|C:\h' = $nsHoNow.AddMinutes(-4) }
$nsHoW.authAlerted = @{ 'codex|C:\h' = $true }
$nsHoW.current = 'job-x'; $nsHoW.next = $nsHoNow.AddMinutes(9).ToUniversalTime().ToString('o'); $nsHoW.startedAt = $nsHoNow.ToUniversalTime().ToString('o')
$nsHoW.handoff = $true; $nsHoW.listening = $false
$nsHoCaches = @{
    ChatqReplyHandled = @{ 'm1' = $true }; ChatqReplySeen = @{ 'm2' = $true; '2026-10-18T03:00:00.0000000Z' = $true }; ChatqUsageSent = @{ 'five_hour|claude|1' = $true }
    ChatqAskSent = @{ 'r1' = @{ Rid = 'r1'; At = $nsHoNow.AddSeconds(-30); ToolUseId = 't1'; Answers = $nsHoAns; Transcript = 'C:\a.jsonl'; SessionId = 's1'; Title = 'a chat' } }
    ChatqReplyJunkLog = @{ 'x' = [pscustomobject]@{ At = $nsHoNow; Count = 4 } }
    ChatqReplyPolledAt = $nsHoNow.AddSeconds(-10); ChatqReplyErrAt = $nsHoNow.AddMinutes(-20); ChatqReplyBadIdAt = $nsHoNow.AddMinutes(-21)
    ChatqReplySavedAt = $nsHoNow.AddMinutes(-9); ChatqSummaryTriedAt = $nsHoNow.AddMinutes(-2); ChatqSoonTriedAt = $nsHoNow.AddMinutes(-1)
}
$nsHoSaid = @{ 'job|handoff' = $true }
$nsHoCut = @{ 'C:\chats\h.jsonl' = @{ Sig = '9|8'; Row = [pscustomobject]@{ Id = 'h'; Cut = 1 } } }
# what state.json says: another lane, so which restore ran shows
$nsHoSt = New-ChatqWatchState
$nsHoSt.blocked['state-lane'] = [pscustomobject]@{ Until = $nsHoNow.AddHours(1); Type = 'five_hour'; Source = 'probe' }
$nsHoSt.authAlerted['state|x'] = $true
$nsHoBad = @()
try {
    foreach ($n in $script:ChatqStepCaches.Keys) { Set-Variable -Name $n -Scope Script -Value $nsHoCaches[$n] }
    $nsHoEnc = ConvertTo-ChatqStepW $nsHoW
    $nsHoBroken = ConvertTo-ChatqStepW $nsHoW
    $nsHoBroken.caches.ChatqUsageSent = 'not a list'
    $nsHoSt.handoff = $true
    Save-ChatqWatchState $nsHoSt
    $nsHoPid = (Get-ChatqState).pid
    # one case: state.json's handoff, then handoff.json as $Text (none
    # when $null) and a carry; the caches and the carried one marked, so
    # what was not taken shows
    $nsHoRun = {
        param($Text, [bool]$Handoff = $true)
        $nsHoSt.handoff = $Handoff
        Save-ChatqWatchState $nsHoSt
        Remove-Item -LiteralPath $nsHoFile, $nsHoCarry -Force -EA SilentlyContinue
        $script:ChatqAutoSaid = $nsHoSaid
        $cw = New-ChatqWatchState
        $cw.CutCache = $nsHoCut
        Export-ChatqStepCarry $cw
        $script:ChatqAutoSaid = 'not carried'
        foreach ($n in $script:ChatqStepCaches.Keys) { Set-Variable -Name $n -Scope Script -Value 'not taken' }
        if ($null -ne $Text) { [System.IO.File]::WriteAllText($nsHoFile, $Text, $utf8) }
        $w = New-ChatqWatchState
        $w.startedAt = 'its own'
        $ok = Restore-ChatqWatchState $w
        $c = @{}
        foreach ($n in $script:ChatqStepCaches.Keys) { $c[$n] = (Get-Variable -Name $n -Scope Script).Value }
        [pscustomobject]@{ Ok = $ok; W = $w; Caches = $c; Said = $script:ChatqAutoSaid; File = (Test-Path -LiteralPath $nsHoFile); Carry = (Test-Path -LiteralPath $nsHoCarry) }
    }
    $nsHoJson = { param($V, $WPid, $Wj) [ordered]@{ v = $V; watcherPid = $WPid; w = $Wj } | ConvertTo-Json -Depth 14 }
    $nsHoRef = & $nsHoRun $null
    $nsHoCold = & $nsHoRun (& $nsHoJson 1 $nsHoPid $nsHoEnc) $false
    $nsHoTaken = & $nsHoRun (& $nsHoJson 1 $nsHoPid $nsHoEnc)
    $nsHoNot = [ordered]@{
        'another pid'   = & $nsHoRun (& $nsHoJson 1 ($nsHoPid + 1) $nsHoEnc)
        'v 2'           = & $nsHoRun (& $nsHoJson 2 $nsHoPid $nsHoEnc)
        'not JSON'      = & $nsHoRun '{"v":1,"watcherPid":'
        'a w half good' = & $nsHoRun (& $nsHoJson 1 $nsHoPid $nsHoBroken)
    }
}
catch { $nsHoBad += "threw: $_" }
finally {
    foreach ($n in $script:ChatqStepCaches.Keys) { Set-Variable -Name $n -Scope Script -Value $nsHoCaWas[$n] }
    foreach ($n in $script:ChatqStepCarry) {
        if ($nsHoCyWas[$n]) { Set-Variable -Name $n -Scope Script -Value $nsHoCyWas[$n].Value } else { Remove-Variable -Name $n -Scope Script -EA SilentlyContinue }
    }
    Remove-Item -LiteralPath $nsHoFile, $nsHoCarry -Force -EA SilentlyContinue
    Restore-TestFile $script:ChatqStatePath $nsHoState
}
# the W a watcher keeps as its own, whatever it restores
$nsHoOwn = { param($R) $R.W.startedAt -ceq 'its own' -and $null -eq $R.W.current -and $null -eq $R.W.next -and $R.W.handoff -eq $false -and $R.W.listening -eq $false }
$nsHoSix = 'blocked', 'outage', 'lastAllowed', 'probeFails', 'scannedAt', 'authAlerted'
if (-not $nsHoBad) {
    # taken: the six fields, the eleven caches and the carry, both files gone
    $t = $nsHoTaken
    if ($t.Ok -ne $true -or -not (& $nsHoOwn $t) -or $t.File -or $t.Carry) { $nsHoBad += "taken: ok $($t.Ok), own $(& $nsHoOwn $t), file $($t.File), carry $($t.Carry)" }
    $nsHoBad += @(foreach ($k in $nsHoSix) { Compare-NsSame $nsHoW[$k] $t.W[$k] "taken $k" })
    $nsHoBad += @(foreach ($n in $script:ChatqStepCaches.Keys) { Compare-NsSame $nsHoCaches[$n] $t.Caches[$n] "taken $n" })
    $nsHoBad += @(Compare-NsSame $nsHoSaid $t.Said 'taken ChatqAutoSaid') + @(Compare-NsSame $nsHoCut $t.W.CutCache 'taken CutCache')
    # no file: state.json's lane and alert, nothing else, the carry left
    $r = $nsHoRef
    $rb = $r.W.blocked['state-lane']
    if ($r.Ok -ne $true -or -not (& $nsHoOwn $r) -or $r.File -or -not $r.Carry -or $r.Said -cne 'not carried' -or $null -ne $r.W.CutCache -or
        (@($r.W.blocked.Keys) -join '|') -cne 'state-lane' -or $rb -isnot [System.Management.Automation.PSCustomObject] -or $rb.Type -cne 'five_hour' -or $rb.Source -cne 'probe' -or
        [math]::Abs(($rb.Until - $nsHoSt.blocked['state-lane'].Until).TotalSeconds) -ge 1 -or (@($r.W.authAlerted.Keys) -join '|') -cne 'state|x' -or $r.W.outage.Count -or
        $r.W.lastAllowed.Count -or $r.W.probeFails.Count -or $r.W.scannedAt.Count -or @($r.Caches.Values | Where-Object { $_ -cne 'not taken' }).Count) {
        $nsHoBad += "no file: ok $($r.Ok), blocked $(@($r.W.blocked.Keys) -join '|'), carry $($r.Carry) / $($r.Said)"
    }
    # not taken: as with no file, but both files gone
    foreach ($c in $nsHoNot.Keys) {
        $x = $nsHoNot[$c]
        if ($x.Ok -ne $true -or -not (& $nsHoOwn $x) -or $x.File -or $x.Carry -or $x.Said -cne 'not carried' -or $null -ne $x.W.CutCache -or
            @($x.Caches.Values | Where-Object { $_ -cne 'not taken' }).Count) { $nsHoBad += "$($c): ok $($x.Ok), file $($x.File), carry $($x.Carry), said $($x.Said)" }
        $nsHoBad += @(foreach ($k in $nsHoSix) { Compare-NsSame $r.W[$k] $x.W[$k] "$c $k" })
    }
    # no handoff in state.json: a cold start, the files not even looked at
    $x = $nsHoCold
    if ($x.Ok -ne $false -or -not $x.File -or -not $x.Carry -or $x.Said -cne 'not carried' -or
        @($nsHoSix | Where-Object { $x.W[$_].Count }).Count -or @($x.Caches.Values | Where-Object { $_ -cne 'not taken' }).Count) { $nsHoBad += "cold: ok $($x.Ok), file $($x.File), carry $($x.Carry)" }
}
Check 'a handoff from chatqd: handoff.json''s watch state and caches and the carry taken whole, each value its type again, then both files gone; one not its own, of another v, not JSON or half good ignored whole for state.json''s restore as before; no file, or a cold start, as before' (
    -not $nsHoBad) ($nsHoBad -join '; ')

# --- the probe capture tool and its scrub (tests/live) ----
# Real probe outputs are kept as fixtures; what names this machine or this
# account is put away first. Built and tried on fakes only: a fake CLI
# (tests/fake-claude.cmd) makes what the real one would print. The scrub is
# tried kind by kind; the tool in-process, in a block of its own (it only
# defines its functions when dot-sourced), over the sandbox's loaded copy; its
# script file as a child, for its arguments and its exit code.
Section 'the probe capture tool'
$pcapDir = Join-Path $sb 'probe-capture'
$null = New-Item -ItemType Directory -Path $pcapDir -Force
$pcapLive = Join-Path $here 'live'
$pcapU1 = '3f2b8c1e-5a4d-4e6f-9a0b-1c2d3e4f5a6b'
$pcapU2 = '9A8B7C6D-1111-4222-8333-444455556666'
$pcapWork = 'D:\Fake Person\proj one'
$pcapProf = [string]$env:USERPROFILE
& {
    . (Join-Path $pcapLive 'probe-scrub.ps1')
    $known = @(Get-ProbeKnown @{ $pcapWork = 'C:/standin/work' })
    $esc = { param($s) $s.Replace('\', '\\') }
    $run = { param([string[]]$Lines) $st = New-ProbeScrubState; @($Lines | ForEach-Object { ConvertTo-ProbeScrubbed $_ $st $known }) }
    # each kind of id, alone: what must go, what must come
    $kinds = [ordered]@{
        'a session uuid, and the same one again, and another'  = @{ In = @("{`"session_id`":`"$pcapU1`",`"x`":`"$pcapU2`",`"again`":`"$pcapU1`"}"); Gone = @($pcapU1, $pcapU2); Has = @('00000000-0000-4000-8000-000000000001', '00000000-0000-4000-8000-000000000002') }
        'an e-mail address'                                    = @{ In = @('{"email":"jane.doe+x@corp.example.org","note":"mail me at bob@sub.host.net"}'); Gone = @('jane.doe', 'corp.example', 'bob@', 'host.net'); Has = @('user@example.com') }
        'a JWT, an sk-ant- key, an sk- key, a Bearer value'    = @{ In = @('{"a":"eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.c2lnbmF0dXJl","b":"sk-ant-api03-AbCdEfGhIjKlMnOpQr","c":"sk-abcdefghijklmnopqrstuv","d":"Bearer abcdefghijklmnop"}'); Gone = @('eyJhbGci', 'AbCdEfGh', 'abcdefghijklmnopqrstuv', 'abcdefghijklmnop"'); Has = @('standin') }
        'a token by its key, plain and inside a JSON text'     = @{ In = @('{"access_token":"tok-1","refresh_token":"tok-2","r":"{\"id_token\":\"tok-3\",\"apiKey\":\"tok-4\"}"}'); Gone = @('tok-1', 'tok-2', 'tok-3', 'tok-4'); Has = @('"access_token":"standin"', '\"id_token\":\"standin\"') }
        'an account, user, organisation and request id by key' = @{ In = @('{"account_id":"user-AbCd1234EfGh","chatgpt_account_id":"acct-77","organizationId":"org-Zz9Yy8Xx7W","request_id":"r-5551234","device_id":"dev 1"}'); Gone = @('AbCd1234', 'acct-77', 'Zz9Yy8', '5551234', 'dev 1'); Has = @('standin-account-1', 'standin-org-1', 'standin-request-1', 'standin-device-1') }
        'a prefixed id'                                        = @{ In = @('{"m":"msg_01AbCdEfGhIjKlMn","t":"toolu_01XyZ12345abcdef","r":"req_011CTabcdef1234567","o":"org-Zz9Yy8Xx7W"}'); Gone = @('01AbCdEf', 'XyZ12345', '011CTabc', 'Zz9Yy8'); Has = @('msg_00000000000000000001', 'toolu_00000000000000000001', 'req_00000000000000000001', 'org-00000000000000000001') }
        'a Windows path, plain and escaped, and a unix path'   = @{ In = @('{"a":"C:\\Users\\bob\\proj\\x.txt","b":"E:/data/somedir/y","c":"\"C:\\Temp\\z\"","d":"/home/jane/work/p","e":"/Users/jane/x","f":"/tmp/abc"}'); Gone = @('bob', 'proj', 'x.txt', 'somedir', 'Temp', 'jane', 'abc"'); Has = @('C:/standin/path', '/standin/path') }
        'the setup of the user''s Claude in an init line, plain and inside a JSON text' = @{ In = @('{"type":"system","subtype":"init","slash_commands":["my-secret-cmd","other"],"terminal_slash_commands":["mine"],"skills":["private-skill"],"agents":["my-agent"],"plugins":[{"name":"my-plugin","path":"builtin","source":"my-plugin@my-market","version":"9.9.9"}],"mcp_servers":[{"name":"my-mcp","status":"connected"}],"output_style":"terse","messaging_socket_path":"\\\\.\\pipe\\LOCAL\\cc-msg-0123456789abcdef","credential_expires_at":"2026-12-28T20:29:36.965Z","apiKeySource":"none","claude_code_version":"2.1.318"}', '{"line":"{\"slash_commands\":[\"mine2\",\"mine3\"],\"plugins\":[{\"name\":\"p2\",\"version\":\"1.0\"}],\"output_style\":\"terse\",\"messaging_socket_path\":\"\\\\\\\\.\\\\pipe\\\\LOCAL\\\\cc-msg-abcdef0123\"}"}'); Gone = @('my-secret-cmd', 'private-skill', 'my-agent', 'my-plugin', 'my-market', '9.9.9', 'my-mcp', 'terse', '0123456789abcdef', '2026-12-28', 'mine2', 'mine3', 'p2', 'abcdef0123'); Has = @('"slash_commands":[]', '"terminal_slash_commands":[]', '"skills":[]', '"agents":[]', '"plugins":[]', '"mcp_servers":[]', '\"slash_commands\":[]', '\"plugins\":[]', '"output_style":"default"', '\"output_style\":\"default\"', '"messaging_socket_path":"\\\\.\\pipe\\LOCAL\\cc-msg-standin"', '\"messaging_socket_path\":\"\\\\\\\\.\\\\pipe\\\\LOCAL\\\\cc-msg-standin\"', '"credential_expires_at":"2030-01-01T00:00:00.000Z"', '"apiKeySource":"none"', '"claude_code_version":"2.1.318"') }
        'a cf-ray value, in an error text' = @{ In = @('{"type":"error","message":"unexpected status 401 Unauthorized: x, url: https://api.openai.com/v1/responses, cf-ray: a650d76cbeb98f0b-ICN, request id: r"}'); Gone = @('a650d76cbeb98f0b', 'ICN'); Has = @('cf-ray: 0000000000000000-XXX', '401 Unauthorized') }
        'the profile, a folder the capture knew (with spaces)' = @{ In = @("{`"cwd`":`"$(& $esc $pcapWork)\\sub`",`"home`":`"$(& $esc $pcapProf)\\.claude`",`"p`":`"$($pcapWork.Replace('\', '/'))/z`"}"); Gone = @('Fake Person', 'proj one', $pcapProf.Replace('\', '\\'), '.claude'); Has = @('C:/standin/work', 'C:/standin/home') }
    }
    foreach ($name in $kinds.Keys) {
        $k = $kinds[$name]
        $o = & $run $k.In
        $text = $o -join "`n"
        $left = @($k.Gone | Where-Object { $text.Contains($_) })
        $lack = @($k.Has | Where-Object { -not $text.Contains($_) })
        $json = @($o | Where-Object { try { $null = $_ | ConvertFrom-Json; $false } catch { $true } })
        $leaks = @(Get-ProbeLeaks $text $known)
        $before = @(Get-ProbeLeaks ($k.In -join "`n") $known)
        $why = @()
        if ($left.Count) { $why += "left: $($left -join ', ')" }
        if ($lack.Count) { $why += "no stand-in: $($lack -join ', ')" }
        if ($json.Count) { $why += "no longer JSON: $($json -join ' | ')" }
        if ($leaks.Count) { $why += "still a leak: $($leaks -join ', ')" }
        if (-not $before.Count) { $why += 'the leak check saw nothing in the raw sample' }
        Check "the probe scrub takes out $name" (-not $why) ($why -join '; ')
    }
    # two uuids are two stand-ins, one uuid one, over several lines and any case
    $o = & $run @("{`"session_id`":`"$pcapU1`"}", "{`"b`":`"$pcapU2`",`"c`":`"$($pcapU1.ToUpper())`"}")
    $a = [regex]::Matches($o[0], '[0-9a-f-]{36}')[0].Value
    $b = [regex]::Matches($o[1], '[0-9a-f-]{36}')
    Check 'the probe scrub gives one id one stand-in over every line, whatever its case, and two ids two' ($b.Count -eq 2 -and $b[1].Value -ceq $a -and $b[0].Value -cne $a) "$a / $($b | ForEach-Object { $_.Value })"
    # what the classifier reads stays
    $keep = @(
        '{"type":"result","is_error":true,"result":"You''ve hit your session limit - resets 1pm (Asia/Seoul)","api_error_status":429,"model":"claude-opus-5","claude_code_version":"2.1.278"}'
        '{"type":"error","message":"You''ve hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro), visit https://chatgpt.com/codex/settings/usage to purchase more credits or try again at Sep 21st, 2026 8:37 AM."}'
        '{"rate_limit_info":{"status":"rejected","resetsAt":1793505773,"rateLimitType":"five_hour"},"usedPercent":100,"windowDurationMins":300}'
    )
    $o = & $run $keep
    Check 'the probe scrub leaves the limit words, urls, times, models and versions the classifier reads' (($o -join "`n") -ceq ($keep -join "`n")) ($o -join ' | ')
    # twice is once
    $all = @($kinds.Values | ForEach-Object { $_.In })
    $once = & $run $all
    $twice = & $run $once
    Check 'the probe scrub of a scrubbed text changes nothing' (($once -join "`n") -ceq ($twice -join "`n")) 'second pass differs'
    # the leak check on a text nobody scrubbed
    $leaks = @(Get-ProbeLeaks ($all -join "`n") $known)
    $miss = @('uuid', 'e-mail', 'a JWT', 'path', 'a value of this machine', 'a non-empty slash_commands', 'a non-empty plugins', 'this user''s output_style', 'a messaging_socket_path', 'a credential_expires_at', 'a cf-ray') | Where-Object { $w = $_; -not @($leaks | Where-Object { $_ -like "$w*" }).Count }
    Check 'the probe leak check names a session id, an address, a token, a path and a value of this machine in a raw text' (-not $miss) "missed: $($miss -join ', ')"
    # an init line with nothing of the user's in it is no leak, and the fixtures kept hold none
    $emptyInit = '{"type":"system","subtype":"init","slash_commands":[],"skills":[],"agents":[],"plugins":[],"mcp_servers":[],"output_style":"default","messaging_socket_path":"\\\\.\\pipe\\LOCAL\\cc-msg-standin","credential_expires_at":"2030-01-01T00:00:00.000Z"}'
    Check 'the probe leak check passes an init line of the stand-ins and the scrub leaves it alone' (@(Get-ProbeLeaks $emptyInit $known).Count -eq 0 -and @(& $run @($emptyInit))[0] -ceq $emptyInit) ((@(Get-ProbeLeaks $emptyInit $known) + (& $run @($emptyInit))) -join ' | ')
    $kept = @(Get-ChildItem -LiteralPath (Join-Path (Join-Path $here 'fixtures') 'probe') -Filter '*.json' -ErrorAction SilentlyContinue)
    $keptBad = @($kept | ForEach-Object { $l = @(Get-ProbeLeaks ([System.IO.File]::ReadAllText($_.FullName)) $known); if ($l.Count) { "$($_.Name): $($l -join ', ')" } })
    Check 'the probe fixtures kept in tests/fixtures/probe hold no leak the scrub looks for' (-not $keptBad) ($keptBad -join '; ')
    # the file text: what was written reads back, the same under both engines' ConvertTo-Json
    $doc = [pscustomobject]@{ provider = 'claude'; lines = @('{"a":"it''s <b> & \"c\" \\u0027"}', 'plain'); stderr = "e'r<r>`n"; exitCode = 3; stopped = 'timeout'; made = $true }
    $txt = Format-ProbeFixture $doc
    $back = try { $txt | ConvertFrom-Json } catch { $null }
    Check 'a capture is written as {provider, lines, stderr, exitCode} with stopped and made after, in LF text, quotes and angle brackets as they are' (
        $back -and $back.provider -ceq 'claude' -and @($back.lines).Count -eq 2 -and $back.lines[0] -ceq $doc.lines[0] -and $back.stderr -ceq $doc.stderr -and $back.exitCode -eq 3 -and
        $back.stopped -ceq 'timeout' -and $back.made -eq $true -and -not $txt.Contains("`r") -and $txt.EndsWith("}`n") -and $txt.Contains("it's <b> & ") -and
        (@($back.PSObject.Properties.Name) -join ',') -ceq 'provider,lines,stderr,exitCode,stopped,made') $txt
    $doc2 = [pscustomobject]@{ provider = 'codex'; lines = @(); stderr = ''; exitCode = 0; stopped = $null; made = $false }
    $back2 = try { (Format-ProbeFixture $doc2) | ConvertFrom-Json } catch { $null }
    Check 'a capture of no lines, no stop and no made is {provider, lines, stderr, exitCode} alone' ($back2 -and @($back2.lines).Count -eq 0 -and (@($back2.PSObject.Properties.Name) -join ',') -ceq 'provider,lines,stderr,exitCode') ''
}

# the tool itself, over fake CLIs
$pcapEnvWas = @{}
foreach ($n in 'CHATQ_CLAUDE', 'CHATQ_CODEX', 'FAKE_SCENARIO', 'FAKE_APPSERVER', 'FAKE_VERSION', 'FAKE_RECORD', 'FAKE_SLEEP', 'FAKE_STDERR') { $pcapEnvWas[$n] = [Environment]::GetEnvironmentVariable($n) }
$pcapFake = Join-Path $here 'fake-claude.cmd'
$pcapOut = Join-Path $pcapDir 'out'
$pcapRaise = Join-Path $pcapDir 'appserver-full'
$null = New-Item -ItemType Directory -Path $pcapRaise, (Join-Path $pcapDir 'codexhome') -Force
$pcapRecorded = Join-Path (Join-Path $here 'fixtures') 'appserver'
$pcapRecordedBefore = (Get-FileHash -LiteralPath (Join-Path $pcapRecorded 'account_rateLimits_read.json')).Hash
$pcapUtf8 = New-Object System.Text.UTF8Encoding $false
# a limited Claude with this machine's and this account's names all over it
$pcapLimited = Join-Path $pcapDir 'limited.jsonl'
[System.IO.File]::WriteAllText($pcapLimited, (@(
            "{`"type`":`"system`",`"subtype`":`"init`",`"session_id`":`"$pcapU1`",`"cwd`":`"$($pcapWork.Replace('\', '\\'))`",`"model`":`"claude-fake-1`",`"email`":`"jane@corp.example.org`",`"uuid`":`"$pcapU2`"}"
            "{`"type`":`"rate_limit_event`",`"rate_limit_info`":{`"status`":`"rejected`",`"resetsAt`":{{RESETS}},`"rateLimitType`":`"five_hour`"},`"session_id`":`"$pcapU1`"}"
            "{`"is_error`":true,`"num_turns`":1,`"subtype`":`"success`",`"result`":`"You've hit your session limit - resets 1pm (Asia/Seoul)`",`"session_id`":`"$pcapU1`",`"api_error_status`":429,`"type`":`"result`"}"
        ) -join "`n") + "`n", $pcapUtf8)
$pcapRaised = (Get-Content -LiteralPath (Join-Path $pcapRecorded 'account_rateLimits_read.json') -Raw) -replace '"usedPercent":\d+', '"usedPercent":100'
[System.IO.File]::WriteAllText((Join-Path $pcapRaise 'account_rateLimits_read.json'), $pcapRaised, $pcapUtf8)
$pcapNoReal = Join-Path $pcapDir 'not-a-test-stand-in.cmd'
$pcapMarker = Join-Path $pcapDir 'it-ran.txt'
[System.IO.File]::WriteAllText($pcapNoReal, "@echo off`r`necho ran > `"$pcapMarker`"`r`nexit /b 3`r`n", [System.Text.Encoding]::ASCII)
$pcapRes = @{}
# the probe's folder when its job has none is the data folder, which a run of this section alone has not made
if (-not (Test-Path -LiteralPath $script:ChatqData)) { New-ChatqDir $script:ChatqData }
try {
    $env:CHATQ_CLAUDE = $pcapFake; $env:CHATQ_CODEX = $pcapFake
    $env:FAKE_VERSION = $null; $env:FAKE_RECORD = $null; $env:FAKE_SLEEP = $null; $env:FAKE_STDERR = $null
    $pcapRes = & {
        . (Join-Path $pcapLive 'probe-capture.ps1')
        $r = @{}
        $try = { param($sb0) try { & $sb0 } catch { "THREW $($_.Exception.Message)" } }
        # a Claude at its limit, as the probe sees it
        $env:FAKE_SCENARIO = $pcapLimited
        $r.Limited = & $try { Invoke-ProbeCapture -Case 'claude-limited' -Cwd $pcapWork -OutDir $pcapOut }
        # the same output named for an allowed lane: PowerShell's probe says it is not
        $r.Mislabeled = & $try { Invoke-ProbeCapture -Case 'claude-allowed' -OutDir $pcapOut }
        $r.Again = & $try { Invoke-ProbeCapture -Case 'claude-limited' -Cwd $pcapWork -OutDir $pcapOut }
        $r.Forced = & $try { Invoke-ProbeCapture -Case 'claude-limited' -Cwd $pcapWork -OutDir $pcapOut -Force }
        $r.NoCase = & $try { Invoke-ProbeCapture -Case 'claude-nothing' -OutDir $pcapOut }
        # Codex: its limit read finds nothing (0%), the exec probe answers
        $env:FAKE_SCENARIO = Join-Path (Join-Path (Join-Path $here 'fixtures') 'stream') 'codex-done.jsonl'
        $env:FAKE_APPSERVER = $pcapRecorded
        $r.CodexAllowed = & $try { Invoke-ProbeCapture -Case 'codex-allowed' -ConfigDir (Join-Path $pcapDir 'codexhome') -OutDir $pcapOut }
        # the app-server's own reply: one with a full window is kept, one without is not
        $env:FAKE_APPSERVER = $pcapRaise
        $r.AppFull = & $try { Invoke-ProbeCapture -Case 'codex-appserver-full' -ConfigDir (Join-Path $pcapDir 'codexhome') -OutDir $pcapOut }
        $env:FAKE_APPSERVER = $pcapRecorded
        $r.AppNotFull = & $try { Invoke-ProbeCapture -Case 'codex-appserver-full' -ConfigDir (Join-Path $pcapDir 'codexhome') -OutDir (Join-Path $pcapDir 'out2') }
        $r.Made = & $try { Invoke-ProbeCapture -Case 'codex-appserver-made' -OutDir $pcapOut }
        # a CLI that is no stand-in under tests/ is not run without -Real
        $env:CHATQ_CLAUDE = $pcapNoReal
        $r.Hand = & $try { Invoke-ProbeCapture -Case 'claude-allowed' -OutDir (Join-Path $pcapDir 'out3') 6>&1 }
        $r
    }
}
finally { foreach ($n in $pcapEnvWas.Keys) { [Environment]::SetEnvironmentVariable($n, $pcapEnvWas[$n]) } }
$pcapRead = { param($n) $f = Join-Path $pcapOut "$n.json"; if (Test-Path -LiteralPath $f) { [System.IO.File]::ReadAllText($f, $pcapUtf8) } else { $null } }
$pcapLim = & $pcapRead 'claude-limited'
$pcapLimJ = if ($pcapLim) { $pcapLim | ConvertFrom-Json } else { $null }
$pcapWhy = @()
if (-not $pcapLimJ) { $pcapWhy += "no file: $($pcapRes.Limited)" }
else {
    $ls = @($pcapLimJ.lines)
    if ($pcapLimJ.provider -cne 'claude' -or $ls.Count -ne 3 -or $pcapLimJ.exitCode -ne 0 -or $pcapLimJ.stderr -cne '' -or $pcapLimJ.PSObject.Properties['stopped'] -or $pcapLimJ.PSObject.Properties['made']) { $pcapWhy += "shape: $($pcapLimJ.provider) $($ls.Count) lines, exit $($pcapLimJ.exitCode)" }
    # not $w: names are case-blind, and the suite's one scope holds the
    # watch state $W that later sections run jobs with
    foreach ($pcapW in $pcapU1, $pcapU2, 'jane@', 'Fake Person', 'corp.example', $pcapProf) { if ($pcapLim.Contains($pcapW) -or $pcapLim.Contains($pcapW.Replace('\', '\\'))) { $pcapWhy += "left $pcapW" } }
    if ($ls.Count -eq 3) {
        if (-not $ls[0].Contains('00000000-0000-4000-8000-000000000001') -or -not $ls[0].Contains('C:/standin/work') -or -not $ls[0].Contains('00000000-0000-4000-8000-000000000002') -or $ls[2] -notmatch 'session limit - resets 1pm \(Asia/Seoul\)' -or $ls[1] -notmatch '"resetsAt":\d{10}') { $pcapWhy += "stand-ins or the limit words gone: $($ls[0])" }
        if (($ls[1] + $ls[2]).Replace('00000000-0000-4000-8000-000000000001', '') -match '[0-9a-f]{8}-[0-9a-f]{4}-') { $pcapWhy += 'another session id' }
    }
    if (@($ls | Where-Object { try { $null = $_ | ConvertFrom-Json; $false } catch { $true } }).Count) { $pcapWhy += 'a line is not JSON' }
    if (-not $pcapLim.EndsWith("}`n") -or $pcapLim.Contains("`r")) { $pcapWhy += 'the file is not LF text ending in a newline' }
}
if ($pcapRes.Limited -ne (Join-Path $pcapOut 'claude-limited.json')) { $pcapWhy += "returned '$($pcapRes.Limited)'" }
Check 'a capture of a fake limited Claude: the probe command line run through Invoke-ChatqProcess, the lines kept as the CLI wrote them, session ids, an address and this machine''s paths gone' (-not $pcapWhy) ($pcapWhy -join '; ')
Check 'a capture the case does not fit, an unknown case, and a file that exists are refused and nothing is written; -Force writes over' (
    "$($pcapRes.Mislabeled)" -like 'THREW PowerShell''s probe did not find what ''claude-allowed'' is:*' -and -not (Test-Path -LiteralPath (Join-Path $pcapOut 'claude-allowed.json')) -and
    "$($pcapRes.Again)" -like 'THREW *claude-limited.json exists (-Force to replace it)' -and "$($pcapRes.NoCase)" -like 'THREW no such case ''claude-nothing''*' -and "$($pcapRes.Forced)" -eq (Join-Path $pcapOut 'claude-limited.json')) (($pcapRes.Mislabeled, $pcapRes.Again, $pcapRes.NoCase, $pcapRes.Forced) -join ' | ')
$pcapCx = & $pcapRead 'codex-allowed'
$pcapCxJ = if ($pcapCx) { $pcapCx | ConvertFrom-Json } else { $null }
Check 'a capture of a fake Codex: the limit read finds no full window, so the exec probe is the capture, its thread id a stand-in' (
    $pcapCxJ -and $pcapCxJ.provider -ceq 'codex' -and @($pcapCxJ.lines).Count -eq 5 -and $pcapCxJ.lines[0].Contains('00000000-0000-4000-8000-000000000001') -and -not $pcapCx.Contains('00000000-0000-4000-8000-000000000000')) "$($pcapRes.CodexAllowed) $pcapCx"
$pcapAf = & $pcapRead 'codex-appserver-full'
$pcapAfJ = if ($pcapAf) { $pcapAf | ConvertFrom-Json } else { $null }
$pcapAfLine = if ($pcapAfJ -and @($pcapAfJ.lines).Count -eq 1) { $pcapAfJ.lines[0] | ConvertFrom-Json } else { $null }
Check 'the app-server reply of an account with a full window is kept whole as {result}; one with none is not written' (
    $pcapAfLine -and $pcapAfLine.result.rateLimits.primary.usedPercent -eq 100 -and $pcapAfJ.exitCode -eq 0 -and "$($pcapRes.AppFull)" -eq (Join-Path $pcapOut 'codex-appserver-full.json') -and
    "$($pcapRes.AppNotFull)" -like 'THREW the account has no window at 100%*' -and -not (Test-Path -LiteralPath (Join-Path $pcapDir 'out2\codex-appserver-full.json'))) "$($pcapRes.AppFull) / $($pcapRes.AppNotFull)"
$pcapMd = & $pcapRead 'codex-appserver-made'
$pcapMdJ = if ($pcapMd) { $pcapMd | ConvertFrom-Json } else { $null }
$pcapMdLine = if ($pcapMdJ -and @($pcapMdJ.lines).Count -eq 1) { $pcapMdJ.lines[0] | ConvertFrom-Json } else { $null }
Check 'the recorded app-server reply raised to 100% is marked made, every window raised, and the recorded file untouched' (
    $pcapMdLine -and $pcapMdJ.made -eq $true -and $pcapMdLine.result.rateLimits.primary.usedPercent -eq 100 -and $pcapMdLine.result.rateLimitsByLimitId.codex.primary.usedPercent -eq 100 -and
    $pcapMdLine.result.rateLimits.limitId -ceq 'codex' -and (Get-FileHash -LiteralPath (Join-Path $pcapRecorded 'account_rateLimits_read.json')).Hash -ceq $pcapRecordedBefore) "$($pcapRes.Made) $pcapMd"
Check 'a CLI that is no stand-in under tests/ is not run without -Real: HAND, nothing written, the CLI never started' (
    -not (Test-Path -LiteralPath $pcapMarker) -and -not (Test-Path -LiteralPath (Join-Path $pcapDir 'out3')) -and ("$($pcapRes.Hand)" -like 'HAND claude-allowed : run with -Real (*not-a-test-stand-in.cmd)*')) "$($pcapRes.Hand)"

# the script as the user runs it: its arguments and its exit code
$pcapShell = (Get-Process -Id $PID).Path
$pcapCmd = Join-Path $pcapLive 'probe-capture.ps1'
$pcapList = @(& $pcapShell -NoProfile -ExecutionPolicy Bypass -File $pcapCmd -List 2>&1)
$pcapListCode = $LASTEXITCODE
$pcapCaseNames = @($pcapList | ForEach-Object { ("$_" -split ' : ')[0] })
$pcapChildOut = Join-Path $pcapDir 'child'
$pcapMade = @(& $pcapShell -NoProfile -ExecutionPolicy Bypass -File $pcapCmd -Case codex-appserver-made -OutDir $pcapChildOut 2>&1)
$pcapMadeCode = $LASTEXITCODE
$pcapMadeAgain = @(& $pcapShell -NoProfile -ExecutionPolicy Bypass -File $pcapCmd -Case codex-appserver-made -OutDir $pcapChildOut 2>&1)
$pcapAgainCode = $LASTEXITCODE
$pcapNoSuch = @(& $pcapShell -NoProfile -ExecutionPolicy Bypass -File $pcapCmd -Case nothing-such -OutDir $pcapChildOut 2>&1)
$pcapNoSuchCode = $LASTEXITCODE
Check 'probe-capture.ps1 -List names the ten cases; -Case writes the file and exits 0; again it refuses (exit 1); an unknown case exits 1' (
    $pcapListCode -eq 0 -and $pcapCaseNames.Count -eq 10 -and ($pcapCaseNames -join ',') -ceq 'claude-limited,claude-allowed,claude-logged-out,claude-offline,claude-timeout,codex-allowed,codex-logged-out,codex-offline,codex-appserver-full,codex-appserver-made' -and
    $pcapMadeCode -eq 0 -and (Test-Path -LiteralPath (Join-Path $pcapChildOut 'codex-appserver-made.json')) -and ("$($pcapMade[-1])" -like 'wrote *codex-appserver-made.json') -and
    $pcapAgainCode -eq 1 -and "$($pcapMadeAgain[-1])" -like '*exists (-Force to replace it)' -and $pcapNoSuchCode -eq 1 -and "$($pcapNoSuch[-1])" -like '*no such case ''nothing-such''*') (($pcapList + $pcapMade + $pcapMadeAgain + $pcapNoSuch) -join ' | ')
Remove-Item -LiteralPath $pcapDir -Recurse -Force -EA SilentlyContinue

# --- the handover's seams -----------------
# The two statements of src/native-step.ps1 that read handoverOff and
# handoverWait from a seams file, run as they are over a seams object, and the
# variables they set read back; chatqd's reading of the same file is
# Seams::of's own test.
$nsHwAst = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'src\native-step.ps1'), [ref]$null, [ref]$null)
$nsHwIfs = @($nsHwAst.FindAll({ param($n) $n -is [System.Management.Automation.Language.IfStatementAst] -and $n.Clauses[0].Item1.Extent.Text -match "stepHas 'handover(Off|Wait)'" }, $false))
$nsHwWas = @($script:ChatHandoverOff, $script:ChatHandoverAckSeconds, $script:ChatHandoverLeaveSeconds, $script:ChatHandoverPollMs)
function Invoke-NsHandoverSeams([string]$Json) {
    $script:ChatHandoverOff = $false; $script:ChatHandoverAckSeconds = 3; $script:ChatHandoverLeaveSeconds = 15; $script:ChatHandoverPollMs = 250
    $stepSeams = $Json | ConvertFrom-Json
    $stepHas = { param($n) $stepSeams -and $stepSeams.PSObject.Properties[$n] }
    foreach ($i in $nsHwIfs) { . ([scriptblock]::Create($i.Extent.Text)) }
    return "off=$($script:ChatHandoverOff) ack=$($script:ChatHandoverAckSeconds) leave=$($script:ChatHandoverLeaveSeconds) poll=$($script:ChatHandoverPollMs)"
}
try {
    $nsHwNone = Invoke-NsHandoverSeams '{"capture":"x"}'
    $nsHwOff = Invoke-NsHandoverSeams '{"handoverOff":true}'
    $nsHwOffFalse = Invoke-NsHandoverSeams '{"handoverOff":false}'
    $nsHwBoth = Invoke-NsHandoverSeams '{"handoverWait":{"ackSeconds":1,"pollMs":100}}'
    $nsHwAck = Invoke-NsHandoverSeams '{"handoverWait":{"ackSeconds":0.5}}'
    $nsHwPoll = Invoke-NsHandoverSeams '{"handoverWait":{"pollMs":2.5}}'
    $nsHwEmpty = Invoke-NsHandoverSeams '{"handoverWait":{}}'
    $nsHwNull = Invoke-NsHandoverSeams '{"handoverWait":null,"handoverOff":1}'
}
finally {
    $script:ChatHandoverOff = $nsHwWas[0]; $script:ChatHandoverAckSeconds = $nsHwWas[1]; $script:ChatHandoverLeaveSeconds = $nsHwWas[2]; $script:ChatHandoverPollMs = $nsHwWas[3]
}
Check 'native-step.ps1 reads handoverOff and handoverWait: [bool] of the first; the acknowledgement seconds and the poll as [double] and [int], a name it lacks and the leave wait keeping the real one' (
    $nsHwIfs.Count -eq 2 -and $nsHwNone -ceq 'off=False ack=3 leave=15 poll=250' -and $nsHwOff -ceq 'off=True ack=3 leave=15 poll=250' -and $nsHwOffFalse -ceq 'off=False ack=3 leave=15 poll=250' -and
    $nsHwBoth -ceq 'off=False ack=1 leave=15 poll=100' -and $nsHwAck -ceq 'off=False ack=0.5 leave=15 poll=250' -and $nsHwPoll -ceq 'off=False ack=3 leave=15 poll=2' -and
    $nsHwEmpty -ceq 'off=False ack=3 leave=15 poll=250' -and $nsHwNull -ceq 'off=True ack=3 leave=15 poll=250') "$($nsHwIfs.Count) / $nsHwNone / $nsHwOff / $nsHwOffFalse / $nsHwBoth / $nsHwAck / $nsHwPoll / $nsHwEmpty / $nsHwNull"

# --- the run's deadline seam ---------------
# The statement of src/native-step.ps1 that reads runTimeout, as it is over a
# seams object; chatqd's reading of the same file is Seams::of's own test.
$nsRtIfs = @($nsHwAst.FindAll({ param($n) $n -is [System.Management.Automation.Language.IfStatementAst] -and $n.Clauses[0].Item1.Extent.Text -match "stepHas 'runTimeout'" }, $false))
$nsRtWas = $script:ChatqRunTimeoutSec
function Invoke-NsRunTimeoutSeam([string]$Json) {
    $script:ChatqRunTimeoutSec = 0
    $stepSeams = $Json | ConvertFrom-Json
    $stepHas = { param($n) $stepSeams -and $stepSeams.PSObject.Properties[$n] }
    foreach ($i in $nsRtIfs) { . ([scriptblock]::Create($i.Extent.Text)) }
    return $script:ChatqRunTimeoutSec
}
try {
    $nsRtNone = Invoke-NsRunTimeoutSeam '{"capture":"x"}'
    $nsRt3 = Invoke-NsRunTimeoutSeam '{"runTimeout":3}'
    $nsRtText = Invoke-NsRunTimeoutSeam '{"runTimeout":"4"}'
    $nsRtHalf = Invoke-NsRunTimeoutSeam '{"runTimeout":2.5}'
}
finally { $script:ChatqRunTimeoutSec = $nsRtWas }
Check 'native-step.ps1 reads runTimeout as [int] into ChatqRunTimeoutSec, and keeps a run with no deadline without it' (
    $nsRtIfs.Count -eq 1 -and $nsRtNone -eq 0 -and $nsRt3 -eq 3 -and $nsRtText -eq 4 -and $nsRtHalf -eq 2) "$($nsRtIfs.Count) / $nsRtNone / $nsRt3 / $nsRtText / $nsRtHalf"

# --- the outbox's sender, the real exe (chatqd outbox, native/SPEC.md 3.10) --
# End to end: a file in data/outbox, the send taken by the seams file's
# capture, its line in outbox.log. No PowerShell is started for it.
$nsObExe = if ($suiteChatqd) { $suiteChatqd } else { Get-RealChatqd }
$nsObRoot = Join-Path $sb 'native-step-outbox'
$nsObCap = Join-Path $nsObRoot 'capture'
Remove-Item -LiteralPath $nsObRoot -Recurse -Force -EA SilentlyContinue
foreach ($d in (Join-Path $nsObRoot 'data\outbox'), $nsObCap) { $null = New-Item -ItemType Directory -Path $d -Force }
[System.IO.File]::WriteAllText((Join-Path $nsObRoot 'data\config.json'), '{}', $utf8)
[System.IO.File]::WriteAllText((Join-Path $nsObRoot 'data\outbox\a.json'), '{"event":"done","text":"it is done","priority":1}', $utf8)
$nsObSeams = Join-Path $nsObRoot 'seams.json'
[System.IO.File]::WriteAllText($nsObSeams, ([ordered]@{ capture = $nsObCap; spawn = $true } | ConvertTo-Json), $utf8)
$nsObCode = $null
if ($script:ChatqIsWindows -and (Test-Path -LiteralPath $nsObExe)) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $nsObExe
    $psi.Arguments = 'outbox --root "' + $nsObRoot + '"'
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.EnvironmentVariables['CHATQ_NATIVE_SEAMS'] = $nsObSeams
    $p = [System.Diagnostics.Process]::Start($psi)
    if ($p.WaitForExit(60000)) { $nsObCode = $p.ExitCode } else { $p.Kill(); $nsObCode = 'timed out' }
}
# exit 64 is a build from before `outbox` was one of its subcommands
if ($null -eq $nsObCode -or $nsObCode -eq 64) {
    Write-Host '  skip  native-step: no chatqd build with `outbox` at native\target\release or native\target\x86_64-pc-windows-msvc\release' -ForegroundColor Yellow
}
else {
    $nsObLog = Join-Path $nsObRoot 'data\logs\outbox.log'
    $nsObSaid = if (Test-Path -LiteralPath $nsObLog) { [System.IO.File]::ReadAllText($nsObLog) } else { '' }
    Check 'chatqd outbox: the alert''s file is sent to the captured toast, deleted and logged' (
        $nsObCode -eq 0 -and -not (Test-Path -LiteralPath (Join-Path $nsObRoot 'data\outbox\a.json')) -and
        (Test-Path -LiteralPath (Join-Path $nsObCap 'toast-1.json')) -and $nsObSaid -like '*a.json: done *') "exit $nsObCode, log: $nsObSaid"
}
Remove-Item -LiteralPath $nsObRoot -Recurse -Force -EA SilentlyContinue
