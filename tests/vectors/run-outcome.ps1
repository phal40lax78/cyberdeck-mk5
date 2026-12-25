# tests/vectors/run-outcome.ps1: native/vectors/run-outcome.json.
# What a Claude, Codex or Antigravity run's outcome is once it has ended,
# read from the run's stream state, its process and what it left on disk:
# Get-ChatqRunOutcome and what it adds to the probe's Get-ChatqClaudeOutcome
# (src/queue.ps1) - the hook denials (Find-ChatqHookDenials), the phone's
# answers (Close-ChatqPermitRun, stood in for), the permit start failure
# (Test-ChatqPermitStartFailed) and the cut-off note (Get-ChatqRunCutOff). Three
# kinds, on input.kind:
#
#   run     the real Get-ChatqRunOutcome over a stream (input.stream: a
#           tests/fixtures/stream file, or lines), a process (input.proc:
#           exitCode, stderr, stopped), a permit (input.permit: refused,
#           noAnswer, seen - none for no permit) and the world below. The
#           answer is the outcome: the thirteen fields every outcome has, and
#           note, youDenied, hookDenied and permitFailed where the outcome has
#           them; or threw.
#   hook    the real Find-ChatqHookDenials: the ids found, sorted ordinally
#           (a hashtable has no order).
#   cutoff  the real Get-ChatqRunCutOff: what it says, in order.
#
# The world, every kind: the zone Korea Standard Time (+9, so a UTC stamp read
# as local time is wrong by hours), the clock at input.now, and under a folder
# of its own input.files - each {rel, text, at}, written whole as UTF-8 with no
# mark of its own and its write time set to the UTC stamp at. input.log is the
# run's log (Launch.LogPath), input.path the chat's transcript (Job.path), either
# null for none, input.runAt the launch's RunAt, null for none. A file whose
# {dir} is true is a folder. No PowerShell throws for a case but where the
# answer says threw: the message is not compared.

$script:NvRoNow = '2026-10-15T03:00:00.0000000Z'
$script:NvRoZone = 'Korea Standard Time'
$script:NvRoOff = 540
$script:NvRoLog = 'logs/run1.jsonl'
$script:NvRoChat = 'chats/s1.jsonl'
$script:NvRoSub = 'chats/s1/subagents'
$script:NvRoWf = 'chats/s1/workflows'
$script:NvRoHook = 'PreToolUse:Bash hook error: Blocked: no rm'

function Get-NvRoStamp([double]$Seconds = 0) {
    # the case's clock, $Seconds on: a UTC 'o' stamp
    $t = [datetime]::Parse($script:NvRoNow, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
    return $t.AddTicks([long]($Seconds * 10000000)).ToString('o')
}

function ConvertTo-NvRoDate([string]$Stamp) {
    if (-not $Stamp) { return $null }
    return [datetime]::Parse($Stamp, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
}

# --- lines ------------------------------------------------------------------------
function New-NvRoJson($Obj) { return (ConvertTo-NvJson $Obj -Compress) }

function New-NvRoInit([string]$Permit = '') {
    $o = [ordered]@{ type = 'system'; subtype = 'init'; session_id = 's1'; model = 'claude-fake-1'; permissionMode = 'default' }
    if ($Permit) { $o['mcp_servers'] = @([ordered]@{ name = 'chatqpermit'; status = $Permit }) }
    return (New-NvRoJson $o)
}

function New-NvRoDenial {
    param($Name = 'Bash', $Id = 'toolu_a', $Command = $null, $Path = $null)
    $ti = [ordered]@{}
    if ($null -ne $Command) { $ti['command'] = $Command }
    if ($null -ne $Path) { $ti['file_path'] = $Path }
    return [ordered]@{ tool_name = $Name; tool_use_id = $Id; tool_input = $ti }
}

function New-NvRoResult {
    param($Result = 'All done.', $Denials = @(), [string]$Subtype = 'success', $IsError = $false, $Extra = $null)
    $o = [ordered]@{ type = 'result'; subtype = $Subtype; is_error = $IsError; num_turns = 2; result = $Result; session_id = 's1'
        permission_denials = @($Denials); duration_ms = 1200; total_cost_usd = 0.0123 }
    if ($Extra) { foreach ($k in $Extra.Keys) { $o[$k] = $Extra[$k] } }
    return (New-NvRoJson $o)
}

function New-NvRoUser($Content) {
    return (New-NvRoJson ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = $Content } }))
}

function New-NvRoToolResult($Id, $Content, [string]$Type = 'tool_result') {
    return [ordered]@{ type = $Type; tool_use_id = $Id; content = $Content; is_error = $true }
}

function New-NvRoDeny($Id, $Content = $null) {
    # a user line holding one tool result: a hook's deny by default
    if ($null -eq $Content) { $Content = $script:NvRoHook }
    return (New-NvRoUser @((New-NvRoToolResult $Id $Content)))
}

function New-NvRoPermitDenied([string]$Name) {
    return (New-NvRoJson ([ordered]@{ type = 'system'; subtype = 'permission_denied'; tool_name = $Name; tool_use_id = 'x'; message = 'denied' }))
}

function New-NvRoStart($Result, $At = $null, [string]$Entry = 'sdk-cli') {
    # a transcript line holding a start's tool result
    $r = [ordered]@{ parentUuid = 'p1'; type = 'user'
        message = [ordered]@{ role = 'user'; content = @([ordered]@{ tool_use_id = 'toolu_bg'; type = 'tool_result'; content = 'launched' }) }
        toolUseResult = $Result }
    if ($null -ne $At) { $r['timestamp'] = $At }
    $r['sessionId'] = 's1'
    if ($Entry) { $r['entrypoint'] = $Entry }
    return (New-NvRoJson $r)
}

function New-NvRoWorkflow {
    param([string]$Id = 'w1', $Name = 'away-run', $Run = 'wf_1', $At = (Get-NvRoStamp -1200), [string]$Entry = 'sdk-cli')
    $r = [ordered]@{ status = 'async_launched'; taskId = $Id; taskType = 'local_workflow' }
    if ($null -ne $Name) { $r['workflowName'] = $Name }
    if ($null -ne $Run) { $r['runId'] = $Run }
    return (New-NvRoStart $r $At $Entry)
}

function New-NvRoAgent {
    param([string]$Id = 'a1', $Desc = 'review the diff', $At = (Get-NvRoStamp -1200), [string]$Entry = 'sdk-cli')
    $r = [ordered]@{ status = 'async_launched'; agentId = $Id }
    if ($null -ne $Desc) { $r['description'] = $Desc }
    return (New-NvRoStart $r $At $Entry)
}

function New-NvRoShell([string]$Id = 'b1') {
    return (New-NvRoStart ([ordered]@{ backgroundTaskId = $Id }) (Get-NvRoStamp -1200))
}

function New-NvRoNote([string]$Id) {
    return (New-NvRoJson ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'
                content = "<task-notification>`n<task-id>$Id</task-id>`n<status>completed</status>`n</task-notification>" }; timestamp = (Get-NvRoStamp -600) }))
}

function New-NvRoStop([string]$Id) {
    return (New-NvRoStart ([ordered]@{ task_id = $Id; task_type = 'local_agent'; message = 'stopped' }) (Get-NvRoStamp -600))
}

function New-NvRoMsg([string]$Role, $Stop) {
    return (New-NvRoJson ([ordered]@{ type = $Role; message = [ordered]@{ role = $Role; stop_reason = $Stop
                content = @([ordered]@{ type = 'text'; text = 'x' }) }; timestamp = (Get-NvRoStamp -300) }))
}

# --- case builders ------------------------------------------------------------------
function New-NvRoFile {
    # a file: its lines (a newline after each) or its text as it is, written $Ago seconds before now
    param([string]$Rel, $Lines = $null, [double]$Ago = 600, $Text = $null)
    $t = if ($null -ne $Text) { [string]$Text } else { (@($Lines) -join "`n") + "`n" }
    return [ordered]@{ rel = $Rel; text = $t; at = (Get-NvRoStamp (-$Ago)) }
}

function New-NvRoDir([string]$Rel) { return [ordered]@{ rel = $Rel; dir = $true } }

function New-NvRoStream([string[]]$Lines) { return [ordered]@{ lines = @($Lines) } }
function New-NvRoFx([string]$Name) { return [ordered]@{ fixture = $Name } }

function New-NvRoProc($Exit = 0, $StdErr = '', $Stopped = $null) {
    $p = [ordered]@{ exitCode = $Exit; stderr = $StdErr }
    if ($Stopped) { $p['stopped'] = $Stopped }
    return $p
}

function New-NvRoPermit($Refused = @(), $NoAnswer = @(), [int]$Seen = 1) {
    return [ordered]@{ refused = @($Refused); noAnswer = @($NoAnswer); seen = $Seen }
}

function New-NvRoCase {
    param([string]$Kind, [string]$Name, $Over = $null)
    $in = [ordered]@{ kind = $Kind; zone = $script:NvRoZone; utcOffsetMinutes = $script:NvRoOff; now = $script:NvRoNow
        runAt = (Get-NvRoStamp -1800); path = $script:NvRoChat; log = $script:NvRoLog; files = @()
        provider = 'claude'; stream = (New-NvRoStream @()); proc = (New-NvRoProc); permit = $null }
    if ($Over) { foreach ($k in $Over.Keys) { $in[$k] = $Over[$k] } }
    return [ordered]@{ name = "${Kind}: $Name"; input = $in }
}

# --- the answers ------------------------------------------------------------------------
function Write-NvRoWorld($In, [string]$Dir) {
    foreach ($f in @($In.files)) {
        $p = Join-Path $Dir ([string]$f.rel)
        if (Get-NvHas $f 'dir') { $null = New-Item -ItemType Directory -Path $p -Force; continue }
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
        [IO.File]::WriteAllText($p, [string]$f.text, $script:NvUtf8)
        [IO.File]::SetLastWriteTimeUtc($p, (ConvertTo-NvRoDate ([string]$f.at)).ToUniversalTime())
    }
}

function New-NvRoState($In) {
    $st = New-ChatqRunState
    $lines = if (Get-NvHas $In.stream 'fixture') { @(Get-NvStreamStateFixture ([string]$In.stream.fixture)) } else { @($In.stream.lines | ForEach-Object { [string]$_ }) }
    foreach ($l in $lines) {
        if ($In.provider -ceq 'codex') { Update-ChatqCodexState $st $l }
        elseif ($In.provider -ceq 'antigravity') { Update-ChatqAgyState $st $l }
        elseif ($In.provider -ceq 'copilotcli') { Update-ChatqCopilotCliState $st $l }
        else { Update-ChatqClaudeState $st $l }
    }
    return $st
}

function Get-NvRoPath($In, [string]$Dir, [string]$Key) {
    if ($null -eq $In.$Key) { return $null }
    return (Join-Path $Dir ([string]$In.$Key))
}

