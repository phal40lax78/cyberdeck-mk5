# tests/sections/classifier.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'classifier'
function Invoke-Scenario([string]$Name, [string]$Mode = 'auto') {
    $st = New-ChatqRunState
    $file = Join-Path $here "fixtures\stream\$Name.jsonl"
    foreach ($l in [System.IO.File]::ReadAllLines($file, $utf8)) {
        if ($l.Trim()) { Update-ChatqClaudeState $st ($l.Replace('{{RESETS}}', "$future").Replace('{{SESSION}}', $idCard)) }
    }
    Get-ChatqClaudeOutcome $st ([pscustomobject]@{ ExitCode = 0; StdErr = ''; Stopped = $null }) $Mode
}
# a Codex fixture through Codex's classifier; -Failed sets a turn.failed by
# hand, and the exit code is a failed run's unless given
function Invoke-CodexScenario([string]$Name, [string]$StdErr = '', [string]$Failed, [int]$ExitCode = 1) {
    $s = New-ChatqRunState
    if ($Name) { foreach ($l in [System.IO.File]::ReadAllLines((Join-Path $here "fixtures\stream\$Name.jsonl"), $utf8)) { if ($l.Trim()) { Update-ChatqCodexState $s $l } } }
    if ($Failed) { $s.TurnStarted = $true; $s.TurnFailed = $Failed; $s.Failed = $Failed }
    Get-ChatqCodexOutcome $s ([pscustomobject]@{ ExitCode = $ExitCode; StdErr = $StdErr; Stopped = $null })
}
$o = Invoke-Scenario 'denied'
Check 'denial -> needs-input' ($o.kind -eq 'needs-input' -and $o.reason -like '*Write(note.txt)*') "$($o.kind) $($o.reason)"
$o = Invoke-Scenario 'rejected'
Check 'rejected event -> limited, reset time kept' ($o.kind -eq 'limited' -and $o.resetsAt) "$($o.kind) $($o.resetsAt)"
$o = Invoke-Scenario 'legacy'
Check 'legacy "|epoch" -> limited with time' ($o.kind -eq 'limited' -and $o.resetsAt) "$($o.kind) $($o.resetsAt)"
$o = Invoke-Scenario 'weekly-synthetic'
Check 'weekly limit text -> limited' ($o.kind -eq 'limited') "$($o.kind)"
$o = Invoke-Scenario 'plan' 'plan'
Check 'plan mode -> done: a -p run has no ExitPlanMode, so no plan waits' ($o.kind -eq 'done') "$($o.kind)"
$o = Invoke-Scenario 'maxturns'
Check 'turn limit -> needs-input' ($o.kind -eq 'needs-input') "$($o.kind)"
$o = Invoke-Scenario 'error'
Check 'error subtype -> failed' ($o.kind -eq 'failed') "$($o.kind)"
$o = Invoke-Scenario 'noresult'
Check 'no result line -> failed' ($o.kind -eq 'failed' -and $o.reason -like 'no result*') "$($o.kind) $($o.reason)"
$o = Invoke-Scenario 'asks'
Check 'ends on a question -> done, asks' ($o.kind -eq 'done' -and $o.asks) "$($o.kind) $($o.asks)"
Check 'excerpt drops code fences' ($o.excerpt -notlike '*some code*' -and $o.excerpt -like '*update the tests?*') $o.excerpt
$o = Invoke-CodexScenario 'codex-limit'
Check 'codex usage limit -> limited with time' ($o.kind -eq 'limited' -and $o.resetsAt) "$($o.kind) $($o.resetsAt)"
$o = Invoke-CodexScenario 'codex-done' -ExitCode 0
Check 'codex turn.completed -> done' ($o.kind -eq 'done' -and $o.excerpt -like '*build passes*') "$($o.kind) $($o.excerpt)"
$o = Invoke-CodexScenario 'codex-retry-done' -ExitCode 0
Check 'codex reconnect notice then turn.completed -> done' ($o.kind -eq 'done') "$($o.kind) $($o.reason)"
$heldErr = "ERROR thread-store conflict: thread t-1 already has an active writer`nError: thread/resume: thread/resume failed: thread t-1 already has an active writer (code -32600)"
$o = Invoke-CodexScenario '' -StdErr $heldErr
Check 'codex: the thread held by VS Code''s extension -> held, not failed' ($o.kind -eq 'held' -and $o.reason -eq "VS Code's Codex extension has this chat open") "$($o.kind) $($o.reason)"
$heldSt = New-ChatqRunState
$o = Get-ChatqCodexOutcome $heldSt ([pscustomobject]@{ ExitCode = 1; StdErr = $heldErr; Stopped = 'timeout' })
Check 'codex: the thread held, but the run was stopped -> failed' ($o.kind -eq 'failed' -and $o.reason -eq 'timeout') "$($o.kind) $($o.reason)"
$o = Invoke-Scenario 'overloaded'
Check '529 Overloaded -> overloaded, not failed' ($o.kind -eq 'overloaded' -and $o.reason -like 'API Error: 529*') "$($o.kind) $($o.reason)"
$o = Invoke-Scenario 'overage-success'
Check 'a rejected event before a successful turn -> done' ($o.kind -eq 'done') "$($o.kind)"