function ConvertTo-NvRoOutcome($O) {
    $str = { param($v) if ($null -eq $v) { $null } elseif ($v -is [datetime]) { $v.ToUniversalTime().ToString('o') } else { [string]$v } }
    $r = [ordered]@{
        kind = [string]$O.kind; reason = (& $str $O.reason); excerpt = [string]$O.excerpt; asks = [bool]$O.asks
        denied = @($O.denied | ForEach-Object { [string]$_ })
        turns = $O.turns; durationMs = $O.durationMs; costUsd = $O.costUsd; model = $O.model
        resetsAt = (& $str $O.resetsAt); limitType = (& $str $O.limitType); assistant = $O.assistant; detail = (& $str $O.detail)
    }
    if ($null -ne $O.PSObject.Properties['note']) { $r['note'] = (& $str $O.note) }
    foreach ($k in 'youDenied', 'hookDenied') {
        if ($null -ne $O.PSObject.Properties[$k]) { $r[$k] = @($O.$k | ForEach-Object { [string]$_ }) }
    }
    if ($null -ne $O.PSObject.Properties['permitFailed']) { $r['permitFailed'] = [bool]$O.permitFailed }
    return $r
}

function Get-NvRoAnswer($In, [string]$Name) {
    $dir = Enter-NvData $Name
    Write-NvRoWorld $In $dir
    $script:ChatAgentDoneCache = @{}
    $box = @{ out = $null; threw = $false }
    $log = Get-NvRoPath $In $dir 'log'
    $path = Get-NvRoPath $In $dir 'path'
    $since = ConvertTo-NvRoDate ([string]$In.runAt)
    Use-NvCulture 'en-US' { Use-NvTimeZone $script:NvRoZone { Use-NvClock ([string]$In.now) {
                try {
                    $st = New-NvRoState $In
                    $local = if ($since) { $since.ToLocalTime() } else { $null }
                    switch ([string]$In.kind) {
                        'run' {
                            $proc = [pscustomobject]@{ ExitCode = [int]$In.proc.exitCode; StdErr = [string]$In.proc.stderr
                                Stopped = $(if (Get-NvHas $In.proc 'stopped') { [string]$In.proc.stopped } else { $null }); Pid = 4242 }
                            $launch = [pscustomobject]@{ Provider = [string]$In.provider; Mode = $(if (Get-NvHas $In 'mode') { [string]$In.mode } else { 'default' }); LogPath = $log; RunAt = $local }
                            $job = [pscustomobject]@{ path = $path }
                            $permit = $null
                            $closed = $null
                            if ($In.permit) {
                                $seen = @{}
                                for ($i = 0; $i -lt [int]$In.permit.seen; $i++) { $seen["s$i"] = $true }
                                $permit = [pscustomobject]@{ Seen = $seen }
                                $closed = [pscustomobject]@{ Refused = @($In.permit.refused | ForEach-Object { [string]$_ }); NoAnswer = @($In.permit.noAnswer | ForEach-Object { [string]$_ }) }
                            }
                            # the phone's answers are the permit vector's: stood in for here
                            function Close-ChatqPermitRun { param($Job, $Permit) return $closed }
                            $box.out = ConvertTo-NvRoOutcome (Get-ChatqRunOutcome $job $launch $st $proc $permit)
                        }
                        'hook' {
                            $ids = @(Find-ChatqHookDenials $st $log $path $local | ForEach-Object { [string]$_ })
                            [Array]::Sort($ids, [StringComparer]::Ordinal)
                            $box.out = $ids
                        }
                        'cutoff' { $box.out = @(Get-ChatqRunCutOff $path $local | ForEach-Object { [string]$_ }) }
                        default { throw "no run-outcome kind '$($In.kind)'" }
                    }
                }
                catch {
                    if ($_.Exception.Message -like 'no run-outcome kind*') { throw }
                    $box.threw = $true
                }
            } } }
    return [ordered]@{ threw = $box.threw; result = $box.out }
}