# Antigravity's -p stream (docs/antigravity-spec.md section 1), through its own
# reader and classifier. -Err is the stderr agy wrote, -Exit its exit code.
function Invoke-AgyScenario([string]$Name, [string]$StdErr = '', [int]$ExitCode = 0, [string[]]$Extra = @()) {
    $s = New-ChatqRunState
    $lines = @()
    if ($Name) { $lines += [System.IO.File]::ReadAllLines((Join-Path $here "fixtures\stream\$Name.jsonl"), $utf8) }
    foreach ($l in @($lines) + $Extra) { if ($l.Trim()) { Update-ChatqAgyState $s ($l.Replace('{{SESSION}}', $idCard)) } }
    $script:agyState = $s
    Get-ChatqAgyOutcome $s ([pscustomobject]@{ ExitCode = $ExitCode; StdErr = $StdErr; Stopped = $null })
}
$o = Invoke-AgyScenario 'agy-done'
Check 'agy: init, a tool step, a reply and a SUCCESS result -> done, with the reply and turns; no time, as agy''s counts from the previous turn' (
    $o.kind -eq 'done' -and $o.excerpt -like '*build passes*' -and $o.turns -eq 1 -and $null -eq $o.durationMs -and $o.assistant -eq 1 -and -not $o.asks) "$($o.kind) $($o.excerpt) $($o.turns) $($o.durationMs)"
Check 'agy: the stream fills the run state - started, the conversation id, one tool counted once, the finished reply' (
    $agyState.Init -and $agyState.Session -eq $idCard -and ($agyState.Tools -join ',') -eq 'run_command' -and $agyState.LastText -eq 'Done - the build passes.' -and $agyState.Result.status -eq 'SUCCESS') "$($agyState.Session) $($agyState.Tools -join ',')"
$o = Invoke-AgyScenario 'agy-done' -ExitCode 1
Check 'agy: a SUCCESS result with a non-zero exit is not done' ($o.kind -eq 'failed') "$($o.kind) $($o.reason)"
$o = Invoke-AgyScenario 'agy-denied'
Check 'agy: a SUCCESS result listing denied_actions -> needs-input "denied Edit", agy''s display name, as a Claude run''s denial' (
    $o.kind -eq 'needs-input' -and $o.reason -eq 'denied Edit' -and (@($o.denied) -join ',') -eq 'Edit' -and $o.turns -eq 7 -and $null -eq $o.durationMs) "$($o.kind) $($o.reason) $(@($o.denied) -join ',')"
$o = Invoke-AgyScenario 'agy-error' -StdErr "error: conversation `"x`" not found" -ExitCode 1
Check 'agy: an ERROR result -> failed, with the result''s own error' (
    $o.kind -eq 'failed' -and $o.reason -like 'conversation "*" not found' -and $agyState.Failed -like 'conversation*not found') "$($o.kind) $($o.reason)"
$o = Invoke-AgyScenario 'agy-timeout' -StdErr "error: print timeout`nAGY_ERROR: {`"short_error`":`"deadline exceeded`",`"status`":`"DEADLINE_EXCEEDED`",`"retryable`":false,`"reason`":`"print_timeout`"}" -ExitCode 3
Check 'agy: --print-timeout -> failed "timed out", an unfinished tool step counted as nothing' (
    $o.kind -eq 'failed' -and $o.reason -eq 'timed out' -and $agyState.Tools.Count -eq 0) "$($o.kind) $($o.reason)"
$o = Invoke-AgyScenario '' -StdErr "error: something broke`nAGY_ERROR: {`"short_error`":`"the model refused`",`"status`":`"INTERNAL`",`"retryable`":false,`"reason`":`"model`"}" -ExitCode 1
Check 'agy: no result at all, the AGY_ERROR line''s short_error is the reason' ($o.kind -eq 'failed' -and $o.reason -eq 'the model refused') "$($o.kind) $($o.reason)"
$o = Invoke-AgyScenario '' -StdErr 'error: could not start' -ExitCode 1
Check 'agy: no result and no AGY_ERROR, stderr''s first line is the reason' ($o.kind -eq 'failed' -and $o.reason -eq 'error: could not start') "$($o.kind) $($o.reason)"
$o = Invoke-AgyScenario '' -ExitCode 137
Check 'agy: nothing said at all -> failed with the exit code' ($o.kind -eq 'failed' -and $o.reason -eq 'no result (exit 137)') "$($o.kind) $($o.reason)"
$o = Invoke-AgyScenario '' -StdErr 'error: Post "https://x": read tcp: connection reset by peer' -ExitCode 1
Check 'agy: a dropped connection -> network, to be tried again' ($o.kind -eq 'network' -and $o.reason -like 'network:*') "$($o.kind) $($o.reason)"
$stopSt = New-ChatqRunState
$o = Get-ChatqAgyOutcome $stopSt ([pscustomobject]@{ ExitCode = 1; StdErr = ''; Stopped = 'timeout' })
Check 'agy: a run chatq stopped -> failed with why' ($o.kind -eq 'failed' -and $o.reason -eq 'timeout') "$($o.kind) $($o.reason)"
$o = Invoke-AgyScenario '' -Extra @('not json', '{"event":"future_event","x":1}', '{"event":"step_update","step_update":{"state":"DONE","step_type":"surprise"}}',
    '{"event":"result","result":{"status":"SUCCESS","response":"Shall I go on?\n","num_turns":2}}')
Check 'agy: a line that is no JSON, an event or a step type not seen yet is passed over; a reply ending on a question asks' (
    $o.kind -eq 'done' -and $o.asks -and $o.turns -eq 2 -and $null -eq $o.durationMs) "$($o.kind) $($o.asks)"

# the prompt reached the chat: a USER_INPUT step in agy's own transcript
$agyT = Join-Path $sb 'agy-landed.jsonl'
$agyNow = (Get-Date).ToUniversalTime()
$agyStep = { param($Type, $Content, $At) (@{ step_index = 0; source = 'USER_EXPLICIT'; type = $Type; status = 'DONE'; created_at = $At.ToString('o'); content = $Content } | ConvertTo-Json -Compress) }
[System.IO.File]::WriteAllText($agyT, ((& $agyStep 'USER_INPUT' "<USER_REQUEST>`n/plan rename the module`n</USER_REQUEST>`n<ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>" $agyNow.AddSeconds(-30)) + "`n" +
        (& $agyStep 'PLANNER_RESPONSE' 'rename the module' $agyNow.AddSeconds(-29)) + "`n"), $utf8)
Check 'agy: a USER_INPUT step with the prompt, written since the run began, has landed (its /plan and wrapper read through)' (
    (Test-ChatqPromptLanded $agyT 'rename the module' $agyNow.AddMinutes(-1) 'antigravity')) ''
Check 'agy: a prompt only before the run began, a different prompt, or no file, has not landed' (
    -not (Test-ChatqPromptLanded $agyT 'rename the module' $agyNow 'antigravity') -and -not (Test-ChatqPromptLanded $agyT 'something else' $agyNow.AddMinutes(-1) 'antigravity') -and
    -not (Test-ChatqPromptLanded (Join-Path $sb 'agy-none.jsonl') 'rename the module' $agyNow.AddMinutes(-1) 'antigravity') -and
    -not (Test-ChatqPromptLanded $agyT 'rename the module' $agyNow.AddMinutes(-1) 'claude')) ''
Remove-Item -LiteralPath $agyT -Force -EA SilentlyContinue