Register-NvVector -Name 'run-outcome' -About 'What a Claude, Codex or Antigravity run''s outcome is once it has ended (src/queue.ps1: Get-ChatqRunOutcome, Find-ChatqHookDenials, Get-ChatqRunCutOff; src/permit.ps1: Test-ChatqPermitStartFailed), in Korea Standard Time with the clock at input.now. kind run: the real Get-ChatqRunOutcome over a stream state (a fixture of tests/fixtures/stream, or lines), a process, the phone''s answers (Close-ChatqPermitRun stood in for) and the run''s files: the outcome with its thirteen fields and note, youDenied, hookDenied and permitFailed where it has them, or threw. kind hook: the real Find-ChatqHookDenials, the ids found, sorted. kind cutoff: the real Get-ChatqRunCutOff, in order. The files are input.files, each {rel, text, at} (a UTC write time) or {rel, dir}, under a folder the runner makes; input.mode is the launch''s, default when absent. input.log and input.path name the run''s log and the chat''s transcript in it, and runAt the launch.' -Cases {
    $T = $script:NvRoHook
    $init = New-NvRoInit
    $dA = New-NvRoDenial 'Bash' 'toolu_a' 'rm x'
    $dB = New-NvRoDenial 'Write' 'toolu_b' $null 'C:\work\note.txt'
    $res2 = New-NvRoStream @($init, (New-NvRoResult -Denials @($dA, $dB)))
    $resA = New-NvRoStream @($init, (New-NvRoResult -Denials @($dA)))
    $log = $script:NvRoLog
    $sub = $script:NvRoSub

    # --- hook: the log ---
    New-NvRoCase 'hook' 'one id in the log' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a')))) })
    New-NvRoCase 'hook' 'both ids in the log' ([ordered]@{ stream = $res2; files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_b'), (New-NvRoDeny 'toolu_a')))) })
    New-NvRoCase 'hook' 'one of two ids in the log' ([ordered]@{ stream = $res2; files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_b')))) })
    New-NvRoCase 'hook' 'two ids in one line' ([ordered]@{ stream = $res2; files = @((New-NvRoFile $log @((New-NvRoUser @((New-NvRoToolResult 'toolu_a' $T), (New-NvRoToolResult 'toolu_b' $T)))))) })
    New-NvRoCase 'hook' 'the same id twice' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a'), (New-NvRoDeny 'toolu_a')))) })
    New-NvRoCase 'hook' 'no log at all' ([ordered]@{ stream = $resA; log = $null })
    New-NvRoCase 'hook' 'a log that is not there' ([ordered]@{ stream = $resA })
    New-NvRoCase 'hook' 'a log that is a folder' ([ordered]@{ stream = $resA; files = @((New-NvRoDir $log)) })
    New-NvRoCase 'hook' 'a log with nothing in it' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log -Text '')) })
    New-NvRoCase 'hook' 'no result in the stream' ([ordered]@{ stream = (New-NvRoStream @($init)); files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a')))) })
    New-NvRoCase 'hook' 'a result with no denials' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult))); files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a')))) })
    New-NvRoCase 'hook' 'a denial with no id' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Denials @((New-NvRoDenial 'Bash' $null 'ls'))))); files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a')))) })
    New-NvRoCase 'hook' 'a denial that is a single object' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Extra ([ordered]@{ permission_denials = $dA })))); files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a')))) })
    New-NvRoCase 'hook' 'null among the denials' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Extra ([ordered]@{ permission_denials = @($null, $dA, 0) })))); files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a')))) })
    New-NvRoCase 'hook' 'an id of 0 is no id' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Denials @((New-NvRoDenial 'Bash' 0 'ls'))))); files = @((New-NvRoFile $log @((New-NvRoDeny 0)))) })
    New-NvRoCase 'hook' 'a number for an id' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Denials @((New-NvRoDenial 'Bash' 5 'ls'))))); files = @((New-NvRoFile $log @((New-NvRoDeny 5)))) })

    # --- hook: what a result says ---
    $oneText = { param($Text, $Content) New-NvRoCase 'hook' $Text ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a' $Content)))) }) }
    & $oneText 'a permission rule''s own words' 'Permission for this tool use was denied.'
    & $oneText 'Error: before the hook words' 'Error: PreToolUse:Bash hook error: Blocked'
    & $oneText 'only the hook words' 'PreToolUse:Bash hook error'
    & $oneText 'the hook words in capitals after the colon' 'Error: PreToolUse:Bash HOOK ERROR: x'
    & $oneText 'a hook name with a colon in it' 'PreToolUse:mcp:server:tool hook error: x'
    & $oneText 'a space after the colon' 'PreToolUse: Bash hook error'
    & $oneText 'two spaces before hook' 'PreToolUse:Bash  hook error'
    & $oneText 'a tab before hook' "PreToolUse:Bash`thook error"
    & $oneText 'leading blank' ' PreToolUse:Bash hook error'
    & $oneText 'the words on the second line' "blocked`nPreToolUse:Bash hook error"
    & $oneText 'Error: twice' 'Error: Error: PreToolUse:Bash hook error'
    & $oneText 'error in lower case before' 'error: PreToolUse:Bash hook error'
    & $oneText 'ERROR: in capitals before' 'ERROR: PreToolUse:Bash hook error'
    & $oneText 'the colon of the prefix missing' 'PreToolUse Bash hook error'
    & $oneText 'empty text' ''
    & $oneText 'a list of text blocks, the hook first' @([ordered]@{ type = 'text'; text = 'PreToolUse:Bash hook error: x' }, [ordered]@{ type = 'text'; text = 'more' })
    & $oneText 'a list of text blocks, the hook second' @([ordered]@{ type = 'text'; text = 'first' }, [ordered]@{ type = 'text'; text = 'PreToolUse:Bash hook error: x' })
    & $oneText 'a list with a block of another type first' @([ordered]@{ type = 'image'; text = 'no' }, [ordered]@{ type = 'text'; text = 'PreToolUse:Bash hook error: x' })
    & $oneText 'a list with a block of type TEXT' @([ordered]@{ type = 'TEXT'; text = 'PreToolUse:Bash hook error: x' })
    & $oneText 'a single text block' ([ordered]@{ type = 'text'; text = 'PreToolUse:Bash hook error: x' })
    & $oneText 'a list of plain strings' @('PreToolUse:Bash hook error: x')
    & $oneText 'a list with a number' @(7, [ordered]@{ type = 'text'; text = 'PreToolUse:Bash hook error: x' })
    New-NvRoCase 'hook' 'a result with no content' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @([ordered]@{ type = 'tool_result'; tool_use_id = 'toolu_a'; note = 'PreToolUse:' }))))) })
    New-NvRoCase 'hook' 'a result whose content is null' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @([ordered]@{ type = 'tool_result'; tool_use_id = 'toolu_a'; content = $null; note = 'PreToolUse:' }))))) })
    New-NvRoCase 'hook' 'a block of the type Tool_Result' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @((New-NvRoToolResult 'toolu_a' $T 'Tool_Result')))))) })
    New-NvRoCase 'hook' 'a block of another type' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @((New-NvRoToolResult 'toolu_a' $T 'text')))))) })
    New-NvRoCase 'hook' 'a message that is a string' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoJson ([ordered]@{ type = 'user'; message = "PreToolUse:Bash hook error toolu_a" }))))) })
    New-NvRoCase 'hook' 'a message that is a list of one' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoJson ([ordered]@{ type = 'user'; message = @([ordered]@{ role = 'user'; content = @((New-NvRoToolResult 'toolu_a' $T)) }) }))))) })
    New-NvRoCase 'hook' 'a message that is a list of two' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoJson ([ordered]@{ type = 'user'; message = @([ordered]@{ role = 'user'; content = @((New-NvRoToolResult 'toolu_a' $T)) }, 1) }))))) })
    New-NvRoCase 'hook' 'a content of two plain strings' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @([ordered]@{ type = 'tool_result'; tool_use_id = 'toolu_a'; content = @($T, $T) }))))) })
    New-NvRoCase 'hook' 'a content of an empty list' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @([ordered]@{ type = 'tool_result'; tool_use_id = 'toolu_a'; content = @(); note = 'PreToolUse:' }))))) })
    New-NvRoCase 'hook' 'a type that is a list of one' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @([ordered]@{ type = @('tool_result'); tool_use_id = 'toolu_a'; content = $T }))))) })
    New-NvRoCase 'hook' 'an id that is a list of one' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @([ordered]@{ type = 'tool_result'; tool_use_id = @('toolu_a'); content = $T }))))) })
    New-NvRoCase 'hook' 'an id that is a list of two' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @([ordered]@{ type = 'tool_result'; tool_use_id = @('toolu_a', 'x'); content = $T }))))) })
    New-NvRoCase 'hook' 'a text block whose text is a list of two' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a' @([ordered]@{ type = 'text'; text = @('PreToolUse:Bash hook error', 'b') }))))) })
    New-NvRoCase 'hook' 'a content that is a string'([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoJson ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = "PreToolUse:Bash hook error toolu_a" } }))))) })
    New-NvRoCase 'hook' 'a content that is one block' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoJson ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = (New-NvRoToolResult 'toolu_a' $T) } }))))) })
    New-NvRoCase 'hook' 'a line that is a list' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log -Text "[`"PreToolUse:Bash hook error toolu_a`"]`n")) })
    New-NvRoCase 'hook' 'a line that is a string' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log -Text "`"PreToolUse:Bash hook error toolu_a`"`n")) })
    New-NvRoCase 'hook' 'a line that is not JSON' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log -Text "PreToolUse:Bash hook error toolu_a`n" )) })
    New-NvRoCase 'hook' 'a bad line, then a good one' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @('{"x":PreToolUse:toolu_a', (New-NvRoDeny 'toolu_a')))) })

    # --- hook: ids ---
    New-NvRoCase 'hook' 'an id in other letters is not on the line' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoDeny 'TOOLU_A')))) })
    New-NvRoCase 'hook' 'an id in other letters, named by the line' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @((New-NvRoToolResult 'TOOLU_A' ($T + ' toolu_a'))))))) })
    New-NvRoCase 'hook' 'an id that only contains the one asked for' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_ab')))) })
    New-NvRoCase 'hook' 'an id on the line but not of the result' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @((New-NvRoToolResult 'toolu_z' ($T + ' toolu_a'))))))) })
    New-NvRoCase 'hook' 'the line holds the hook words and a result of another id' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoUser @((New-NvRoToolResult 'toolu_a' 'fine'), (New-NvRoToolResult 'toolu_z' $T)))))) })
    New-NvRoCase 'hook' 'one result with no id, one with' ([ordered]@{ stream = $res2; files = @((New-NvRoFile $log @((New-NvRoUser @([ordered]@{ type = 'tool_result'; content = $T }, (New-NvRoToolResult 'toolu_b' $T)))))) })
    New-NvRoCase 'hook' 'a prefilter word of another case' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a' 'pretooluse:Bash hook error')))) })

    # --- hook: files, lines and marks ---
    New-NvRoCase 'hook' 'a mark at the start of the file' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log -Text ([string][char]0xFEFF + (New-NvRoDeny 'toolu_a') + "`n"))) })
    New-NvRoCase 'hook' 'a mark at the start of a later line' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log -Text ('{"type":"system"}' + "`n" + [string][char]0xFEFF + (New-NvRoDeny 'toolu_a') + "`n"))) })
    New-NvRoCase 'hook' 'lines ending in CR LF' ([ordered]@{ stream = $res2; files = @((New-NvRoFile $log -Text ((New-NvRoDeny 'toolu_a') + "`r`n" + (New-NvRoDeny 'toolu_b') + "`r`n"))) })
    New-NvRoCase 'hook' 'lines ending in CR alone' ([ordered]@{ stream = $res2; files = @((New-NvRoFile $log -Text ((New-NvRoDeny 'toolu_a') + "`r" + (New-NvRoDeny 'toolu_b') + "`r"))) })
    New-NvRoCase 'hook' 'no newline at the end' ([ordered]@{ stream = $resA; files = @((New-NvRoFile $log -Text (New-NvRoDeny 'toolu_a'))) })
    New-NvRoCase 'hook' 'blank lines between' ([ordered]@{ stream = $res2; files = @((New-NvRoFile $log -Text ("`n`n" + (New-NvRoDeny 'toolu_a') + "`n`n`n" + (New-NvRoDeny 'toolu_b')))) })

    # --- hook: the chat's subagent transcripts ---
    $dn = New-NvRoDeny 'toolu_a'
    New-NvRoCase 'hook' 'a subagent file written after the start' ([ordered]@{ stream = $resA; files = @((New-NvRoFile "$sub/agent-a1.jsonl" @($dn) 600)) })
    New-NvRoCase 'hook' 'a subagent file written before the start' ([ordered]@{ stream = $resA; files = @((New-NvRoFile "$sub/agent-a1.jsonl" @($dn) 3600)) })
    New-NvRoCase 'hook' 'a subagent file written the second the run began' ([ordered]@{ stream = $resA; files = @((New-NvRoFile "$sub/agent-a1.jsonl" @($dn) 1800)) })
    New-NvRoCase 'hook' 'a subagent file written a second before the run began' ([ordered]@{ stream = $resA; files = @((New-NvRoFile "$sub/agent-a1.jsonl" @($dn) 1801)) })
    New-NvRoCase 'hook' 'a subagent file and no start' ([ordered]@{ stream = $resA; runAt = $null; files = @((New-NvRoFile "$sub/agent-a1.jsonl" @($dn) 86400)) })
    New-NvRoCase 'hook' 'a subagent file and no transcript' ([ordered]@{ stream = $resA; path = $null; files = @((New-NvRoFile "$sub/agent-a1.jsonl" @($dn) 600)) })
    New-NvRoCase 'hook' 'a subagent folder with a folder in it' ([ordered]@{ stream = $resA; files = @((New-NvRoFile "$sub/wf/deep/agent-a1.jsonl" @($dn) 600)) })
    New-NvRoCase 'hook' 'a subagent file named in capitals' ([ordered]@{ stream = $resA; files = @((New-NvRoFile "$sub/AGENT-A1.JSONL" @($dn) 600)) })
    New-NvRoCase 'hook' 'a subagent file that is not jsonl' ([ordered]@{ stream = $resA; files = @((New-NvRoFile "$sub/agent-a1.txt" @($dn) 600)) })
    New-NvRoCase 'hook' 'a subagent file that is a longer extension' ([ordered]@{ stream = $resA; files = @((New-NvRoFile "$sub/agent-a1.jsonl2" @($dn) 600)) })
    New-NvRoCase 'hook' 'the log and a subagent file, one id each' ([ordered]@{ stream = $res2; files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a'))), (New-NvRoFile "$sub/agent-a1.jsonl" @((New-NvRoDeny 'toolu_b')) 600)) })
    New-NvRoCase 'hook' 'two subagent files, one id each' ([ordered]@{ stream = $res2; files = @((New-NvRoFile "$sub/agent-a1.jsonl" @((New-NvRoDeny 'toolu_a')) 600), (New-NvRoFile "$sub/agent-b2.jsonl" @((New-NvRoDeny 'toolu_b')) 600)) })
    New-NvRoCase 'hook' 'two subagent files, one old' ([ordered]@{ stream = $res2; files = @((New-NvRoFile "$sub/agent-a1.jsonl" @((New-NvRoDeny 'toolu_a')) 600), (New-NvRoFile "$sub/agent-b2.jsonl" @((New-NvRoDeny 'toolu_b')) 7200)) })
    New-NvRoCase 'hook' 'a subagent file that is a folder' ([ordered]@{ stream = $resA; files = @((New-NvRoDir "$sub/agent-a1.jsonl")) })
    New-NvRoCase 'hook' 'a chat of another name' ([ordered]@{ stream = $resA; path = 'chats/other.jsonl'; files = @((New-NvRoFile "$sub/agent-a1.jsonl" @($dn) 600)) })

    # --- cutoff ---
    $wf = New-NvRoWorkflow
    $ag = New-NvRoAgent
    $chat = $script:NvRoChat
    $rec = "$($script:NvRoWf)/wf_1.json"
    New-NvRoCase 'cutoff' 'no transcript named' ([ordered]@{ path = $null })
    New-NvRoCase 'cutoff' 'a transcript that is not there' ([ordered]@{ })
    New-NvRoCase 'cutoff' 'a transcript with nothing started' ([ordered]@{ files = @((New-NvRoFile $chat @('{"type":"user"}'))) })
    New-NvRoCase 'cutoff' 'a transcript that is a folder' ([ordered]@{ files = @((New-NvRoDir $chat)) })
    New-NvRoCase 'cutoff' 'a workflow with no record' ([ordered]@{ files = @((New-NvRoFile $chat @($wf))) })
    New-NvRoCase 'cutoff' 'a workflow that no print run started' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Entry 'claude-vscode')))) })
    New-NvRoCase 'cutoff' 'a workflow of an entrypoint in capitals' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Entry 'SDK-CLI')))) })
    New-NvRoCase 'cutoff' 'a workflow with no entrypoint' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Entry '')))) })
    New-NvRoCase 'cutoff' 'a workflow with a record that says killed' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"killed","steps":[]}')) })
    New-NvRoCase 'cutoff' 'a workflow with a record that says completed' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"completed","steps":[]}')) })
    New-NvRoCase 'cutoff' 'a workflow with a record that says failed' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"failed"}')) })
    New-NvRoCase 'cutoff' 'a workflow with a record that says running' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"running"}')) })
    New-NvRoCase 'cutoff' 'a record that says KILLED' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"KILLED"}')) })
    New-NvRoCase 'cutoff' 'a record that says Killed' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"Killed"}')) })
    New-NvRoCase 'cutoff' 'a record with a space after the colon' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status": "completed"}')) })
    New-NvRoCase 'cutoff' 'a record with a step before the run''s status' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"steps":[{"status":"completed"}],"status":"killed"}')) })
    New-NvRoCase 'cutoff' 'a record with a step that says killed first' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"steps":[{"status":"killed"}],"status":"completed"}')) })
    New-NvRoCase 'cutoff' 'a record with a state, not a status' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"state":"completed"}')) })
    New-NvRoCase 'cutoff' 'a record with an empty status' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":""}')) })
    New-NvRoCase 'cutoff' 'a record with a status of digits' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"4"}')) })
    New-NvRoCase 'cutoff' 'a record with a status of an underscore word' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"timed_out"}')) })
    New-NvRoCase 'cutoff' 'a record with a mark at its start' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text ([string][char]0xFEFF + '{"status":"completed"}'))) })
    New-NvRoCase 'cutoff' 'an empty record' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '')) })
    New-NvRoCase 'cutoff' 'a record that is a folder' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoDir $rec)) })
    New-NvRoCase 'cutoff' 'a record from before the start' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"completed"}' -Ago 7200)) })
    New-NvRoCase 'cutoff' 'a record a second before the start' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"completed"}' -Ago 1201)) })
    New-NvRoCase 'cutoff' 'a record a second and a little before the start' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"completed"}' -Ago 1201.001)) })
    New-NvRoCase 'cutoff' 'a record a little less than a second before the start' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"completed"}' -Ago 1200.999)) })
    New-NvRoCase 'cutoff' 'a record written when it started' ([ordered]@{ files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"completed"}' -Ago 1200)) })
    New-NvRoCase 'cutoff' 'a workflow with no timestamp and a stale record' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -At $null))), (New-NvRoFile $rec -Text '{"status":"completed"}' -Ago 864000)) })
    New-NvRoCase 'cutoff' 'a workflow with no run id' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Run $null)))) })
    New-NvRoCase 'cutoff' 'a workflow with no name' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Name $null)))) })
    New-NvRoCase 'cutoff' 'a workflow with no name and no run id' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Name $null -Run $null)))) })
    New-NvRoCase 'cutoff' 'a workflow with a long name' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Name ('a long name ' * 12))))) })
    New-NvRoCase 'cutoff' 'a workflow with a name of two lines' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Name "first line`n  second   line")))) })
    New-NvRoCase 'cutoff' 'a workflow with a name of 61 letters' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Name ('n' * 61))))) })
    New-NvRoCase 'cutoff' 'a workflow with a name of 60 letters' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Name ('n' * 60))))) })
    New-NvRoCase 'cutoff' 'a workflow with a blank name' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Name '   ')))) })
    New-NvRoCase 'cutoff' 'a run id with a dot in it' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Run 'wf_1.x'))), (New-NvRoFile "$($script:NvRoWf)/wf_1.x.json" -Text '{"status":"completed"}')) })
    New-NvRoCase 'cutoff' 'an agent with no transcript of its own' ([ordered]@{ files = @((New-NvRoFile $chat @($ag))) })
    New-NvRoCase 'cutoff' 'an agent that no print run started' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoAgent -Entry 'claude-vscode')))) })
    New-NvRoCase 'cutoff' 'an agent whose transcript ended its turn' ([ordered]@{ files = @((New-NvRoFile $chat @($ag)), (New-NvRoFile "$sub/agent-a1.jsonl" @((New-NvRoMsg 'assistant' 'end_turn')) 300)) })
    New-NvRoCase 'cutoff' 'an agent whose transcript stopped on a tool' ([ordered]@{ files = @((New-NvRoFile $chat @($ag)), (New-NvRoFile "$sub/agent-a1.jsonl" @((New-NvRoMsg 'assistant' 'tool_use')) 300)) })
    New-NvRoCase 'cutoff' 'an agent whose transcript ends on a user message' ([ordered]@{ files = @((New-NvRoFile $chat @($ag)), (New-NvRoFile "$sub/agent-a1.jsonl" @((New-NvRoMsg 'assistant' 'end_turn'), (New-NvRoMsg 'user' $null)) 300)) })
    New-NvRoCase 'cutoff' 'an agent whose transcript is from before its start' ([ordered]@{ files = @((New-NvRoFile $chat @($ag)), (New-NvRoFile "$sub/agent-a1.jsonl" @((New-NvRoMsg 'assistant' 'end_turn')) 3600)) })
    New-NvRoCase 'cutoff' 'an agent whose transcript is empty' ([ordered]@{ files = @((New-NvRoFile $chat @($ag)), (New-NvRoFile "$sub/agent-a1.jsonl" -Text '' -Ago 300)) })
    New-NvRoCase 'cutoff' 'an agent with no description' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoAgent -Desc $null)))) })
    New-NvRoCase 'cutoff' 'an agent with a long description' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoAgent -Desc ('describe ' * 20))))) })
    New-NvRoCase 'cutoff' 'an agent with an id of capitals' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoAgent -Id 'A1'))), (New-NvRoFile "$sub/agent-a1.jsonl" @((New-NvRoMsg 'assistant' 'end_turn')) 300)) })
    New-NvRoCase 'cutoff' 'a started workflow that ended by its notice' ([ordered]@{ files = @((New-NvRoFile $chat @($wf, (New-NvRoNote 'w1')))) })
    New-NvRoCase 'cutoff' 'a started agent that ended by its notice' ([ordered]@{ files = @((New-NvRoFile $chat @($ag, (New-NvRoNote 'a1')))) })
    New-NvRoCase 'cutoff' 'a started agent stopped by TaskStop' ([ordered]@{ files = @((New-NvRoFile $chat @($ag, (New-NvRoStop 'a1')))) })
    New-NvRoCase 'cutoff' 'a notice of another id' ([ordered]@{ files = @((New-NvRoFile $chat @($ag, (New-NvRoNote 'a2')))) })
    New-NvRoCase 'cutoff' 'a notice of the id in capitals' ([ordered]@{ files = @((New-NvRoFile $chat @($ag, (New-NvRoNote 'A1')))) })
    New-NvRoCase 'cutoff' 'a shell started in print mode' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoShell)))) })
    New-NvRoCase 'cutoff' 'a task of no kind' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoStart ([ordered]@{ status = 'async_launched'; taskId = 't1' }) (Get-NvRoStamp -1200))))) })
    New-NvRoCase 'cutoff' 'a start before the run began' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoAgent -At (Get-NvRoStamp -7200))))) })
    New-NvRoCase 'cutoff' 'a start the second the run began' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoAgent -At (Get-NvRoStamp -1800))))) })
    New-NvRoCase 'cutoff' 'a start a second before the run began' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoAgent -At (Get-NvRoStamp -1801))))) })
    New-NvRoCase 'cutoff' 'a start with no timestamp' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoAgent -At $null)))) })
    New-NvRoCase 'cutoff' 'a start before the run, and no run start' ([ordered]@{ runAt = $null; files = @((New-NvRoFile $chat @((New-NvRoAgent -At (Get-NvRoStamp -7200))))) })
    New-NvRoCase 'cutoff' 'a start of a time with an offset' ([ordered]@{ files = @((New-NvRoFile $chat @((New-NvRoAgent -At '2026-10-15T11:40:00.000+09:00')))) })
    New-NvRoCase 'cutoff' 'a start of a time in the local zone written as UTC' ([ordered]@{ runAt = (Get-NvRoStamp -3600); files = @((New-NvRoFile $chat @((New-NvRoAgent -At '2026-10-15T02:20:00.000Z')))) })
    New-NvRoCase 'cutoff' 'a workflow and an agent, in the order started' ([ordered]@{ files = @((New-NvRoFile $chat @($wf, $ag))) })
    New-NvRoCase 'cutoff' 'an agent and a workflow, in the order started' ([ordered]@{ files = @((New-NvRoFile $chat @($ag, $wf))) })
    New-NvRoCase 'cutoff' 'an agent started twice moves to the later place' ([ordered]@{ files = @((New-NvRoFile $chat @($ag, $wf, $ag))) })
    New-NvRoCase 'cutoff' 'one ended, two not' ([ordered]@{ files = @((New-NvRoFile $chat @($ag, $wf, (New-NvRoAgent -Id 'a2' -Desc 'second'), (New-NvRoNote 'a1')))) })
    New-NvRoCase 'cutoff' 'two workflows, one killed' ([ordered]@{ files = @((New-NvRoFile $chat @($wf, (New-NvRoWorkflow -Id 'w2' -Name 'second' -Run 'wf_2'))), (New-NvRoFile $rec -Text '{"status":"completed"}'), (New-NvRoFile "$($script:NvRoWf)/wf_2.json" -Text '{"status":"killed"}')) })
    New-NvRoCase 'cutoff' 'a transcript with a mark at its start' ([ordered]@{ files = @((New-NvRoFile $chat -Text ([string][char]0xFEFF + $wf + "`n"))) })
    New-NvRoCase 'cutoff' 'a transcript with lines ending in CR LF' ([ordered]@{ files = @((New-NvRoFile $chat -Text ($wf + "`r`n" + $ag + "`r`n"))) })
    New-NvRoCase 'cutoff' 'a transcript with lines ending in CR alone' ([ordered]@{ files = @((New-NvRoFile $chat -Text ($wf + "`r" + $ag + "`r"))) })
    New-NvRoCase 'cutoff' 'a start with a mark at the start of its line' ([ordered]@{ files = @((New-NvRoFile $chat -Text ('{"type":"system"}' + "`n" + [string][char]0xFEFF + $ag + "`n"))) })
    New-NvRoCase 'cutoff' 'a start in a line that is not JSON' ([ordered]@{ files = @((New-NvRoFile $chat -Text ('"async_launched" agentId' + "`n"))) })

    # --- run: each stream fixture ---
    $claudeFx = @(@('rejected', 1), @('weekly-synthetic', 1), @('legacy', 1), @('overloaded', 1), @('auth', 1), @('auth-403', 1), @('network', 1), @('error', 1), @('noresult', 1),
        @('overage-success', 0), @('maxturns', 0), @('asks', 0), @('denied', 0), @('plan', 0), @('watch-claude', 0))
    $codexFx = @(@('codex-limit', 1), @('codex-overload', 1), @('codex-capacity', 1), @('codex-5xx', 1), @('codex-auth', 1), @('codex-network', 1), @('codex-badrequest', 1),
        @('codex-done', 0), @('codex-retry-done', 0), @('watch-codex', 0))
    foreach ($fx in $claudeFx) { New-NvRoCase 'run' "fixture $($fx[0])" ([ordered]@{ stream = (New-NvRoFx $fx[0]); proc = (New-NvRoProc $fx[1]) }) }
    foreach ($fx in $codexFx) { New-NvRoCase 'run' "fixture $($fx[0]) (codex)" ([ordered]@{ provider = 'codex'; stream = (New-NvRoFx $fx[0]); proc = (New-NvRoProc $fx[1]) }) }
    New-NvRoCase 'run' 'codex, a usage limit on stderr only' ([ordered]@{ provider = 'codex'; stream = (New-NvRoStream @('{"type":"thread.started","thread_id":"t"}', '{"type":"turn.started"}')); proc = (New-NvRoProc 1 'ERROR: You have hit your usage limit. try again at Sep 21st, 2026 8:37 AM.') })
    New-NvRoCase 'run' 'codex, a usage limit with a relative time' ([ordered]@{ provider = 'codex'; stream = (New-NvRoStream @('{"type":"turn.started"}')); proc = (New-NvRoProc 1 'ERROR: You have hit your usage limit. try again in 2 hours.') })
    New-NvRoCase 'run' 'codex, a done turn that was stopped' ([ordered]@{ provider = 'codex'; stream = (New-NvRoFx 'codex-done'); proc = (New-NvRoProc 0 '' 'timeout') })
    New-NvRoCase 'run' 'codex, a done turn and a transcript with work cut off' ([ordered]@{ provider = 'codex'; stream = (New-NvRoFx 'codex-done'); files = @((New-NvRoFile $chat @($wf))) })
    $nvHeld = "ERROR thread-store conflict: thread 01a28214-6308-7e11-a993-12299f913da5 already has an active writer`nError: thread/resume: thread/resume failed: thread 01a28214-6308-7e11-a993-12299f913da5 already has an active writer (code -32600)"
    New-NvRoCase 'run' 'codex, the thread held by the VS Code extension' ([ordered]@{ provider = 'codex'; stream = (New-NvRoStream @()); proc = (New-NvRoProc 1 $nvHeld) })
    New-NvRoCase 'run' 'codex, the thread held, and the run stopped' ([ordered]@{ provider = 'codex'; stream = (New-NvRoStream @()); proc = (New-NvRoProc 1 $nvHeld 'timeout') })
    New-NvRoCase 'run' 'codex, a 503 on stderr' ([ordered]@{ provider = 'codex'; stream = (New-NvRoStream @('{"type":"turn.started"}')); proc = (New-NvRoProc 1 "WARN models refresh got unexpected status 503`nError: 503 Service Unavailable") })

    # antigravity: done is a result of SUCCESS and exit 0, both, needs-input
    # where it lists denied_actions; no limited, auth or overloaded kind
    $agyFx = @(@('agy-done', 0), @('agy-error', 1), @('agy-timeout', 1), @('agy-denied', 0))
    foreach ($fx in $agyFx) { New-NvRoCase 'run' "fixture $($fx[0]) (antigravity)" ([ordered]@{ provider = 'antigravity'; stream = (New-NvRoFx $fx[0]); proc = (New-NvRoProc $fx[1]) }) }
    $agInit = '{"event":"init","conversation_id":"c1"}'
    $agOk = '{"event":"result","result":{"status":"SUCCESS","response":"All done.","duration_seconds":12.34,"num_turns":3}}'
    $agStep = { param($t) '{"event":"step_update","step_update":{"step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"' + $t + '"}}' }
    $agy = { param($lines, $proc) [ordered]@{ provider = 'antigravity'; stream = (New-NvRoStream @($lines)); proc = $proc } }
    New-NvRoCase 'run' 'antigravity, a success that exited 1' (& $agy @($agInit, $agOk) (New-NvRoProc 1 ''))
    New-NvRoCase 'run' 'antigravity, a success that exited 1 with a word on stderr' (& $agy @($agInit, $agOk) (New-NvRoProc 1 "agy: something broke`nmore"))
    New-NvRoCase 'run' 'antigravity, a success that was stopped' (& $agy @($agInit, $agOk) (New-NvRoProc 0 '' 'timeout'))
    New-NvRoCase 'run' 'antigravity, a run cancelled' (& $agy @($agInit, (& $agStep 'part')) (New-NvRoProc 1 '' 'cancelled'))
    New-NvRoCase 'run' 'antigravity, a result of ERROR that exited 0' (& $agy @($agInit, '{"event":"result","result":{"status":"ERROR","response":"","error":"model unavailable"}}') (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, no result and exit 0' (& $agy @($agInit) (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, no output and exit 3' (& $agy @() (New-NvRoProc 3 ''))
    New-NvRoCase 'run' 'antigravity, the reply is the result''s own response' (& $agy @($agInit, (& $agStep 'a step'), $agOk) (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, no response in the result: the last finished step' (& $agy @($agInit, (& $agStep 'the last step'), '{"event":"result","result":{"status":"SUCCESS"}}') (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, a reply that ends on a question' (& $agy @($agInit, '{"event":"result","result":{"status":"SUCCESS","response":"Done.\nShall I go on?"}}') (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, a result with no turns or duration' (& $agy @($agInit, '{"event":"result","result":{"status":"SUCCESS","response":"ok"}}') (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, zero turns, and a duration left out (agy counts it from the previous turn)' (& $agy @($agInit, '{"event":"result","result":{"status":"SUCCESS","response":"ok","duration_seconds":7,"num_turns":0}}') (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, the result''s error beats stderr' (& $agy @($agInit, '{"event":"result","result":{"status":"ERROR","error":"from the result"}}') (New-NvRoProc 1 'AGY_ERROR: {"short_error":"from stderr","status":"ERROR"}'))
    New-NvRoCase 'run' 'antigravity, AGY_ERROR on stderr only' (& $agy @($agInit) (New-NvRoProc 1 "log noise`nAGY_ERROR: {""short_error"":""quota is gone"",""status"":""ERROR"",""reason"":""quota""}`n"))
    New-NvRoCase 'run' 'antigravity, AGY_ERROR with a print_timeout reason' (& $agy @($agInit) (New-NvRoProc 1 'AGY_ERROR: {"short_error":"deadline","status":"ERROR","reason":"print_timeout"}'))
    New-NvRoCase 'run' 'antigravity, a print_timeout beats the result''s error' (& $agy @($agInit, '{"event":"result","result":{"status":"ERROR","error":"deadline exceeded","finished_reason":"print_timeout"}}') (New-NvRoProc 1 ''))
    New-NvRoCase 'run' 'antigravity, AGY_ERROR that is not JSON' (& $agy @($agInit) (New-NvRoProc 1 'AGY_ERROR: {not json}'))
    New-NvRoCase 'run' 'antigravity, AGY_ERROR with no short_error' (& $agy @($agInit) (New-NvRoProc 1 "AGY_ERROR: {""status"":""ERROR""}`nthe first line"))
    New-NvRoCase 'run' 'antigravity, AGY_ERROR indented is no AGY_ERROR' (& $agy @($agInit) (New-NvRoProc 1 '  AGY_ERROR: {"short_error":"x"}'))
    New-NvRoCase 'run' 'antigravity, the first line stderr said' (& $agy @($agInit) (New-NvRoProc 1 "`n  panic: the room`nsecond"))
    New-NvRoCase 'run' 'antigravity, a network word in the error' (& $agy @($agInit, '{"event":"result","result":{"status":"ERROR","error":"fetch failed: ECONNRESET"}}') (New-NvRoProc 1 ''))
    New-NvRoCase 'run' 'antigravity, a network word on stderr' (& $agy @($agInit) (New-NvRoProc 1 'AGY_ERROR: {"short_error":"socket hang up","status":"ERROR"}'))
    New-NvRoCase 'run' 'antigravity, a network word and a stopped run' (& $agy @($agInit, '{"event":"result","result":{"status":"ERROR","error":"ECONNRESET"}}') (New-NvRoProc 1 'ECONNRESET' 'timeout'))
    New-NvRoCase 'run' 'antigravity, a usage limit is a failure for now' (& $agy @($agInit, '{"event":"result","result":{"status":"ERROR","error":"You have hit your usage limit. try again in 2 hours."}}') (New-NvRoProc 1 ''))
    New-NvRoCase 'run' 'antigravity, a login word is a failure for now' (& $agy @($agInit, '{"event":"result","result":{"status":"ERROR","error":"401 Unauthorized: please sign in"}}') (New-NvRoProc 1 ''))
    New-NvRoCase 'run' 'antigravity, a long error' (& $agy @($agInit, ('{"event":"result","result":{"status":"ERROR","error":"' + ('e' * 250) + '"}}')) (New-NvRoProc 1 ''))
    New-NvRoCase 'run' 'antigravity, an error with line breaks and runs of space' (& $agy @($agInit, '{"event":"result","result":{"status":"ERROR","error":"one\n\n  two   three\t four"}}') (New-NvRoProc 1 ''))
    New-NvRoCase 'run' 'antigravity, the status in lower case is SUCCESS still (-eq)' (& $agy @($agInit, '{"event":"result","result":{"status":"success","response":"ok"}}') (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, a status of SUCCESS and an error' (& $agy @($agInit, '{"event":"result","result":{"status":"SUCCESS","response":"ok","error":"but it said"}}') (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, assistant steps counted' (& $agy @($agInit, (& $agStep 'one'), (& $agStep 'two'), '{"event":"result","result":{"status":"ERROR","error":"cut"}}') (New-NvRoProc 1 ''))
    $agDen = { param($list) '{"event":"result","result":{"status":"SUCCESS","response":"tried","num_turns":2,"denied_actions":' + $list + '}}' }
    New-NvRoCase 'run' 'antigravity, two denials: needs-input naming both' (& $agy @($agInit, (& $agDen '[{"action":"write_file","display_name":"Edit"},{"action":"run_command","display_name":"Run"}]')) (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, a denial with no display_name: the action' (& $agy @($agInit, (& $agDen '[{"action":"write_file"}]')) (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, denials repeated and more than three: the first three, each once' (& $agy @($agInit, (& $agDen '[{"display_name":"Edit"},{"display_name":"Edit"},{"display_name":"Run"},{"display_name":"Read"},{"display_name":"Web"}]')) (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, denials with no name, null or a string are passed over' (& $agy @($agInit, (& $agDen '[null,{},"write_file",{"action":"","display_name":""},{"display_name":"Edit"}]')) (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, an empty denied_actions is done' (& $agy @($agInit, (& $agDen '[]')) (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, a null denied_actions is done' (& $agy @($agInit, (& $agDen 'null')) (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, one denial as an object, not a list' (& $agy @($agInit, (& $agDen '{"action":"write_file","display_name":"Edit"}')) (New-NvRoProc 0 ''))
    New-NvRoCase 'run' 'antigravity, a denial on an ERROR result is failed still' (& $agy @($agInit, '{"event":"result","result":{"status":"ERROR","error":"broke","denied_actions":[{"display_name":"Edit"}]}}') (New-NvRoProc 1 ''))
    New-NvRoCase 'run' 'antigravity, a Claude stream through the agy reader' ([ordered]@{ provider = 'antigravity'; stream = (New-NvRoFx 'watch-claude'); proc = (New-NvRoProc 0) })

    # --- run: copilot (1.0.129), its lines' ids trimmed ---
    $cpStart = '{"type":"session.start","data":{"sessionId":"a6171c72-fd75-4010-955e-f96f12b1b7c5","selectedModel":"gpt-4.1"}}'
    $cpMsg = '{"type":"assistant.message","data":{"model":"gpt-4.1","content":"stub says PLAIN","toolRequests":[]}}'
    $cpAsk = '{"type":"assistant.message","data":{"model":"gpt-4.1","content":"Shall I go on?","toolRequests":[]}}'
    $cpTool = '{"type":"tool.execution_start","data":{"toolCallId":"call_1","toolName":"powershell"}}'
    $cpDenied = '{"type":"tool.execution_complete","data":{"toolCallId":"call_1","success":false,"error":{"message":"`create` was blocked.","code":"denied"}}}'
    $cpRate = '{"type":"session.error","data":{"errorType":"rate_limit","message":"429 You have reached your limit (stub)","statusCode":429}}'
    $cpErr = '{"type":"session.error","data":{"errorType":"query","message":"the model gave up"}}'
    $cpOk = '{"type":"result","exitCode":0,"usage":{"premiumRequests":0,"sessionDurationMs":1630}}'
    $cpBad = '{"type":"result","exitCode":1,"usage":{"premiumRequests":0,"sessionDurationMs":900}}'
    $cp = { param($lines, $proc, $mode) $o = [ordered]@{ provider = 'copilotcli'; stream = (New-NvRoStream $lines); proc = $proc }; if ($mode) { $o['mode'] = $mode }; $o }
    New-NvRoCase 'run' 'copilotcli, done' (& $cp @($cpStart, $cpMsg, $cpOk) (New-NvRoProc 0))
    New-NvRoCase 'run' 'copilotcli, done and asks' (& $cp @($cpStart, $cpAsk, $cpOk) (New-NvRoProc 0))
    New-NvRoCase 'run' 'copilotcli, done with a network word on stderr' (& $cp @($cpStart, $cpMsg, $cpOk) (New-NvRoProc 0 'read ECONNRESET'))
    New-NvRoCase 'run' 'copilotcli, a denied tool' (& $cp @($cpStart, $cpTool, $cpDenied, $cpMsg, $cpOk) (New-NvRoProc 0))
    New-NvRoCase 'run' 'copilotcli, a denied tool in plan mode is done' (& $cp @($cpStart, $cpTool, $cpDenied, $cpMsg, $cpOk) (New-NvRoProc 0) 'plan')
    New-NvRoCase 'run' 'copilotcli, limited, no reset' (& $cp @($cpStart, $cpRate, $cpBad) (New-NvRoProc 1))
    New-NvRoCase 'run' 'copilotcli, no login' (& $cp @() (New-NvRoProc 1 'Error: No authentication information found.'))
    New-NvRoCase 'run' 'copilotcli, open in another copilot' (& $cp @() (New-NvRoProc 1 "Error: Session 'x' was found but could not be loaded.`nSessionInUseError: Session x is in use by another Copilot process."))
    New-NvRoCase 'run' 'copilotcli, a dropped connection' (& $cp @($cpStart) (New-NvRoProc 1 'read ECONNRESET'))
    New-NvRoCase 'run' 'copilotcli, a session error' (& $cp @($cpStart, $cpErr, $cpBad) (New-NvRoProc 1))
    New-NvRoCase 'run' 'copilotcli, no result, stderr says why' (& $cp @() (New-NvRoProc 1 "`nError: No session, task, or name matched 'x'"))
    New-NvRoCase 'run' 'copilotcli, stopped on the timeout' (& $cp @($cpStart, $cpMsg) (New-NvRoProc 1 '' 'timeout'))

    # --- run: what the process says where the stream says nothing ---
    $noRes = New-NvRoStream @($init)
    New-NvRoCase 'run' 'no result, a network word on stderr' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 'read ECONNRESET') })
    New-NvRoCase 'run' 'no result, a refused login on stderr' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 'Error: OAuth token has expired') })
    New-NvRoCase 'run' 'no result, an overloaded word on stderr' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 'API Error: 529 overloaded_error') })
    New-NvRoCase 'run' 'no result, a legacy limit on stderr' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 'limit reached|1790000000') })
    New-NvRoCase 'run' 'no result, nothing said' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 3 'boom') })
    New-NvRoCase 'run' 'no result, a long stderr' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 3 (('x' * 150) + "`n`n  " + ('y' * 150))) })
    New-NvRoCase 'run' 'no result, stopped on the timeout' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 'read ECONNRESET' 'timeout') })
    New-NvRoCase 'run' 'no result, cancelled' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 '' 'cancelled') })
    New-NvRoCase 'run' 'no lines at all' ([ordered]@{ stream = (New-NvRoStream @()); proc = (New-NvRoProc 1 '') })

    # --- run: stopped ---
    foreach ($why in 'timeout', 'cancelled') {
        New-NvRoCase 'run' "a good result, stopped: $why" ([ordered]@{ stream = (New-NvRoFx 'overage-success'); proc = (New-NvRoProc 0 '' $why) })
        New-NvRoCase 'run' "a question, stopped: $why" ([ordered]@{ stream = (New-NvRoFx 'asks'); proc = (New-NvRoProc 0 '' $why) })
        New-NvRoCase 'run' "an error result, stopped: $why" ([ordered]@{ stream = (New-NvRoFx 'error'); proc = (New-NvRoProc 1 '' $why) })
        New-NvRoCase 'run' "a limit, stopped: $why" ([ordered]@{ stream = (New-NvRoFx 'rejected'); proc = (New-NvRoProc 1 '' $why) })
        New-NvRoCase 'run' "an overload, stopped: $why" ([ordered]@{ stream = (New-NvRoFx 'overloaded'); proc = (New-NvRoProc 1 '' $why) })
        New-NvRoCase 'run' "a refused login, stopped: $why" ([ordered]@{ stream = (New-NvRoFx 'auth'); proc = (New-NvRoProc 1 '' $why) })
        New-NvRoCase 'run' "the turn limit, stopped: $why" ([ordered]@{ stream = (New-NvRoFx 'maxturns'); proc = (New-NvRoProc 0 '' $why) })
        New-NvRoCase 'run' "denials, stopped: $why" ([ordered]@{ stream = (New-NvRoFx 'denied'); proc = (New-NvRoProc 0 '' $why) })
    }
    New-NvRoCase 'run' 'a good result, stopped on the timeout, with work cut off' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); proc = (New-NvRoProc 0 '' 'timeout'); files = @((New-NvRoFile $chat @($wf, $ag))) })
    New-NvRoCase 'run' 'a good result, cancelled, with work cut off' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); proc = (New-NvRoProc 0 '' 'cancelled'); files = @((New-NvRoFile $chat @($wf))) })

    # --- run: the phone's answers ---
    $den = New-NvRoStream @($init, (New-NvRoResult -Denials @((New-NvRoDenial 'Write' 'toolu_1' $null 'C:\work\note.txt'))))
    $den2 = New-NvRoStream @($init, (New-NvRoResult -Denials @((New-NvRoDenial 'Write' 'toolu_1' $null 'C:\work\note.txt'), $dA)))
    New-NvRoCase 'run' 'denied, no permit' ([ordered]@{ stream = $den })
    New-NvRoCase 'run' 'denied, a permit that said nothing' ([ordered]@{ stream = $den; permit = (New-NvRoPermit) })
    New-NvRoCase 'run' 'denied, refused by the phone' ([ordered]@{ stream = $den; permit = (New-NvRoPermit @('toolu_1')) })
    New-NvRoCase 'run' 'denied, refused in other letters' ([ordered]@{ stream = $den; permit = (New-NvRoPermit @('TOOLU_1')) })
    New-NvRoCase 'run' 'denied, refused among others' ([ordered]@{ stream = $den; permit = (New-NvRoPermit @('toolu_9', 'toolu_1')) })
    New-NvRoCase 'run' 'denied, refused another id' ([ordered]@{ stream = $den; permit = (New-NvRoPermit @('toolu_9')) })
    New-NvRoCase 'run' 'denied, not answered' ([ordered]@{ stream = $den; permit = (New-NvRoPermit @() @('toolu_1')) })
    New-NvRoCase 'run' 'denied, not answered in other letters' ([ordered]@{ stream = $den; permit = (New-NvRoPermit @() @('Toolu_1')) })
    New-NvRoCase 'run' 'denied, refused and not answered' ([ordered]@{ stream = $den; permit = (New-NvRoPermit @('toolu_1') @('toolu_1')) })
    New-NvRoCase 'run' 'two denied, one refused' ([ordered]@{ stream = $den2; permit = (New-NvRoPermit @('toolu_1')) })
    New-NvRoCase 'run' 'two denied, both refused' ([ordered]@{ stream = $den2; permit = (New-NvRoPermit @('toolu_1', 'toolu_a')) })
    New-NvRoCase 'run' 'two denied, one refused, one not answered' ([ordered]@{ stream = $den2; permit = (New-NvRoPermit @('toolu_1') @('toolu_a')) })
    New-NvRoCase 'run' 'two denied, none answered' ([ordered]@{ stream = $den2; permit = (New-NvRoPermit @() @('toolu_1', 'toolu_a')) })
    New-NvRoCase 'run' 'a denial with no id, refused' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Denials @((New-NvRoDenial 'Bash' $null 'ls'))))); permit = (New-NvRoPermit @('toolu_1')) })
    New-NvRoCase 'run' 'a denial with no id, no answer' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Denials @((New-NvRoDenial 'Bash' $null 'ls'))))); permit = (New-NvRoPermit @() @('toolu_1')) })
    New-NvRoCase 'run' 'refused, and the reply asks' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Result 'Shall I go on?' -Denials @($dA)))); permit = (New-NvRoPermit @('toolu_a')) })
    New-NvRoCase 'run' 'refused, and work cut off' ([ordered]@{ stream = $den; permit = (New-NvRoPermit @('toolu_1')); files = @((New-NvRoFile $chat @($wf))) })
    New-NvRoCase 'run' 'denied, not refused, and work cut off' ([ordered]@{ stream = $den; permit = (New-NvRoPermit); files = @((New-NvRoFile $chat @($wf))) })
    New-NvRoCase 'run' 'the fixture denied, refused' ([ordered]@{ stream = (New-NvRoFx 'denied'); permit = (New-NvRoPermit @('toolu_1')) })
    New-NvRoCase 'run' 'the fixture denied, not answered' ([ordered]@{ stream = (New-NvRoFx 'denied'); permit = (New-NvRoPermit @() @('toolu_1')) })

    # --- run: the bridge that never came up ---
    $bridge = 'MCP tool mcp__chatqpermit__decide (passed via --permission-prompt-tool) not found'
    $failed = New-NvRoStream @((New-NvRoInit 'failed'))
    New-NvRoCase 'run' 'permit: the words on stderr' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 $bridge); permit = (New-NvRoPermit @() @() 0) })
    New-NvRoCase 'run' 'permit: init says failed' ([ordered]@{ stream = $failed; proc = (New-NvRoProc 1 ''); permit = (New-NvRoPermit @() @() 0) })
    New-NvRoCase 'run' 'permit: init says FAILED' ([ordered]@{ stream = (New-NvRoStream @((New-NvRoInit 'FAILED'))); proc = (New-NvRoProc 1 ''); permit = (New-NvRoPermit @() @() 0) })
    New-NvRoCase 'run' 'permit: init says connected, no words' ([ordered]@{ stream = (New-NvRoStream @((New-NvRoInit 'connected'))); proc = (New-NvRoProc 1 'boom'); permit = (New-NvRoPermit @() @() 0) })
    New-NvRoCase 'run' 'permit: the bridge was asked' ([ordered]@{ stream = $failed; proc = (New-NvRoProc 1 $bridge); permit = (New-NvRoPermit @() @() 2) })
    New-NvRoCase 'run' 'permit: asked once' ([ordered]@{ stream = $failed; proc = (New-NvRoProc 1 ''); permit = (New-NvRoPermit @() @() 1) })
    New-NvRoCase 'run' 'permit: no permit, the words on stderr' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 $bridge) })
    New-NvRoCase 'run' 'permit: no permit, init says failed' ([ordered]@{ stream = $failed; proc = (New-NvRoProc 1 '') })
    New-NvRoCase 'run' 'permit: the words, and the run was done' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); proc = (New-NvRoProc 0 $bridge); permit = (New-NvRoPermit @() @() 0) })
    New-NvRoCase 'run' 'permit: init failed, and the run was done' ([ordered]@{ stream = (New-NvRoStream @((New-NvRoInit 'failed'), (New-NvRoResult))); proc = (New-NvRoProc 0 ''); permit = (New-NvRoPermit @() @() 0) })
    New-NvRoCase 'run' 'permit: stopped on the timeout with the words' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 $bridge 'timeout'); permit = (New-NvRoPermit @() @() 0) })
    New-NvRoCase 'run' 'permit: cancelled' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 '' 'cancelled'); permit = (New-NvRoPermit @() @() 0) })
    New-NvRoCase 'run' 'permit: a network drop as well' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 "$bridge ECONNRESET"); permit = (New-NvRoPermit @() @() 0) })
    New-NvRoCase 'run' 'permit: a refused login' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 'OAuth token has expired'); permit = (New-NvRoPermit @() @() 0) })
    foreach ($w in 'permission prompt tool', 'permission-prompt-tool', 'PERMISSION PROMPT TOOL', 'permission_prompt_tool', 'permission  prompt tool', 'permissionprompttool', 'Chatqpermit', 'CHATQPERMIT', 'chatq permit', 'chatq-permit', 'the chatqpermit bridge') {
        New-NvRoCase 'run' "permit: stderr says '$w'" ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 "error: $w x"); permit = (New-NvRoPermit @() @() 0) })
    }
    New-NvRoCase 'run' 'permit: no result, exit text names the bridge' ([ordered]@{ stream = (New-NvRoStream @($init, '{"type":"result","subtype":"error_during_execution","is_error":true,"result":"MCP tool mcp__chatqpermit__decide not found"}')); proc = (New-NvRoProc 1 ''); permit = (New-NvRoPermit @() @() 0) })
    New-NvRoCase 'run' 'permit: an error result that names the bridge' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Result 'chatqpermit is down' -Subtype 'error_during_execution' -IsError $true))); proc = (New-NvRoProc 1 ''); permit = (New-NvRoPermit @() @() 0) })

    # --- run: a hook's denials ---
    $hookRes = New-NvRoStream @($init, (New-NvRoResult -Denials @($dA)))
    $hookTwo = New-NvRoStream @($init, (New-NvRoResult -Denials @($dA, $dB)))
    $hookLog = New-NvRoFile $log @((New-NvRoDeny 'toolu_a'))
    New-NvRoCase 'run' 'hook: the log has the hook''s deny' ([ordered]@{ stream = $hookRes; files = @($hookLog) })
    New-NvRoCase 'run' 'hook: the log has no deny' ([ordered]@{ stream = $hookRes; files = @((New-NvRoFile $log @('{"type":"system"}'))) })
    New-NvRoCase 'run' 'hook: no log' ([ordered]@{ stream = $hookRes; log = $null })
    New-NvRoCase 'run' 'hook: a permission rule''s deny only' ([ordered]@{ stream = $hookRes; files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a' 'Permission for this tool use was denied.')))) })
    New-NvRoCase 'run' 'hook: one of two' ([ordered]@{ stream = $hookTwo; files = @($hookLog) })
    New-NvRoCase 'run' 'hook: both' ([ordered]@{ stream = $hookTwo; files = @((New-NvRoFile $log @((New-NvRoDeny 'toolu_a'), (New-NvRoDeny 'toolu_b')))) })
    New-NvRoCase 'run' 'hook: one, the other refused by the phone' ([ordered]@{ stream = $hookTwo; files = @($hookLog); permit = (New-NvRoPermit @('toolu_b')) })
    New-NvRoCase 'run' 'hook: one, the other not answered' ([ordered]@{ stream = $hookTwo; files = @($hookLog); permit = (New-NvRoPermit @() @('toolu_b')) })
    New-NvRoCase 'run' 'hook: one, the other refused, in other letters' ([ordered]@{ stream = $hookTwo; files = @($hookLog); permit = (New-NvRoPermit @('TOOLU_B')) })
    New-NvRoCase 'run' 'hook: the hook''s id is refused too' ([ordered]@{ stream = $hookTwo; files = @($hookLog); permit = (New-NvRoPermit @('toolu_a', 'toolu_b')) })
    New-NvRoCase 'run' 'hook: both, with the work cut off' ([ordered]@{ stream = $hookRes; files = @($hookLog, (New-NvRoFile $chat @($wf))) })
    New-NvRoCase 'run' 'hook: the id in other letters in the log' ([ordered]@{ stream = $hookRes; files = @((New-NvRoFile $log @((New-NvRoUser @((New-NvRoToolResult 'TOOLU_A' ($script:NvRoHook + ' toolu_a'))))))) })
    New-NvRoCase 'run' 'hook: found in a subagent file' ([ordered]@{ stream = $hookRes; files = @((New-NvRoFile "$sub/agent-a1.jsonl" @((New-NvRoDeny 'toolu_a')) 600)) })
    New-NvRoCase 'run' 'hook: found in an old subagent file' ([ordered]@{ stream = $hookRes; files = @((New-NvRoFile "$sub/agent-a1.jsonl" @((New-NvRoDeny 'toolu_a')) 7200)) })
    New-NvRoCase 'run' 'hook: a long command in the denial' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Denials @((New-NvRoDenial 'Bash' 'toolu_a' ('c' * 41)))))); files = @($hookLog) })
    New-NvRoCase 'run' 'hook: the stream has no result' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1 'boom'); files = @($hookLog) })
    New-NvRoCase 'run' 'hook: an error result' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Subtype 'error_during_execution' -IsError $true -Denials @($dA)))); proc = (New-NvRoProc 1); files = @($hookLog) })
    New-NvRoCase 'run' 'hook: the turn limit' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Subtype 'error_max_turns' -Denials @($dA)))); files = @($hookLog) })
    New-NvRoCase 'run' 'hook: codex ignores it' ([ordered]@{ provider = 'codex'; stream = (New-NvRoFx 'codex-done'); files = @($hookLog) })

    # --- run: work cut off ---
    $cut = [ordered]@{ files = @((New-NvRoFile $chat @($wf))) }
    New-NvRoCase 'run' 'cut off: a done turn, a workflow' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); files = $cut.files })
    New-NvRoCase 'run' 'cut off: a done turn, a workflow and an agent' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); files = @((New-NvRoFile $chat @($wf, $ag))) })
    New-NvRoCase 'run' 'cut off: a done turn, no transcript named' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); path = $null; files = $cut.files })
    New-NvRoCase 'run' 'cut off: a done turn, no run start' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); runAt = $null; files = @((New-NvRoFile $chat @((New-NvRoAgent -At (Get-NvRoStamp -86400))))) })
    New-NvRoCase 'run' 'cut off: the turn limit' ([ordered]@{ stream = (New-NvRoFx 'maxturns'); files = $cut.files })
    New-NvRoCase 'run' 'cut off: a question' ([ordered]@{ stream = (New-NvRoFx 'asks'); files = $cut.files })
    New-NvRoCase 'run' 'cut off: an error result' ([ordered]@{ stream = (New-NvRoFx 'error'); proc = (New-NvRoProc 1); files = $cut.files })
    New-NvRoCase 'run' 'cut off: a limit' ([ordered]@{ stream = (New-NvRoFx 'rejected'); proc = (New-NvRoProc 1); files = $cut.files })
    New-NvRoCase 'run' 'cut off: an overload' ([ordered]@{ stream = (New-NvRoFx 'overloaded'); proc = (New-NvRoProc 1); files = $cut.files })
    New-NvRoCase 'run' 'cut off: a refused login' ([ordered]@{ stream = (New-NvRoFx 'auth'); proc = (New-NvRoProc 1); files = $cut.files })
    New-NvRoCase 'run' 'cut off: a network drop' ([ordered]@{ stream = (New-NvRoFx 'network'); proc = (New-NvRoProc 1); files = $cut.files })
    New-NvRoCase 'run' 'cut off: no result' ([ordered]@{ stream = $noRes; proc = (New-NvRoProc 1); files = $cut.files })
    New-NvRoCase 'run' 'cut off: denied and waiting' ([ordered]@{ stream = (New-NvRoFx 'denied'); files = $cut.files })
    New-NvRoCase 'run' 'cut off: denied and refused' ([ordered]@{ stream = (New-NvRoFx 'denied'); permit = (New-NvRoPermit @('toolu_1')); files = $cut.files })
    New-NvRoCase 'run' 'cut off: stopped on the timeout, the note joins' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); proc = (New-NvRoProc 0 '' 'timeout'); files = $cut.files })
    New-NvRoCase 'run' 'cut off: the workflow ended by its record' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"completed"}')) })
    New-NvRoCase 'run' 'cut off: the workflow killed by its record' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); files = @((New-NvRoFile $chat @($wf)), (New-NvRoFile $rec -Text '{"status":"killed"}')) })
    New-NvRoCase 'run' 'cut off: a long name' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Name ('a long name ' * 12))))) })
    New-NvRoCase 'run' 'cut off: a transcript that is a folder' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); files = @((New-NvRoDir $chat)) })
    New-NvRoCase 'run' 'cut off: a start no print run made' ([ordered]@{ stream = (New-NvRoFx 'overage-success'); files = @((New-NvRoFile $chat @((New-NvRoWorkflow -Entry 'claude-vscode')))) })

    # --- run: the list of what was denied ---
    $named = { param($Name, $Denials, $Stream = $null) New-NvRoCase 'run' $Name ([ordered]@{ stream = $(if ($Stream) { $Stream } else { New-NvRoStream @($init, (New-NvRoResult -Denials $Denials)) }) }) }
    & $named 'names: a path takes its leaf' @((New-NvRoDenial 'Write' 'toolu_1' $null 'C:\work\sub\note.txt'))
    & $named 'names: a path with forward slashes' @((New-NvRoDenial 'Write' 'toolu_1' $null 'C:/work/sub/note.txt'))
    & $named 'names: a path with a trailing slash' @((New-NvRoDenial 'Write' 'toolu_1' $null 'C:\work\sub\'))
    & $named 'names: a path with two trailing slashes' @((New-NvRoDenial 'Write' 'toolu_1' $null 'C:\work\sub\\'))
    & $named 'names: a path with a trailing forward slash' @((New-NvRoDenial 'Write' 'toolu_1' $null 'C:/work/sub/'))
    & $named 'names: a bare file name'@((New-NvRoDenial 'Write' 'toolu_1' $null 'note.txt'))
    & $named 'names: a command of two lines' @((New-NvRoDenial 'Bash' 'toolu_1' "npm test`necho done"))
    & $named 'names: a command of 40 letters' @((New-NvRoDenial 'Bash' 'toolu_1' ('c' * 40)))
    & $named 'names: a command of 41 letters' @((New-NvRoDenial 'Bash' 'toolu_1' ('c' * 41)))
    & $named 'names: a command that starts with a newline' @((New-NvRoDenial 'Bash' 'toolu_1' "`nls"))
    & $named 'names: a command of nothing' @((New-NvRoDenial 'Bash' 'toolu_1' ''))
    & $named 'names: a path and a command' @([ordered]@{ tool_name = 'Edit'; tool_use_id = 'toolu_1'; tool_input = [ordered]@{ file_path = 'C:\a\b.txt'; command = 'x' } })
    & $named 'names: no tool input' @([ordered]@{ tool_name = 'Task'; tool_use_id = 'toolu_1' })
    & $named 'names: a tool input that is null' @([ordered]@{ tool_name = 'Task'; tool_use_id = 'toolu_1'; tool_input = $null })
    & $named 'names: no tool name' @([ordered]@{ tool_use_id = 'toolu_1'; tool_input = [ordered]@{ command = 'ls' } })
    & $named 'names: a tool name that is a number' @([ordered]@{ tool_name = 7; tool_use_id = 'toolu_1' })
    & $named 'names: a path that is a number' @([ordered]@{ tool_name = 'Read'; tool_use_id = 'toolu_1'; tool_input = [ordered]@{ file_path = 12 } })
    & $named 'names: a command that is a list' @([ordered]@{ tool_name = 'Bash'; tool_use_id = 'toolu_1'; tool_input = [ordered]@{ command = @('ls', 'pwd') } })
    & $named 'names: four different' @((New-NvRoDenial 'A' 'toolu_1' 'a'), (New-NvRoDenial 'B' 'toolu_2' 'b'), (New-NvRoDenial 'C' 'toolu_3' 'c'), (New-NvRoDenial 'D' 'toolu_4' 'd'))
    & $named 'names: three of one kind' @((New-NvRoDenial 'Bash' 'toolu_1' 'a'), (New-NvRoDenial 'Bash' 'toolu_2' 'a'), (New-NvRoDenial 'Bash' 'toolu_3' 'a'))
    & $named 'names: the same name in other letters' @((New-NvRoDenial 'Bash' 'toolu_1' 'a'), (New-NvRoDenial 'Bash' 'toolu_2' 'A'))
    & $named 'names: duplicates, then three more' @((New-NvRoDenial 'A' 'toolu_1' 'a'), (New-NvRoDenial 'A' 'toolu_2' 'a'), (New-NvRoDenial 'B' 'toolu_3' 'b'), (New-NvRoDenial 'C' 'toolu_4' 'c'), (New-NvRoDenial 'D' 'toolu_5' 'd'))
    & $named 'names: a null among the denials' @($null, (New-NvRoDenial 'A' 'toolu_1' 'a'))
    & $named 'names: no id on a denial' @((New-NvRoDenial 'A' $null 'a'))
    & $named 'names: a denial that is a string' @('toolu_1')
    & $named 'names: the same tool in two folders' @((New-NvRoDenial 'Write' 'toolu_1' $null 'C:\a\x.txt'), (New-NvRoDenial 'Write' 'toolu_2' $null 'C:\b\x.txt'))
    New-NvRoCase 'run' 'names: the stream saw the same tool twice, in other letters' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoPermitDenied 'Bash'), (New-NvRoPermitDenied 'bash'), (New-NvRoPermitDenied 'Bash'), (New-NvRoResult))) })
    New-NvRoCase 'run' 'names: the stream saw tools denied, the result no denials' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoPermitDenied 'Write'), (New-NvRoResult -Result 'x'))) })
    New-NvRoCase 'run' 'names: the stream saw tools denied and no result' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoPermitDenied 'Write'))); proc = (New-NvRoProc 1 'x') })

    # --- run: the reply, and whether it asks ---
    $u00ad = [string][char]0xAD
    $nul = [string][char]0
    $asks = { param($Name, $Text) New-NvRoCase 'run' "asks: $Name" ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Result $Text))) }) }
    & $asks 'a question' 'Shall I go on?'
    & $asks 'a statement' 'Done.'
    & $asks 'only a mark' '?'
    & $asks 'a question and stars' 'Shall I go on?**'
    & $asks 'a question and underscores' 'Shall I go on?__'
    & $asks 'a question and a bracket' '(Shall I go on?)'
    & $asks 'a question and a bracket and a star' '(Shall I go on?)*'
    & $asks 'a question, a space, a bracket' 'Shall I go on? )'
    & $asks 'a question and a full stop' 'Shall I go on?.'
    & $asks 'a question and a backtick' 'Shall I go on?`'
    & $asks 'a question and a blank' 'Shall I go on? '
    & $asks 'a question and blank lines' "Shall I go on?`n`n  `n"
    & $asks 'a question and CR LF' "Shall I go on?`r`n"
    & $asks 'a question, then a statement' "Shall I go on?`nDone."
    & $asks 'a statement, then a question' "Done.`nShall I go on?"
    & $asks 'a statement, a blank, a question' "Done.`n`n   `nShall I go on?   "
    & $asks 'a full-width mark' ('Shall I go on' + [string][char]0xFF1F)
    & $asks 'a full-width mark and a star' ('Shall I go on' + [string][char]0xFF1F + '*')
    & $asks 'a soft hyphen after the mark' ('Shall I go on?' + $u00ad)
    & $asks 'a soft hyphen before the mark' ('Shall I go on' + $u00ad + '?')
    & $asks 'a soft hyphen only after stars' ('Shall I go on?' + $u00ad + '*')
    & $asks 'a NUL after the mark' ('Shall I go on?' + $nul)
    & $asks 'a zero-width space after the mark' ('Shall I go on?' + [string][char]0x200B)
    foreach ($cp in 0x200C, 0x200D, 0x200E, 0x2060, 0xFEFF, 0xFE0F, 0x034F, 0x0640, 0x180B, 0x202A, 0x061C, 0x0600, 0x0301, 0x0008, 0x001F, 0x007F, 0x0085, 0xE0001, 0xE0100, 0x1D173, 0xFFF9, 0x2063) {
        & $asks ('a character after the mark, U+{0:X4}' -f $cp) ('Shall I go on?' + [char]::ConvertFromUtf32($cp))
    }
    & $asks 'a no-break space after the mark'('Shall I go on?' + [string][char]0xA0)
    & $asks 'an ideographic space after the mark' ('Shall I go on?' + [string][char]0x3000)
    & $asks 'a mark of another script' ('Shall I go on' + [string][char]0x037E)
    & $asks 'a list of one text' 'a'
    & $asks 'a result that is a number' 12
    & $asks 'a result that is empty' ''
    & $asks 'a result of blanks' "  `n "
    & $asks 'a result with a fence' "Done`n``````text`nx?`n```````n"
    & $asks 'a long reply' (('word ' * 100) + "`n`n" + ('more words ' * 40) + 'and is it?')
    & $asks 'a very long paragraph' ('w' * 400)
    & $asks 'a reply with a header' "# Title`n`nbody text?"
    New-NvRoCase 'run' 'asks: no result, the last reply asks' ([ordered]@{ stream = (New-NvRoStream @($init, '{"type":"assistant","message":{"model":"claude-fake-1","role":"assistant","content":[{"type":"text","text":"Which one?"}]}}')); proc = (New-NvRoProc 1 'boom') })
    New-NvRoCase 'run' 'asks: a result of text that is null' ([ordered]@{ stream = (New-NvRoStream @($init, '{"type":"assistant","message":{"model":"claude-fake-1","role":"assistant","content":[{"type":"text","text":"Which one?"}]}}', (New-NvRoResult -Result $null))) })

    # --- run: the result's own fields ---
    New-NvRoCase 'run' 'result: a subtype that is not success' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Subtype 'error_during_execution'))) })
    New-NvRoCase 'run' 'result: an error flag with a success subtype' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -IsError $true))); proc = (New-NvRoProc 1) })
    New-NvRoCase 'run' 'result: the numbers are text' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Extra ([ordered]@{ num_turns = '3'; duration_ms = '40'; total_cost_usd = '0.5' })))) })
    New-NvRoCase 'run' 'result: the numbers are missing' ([ordered]@{ stream = (New-NvRoStream @($init, '{"type":"result","subtype":"success","is_error":false,"result":"ok"}')) })
    New-NvRoCase 'run' 'result: a status of 500 on an error' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Subtype 'error_during_execution' -IsError $true -Extra ([ordered]@{ api_error_status = 500 })))); proc = (New-NvRoProc 1) })
    New-NvRoCase 'run' 'result: a status of 401 on an error' ([ordered]@{ stream = (New-NvRoStream @($init, (New-NvRoResult -Result 'Invalid API key' -Subtype 'error_during_execution' -IsError $true -Extra ([ordered]@{ api_error_status = 401 })))); proc = (New-NvRoProc 1) })
    New-NvRoCase 'run' 'result: a limit type that is a number' ([ordered]@{ stream = (New-NvRoStream @($init, '{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1790000000,"rateLimitType":5}}', (New-NvRoResult -Subtype 'error_during_execution' -IsError $true))); proc = (New-NvRoProc 1) })
    New-NvRoCase 'run' 'result: a model that is a number' ([ordered]@{ stream = (New-NvRoStream @('{"type":"system","subtype":"init","session_id":"s1","model":7}', (New-NvRoResult))) })
} -Expect {
    param($In, $Name)
    return (Get-NvRoAnswer $In $Name)
}
