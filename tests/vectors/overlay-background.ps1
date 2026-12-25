# tests/vectors/overlay-background.ps1: native/vectors/overlay-background.json,
# the background work an idle chat still has out, as the overlay's pass
# reads it (Update-ChatOverlayBackground and what it calls, src/chatrm.ps1
# and src/overlay-data.ps1). The shadow collector's background.rs runs the
# same cases (native/overlay/collect/tests/background.rs). Kinds of case, by
# input.fn, each at input.now in input.zone:
#
# - step: Step-ChatBackgroundLine over input.lines into one Open; the Open
#   in order, each start's At as UTC 'o'.
# - scan: Update-ChatBackgroundScan of a file (input.text, a recipe) over
#   input.calls - each with -MaxBytes, an append or a rewrite first, and
#   untilDone to call again until Done; per call Offset, Done, Open's ids.
# - select: Select-ChatBackgroundOpen of the Open input.lines make, with
#   -Since, -SkipPrint, -Shells and a session folder of input.files.
# - lastWord: Read-ChatLastWord of a file.
# - agentDone: Test-ChatAgentDone over input.calls, one file rewritten
#   between them; the cache lives across the calls.
# - shellCount: Get-ChatShellChildCount of input.pids, from a seeded list
#   or a seam.
# - update: Update-ChatOverlayBackground over input.passes sharing one
#   cache; per pass the map sorted by sid and the cache's files.
# - tasks: Get-ChatBackgroundTasks of a transcript (input.text, a recipe;
#   none when input.missing) with -Since, -SkipPrint (false and true) and the
#   session folder input.files (under t/); the task ids in order.
#
# A text recipe is a list of strings and {fill, count} (fill repeated). A
# file's mtime is a UTC 'o' stamp; with none it is input.now.

function Get-NvBackgroundText($Parts) {
    $b = New-Object System.Text.StringBuilder
    foreach ($p in @($Parts)) {
        if ($null -eq $p) { continue }
        if ($p -is [string]) { [void]$b.Append($p) }
        else { [void]$b.Insert($b.Length, [string]$p.fill, [int]$p.count) }
    }
    return $b.ToString()
}

function Get-NvBackgroundTime([string]$At) {
    return [datetime]::Parse($At, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
}

function Write-NvBackgroundFile([string]$Dir, [string]$Rel, $Spec, [string]$Now) {
    # one file of a case: written whole, or appended to, then its mtime set
    $p = Join-Path $Dir $Rel
    $parent = Split-Path $p -Parent
    if (-not (Test-Path -LiteralPath $parent)) { $null = New-Item -ItemType Directory -Path $parent -Force }
    if ($Spec.PSObject.Properties['delete'] -and $Spec.delete) {
        if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }
        return
    }
    $t = Get-NvBackgroundText $Spec.text
    if ($Spec.PSObject.Properties['append'] -and $Spec.append) { [IO.File]::AppendAllText($p, $t, $script:NvUtf8) }
    else { [IO.File]::WriteAllText($p, $t, $script:NvUtf8) }
    $m = if ($Spec.PSObject.Properties['mtime'] -and $Spec.mtime) { [string]$Spec.mtime } else { $Now }
    [IO.File]::SetLastWriteTimeUtc($p, (Get-NvBackgroundTime $m).ToUniversalTime())
}

function Write-NvBackgroundFiles([string]$Dir, $Files, [string]$Now) {
    if ($null -eq $Files) { return }
    foreach ($f in $Files.PSObject.Properties) { Write-NvBackgroundFile $Dir $f.Name $f.Value $Now }
}

function ConvertTo-NvBackgroundOpen($Open) {
    # an Open as the answer carries it, in its order
    return , @(foreach ($t in @($Open.Values)) {
            [ordered]@{
                id    = [string]$t.Id
                at    = $(if ($t.At) { $t.At.ToUniversalTime().ToString('o') } else { $null })
                print = [bool]$t.Print
                kind  = [string]$t.Kind
                run   = $(if ($null -ne $t.Run) { [string]$t.Run } else { $null })
                note  = $(if ($null -ne $t.Note) { [string]$t.Note } else { $null })
            }
        })
}

function New-NvBackgroundOpen($Lines) {
    $o = [ordered]@{}
    foreach ($l in @($Lines)) { Step-ChatBackgroundLine $o ([string]$l) }
    return , $o
}

function New-NvBackgroundLine($Result, $At = '2026-10-15T02:50:00.000Z', [string]$Entrypoint = 'claude-vscode') {
    # a tool result line as Claude Code writes it
    $r = [ordered]@{ parentUuid = 'p1'; type = 'user'
        message = [ordered]@{ role = 'user'; content = @([ordered]@{ tool_use_id = 'toolu_bg'; type = 'tool_result'; content = 'launched' }) }
        toolUseResult = $Result
    }
    if ($null -ne $At) { $r['timestamp'] = $At }
    $r['sessionId'] = 's1'
    if ($Entrypoint) { $r['entrypoint'] = $Entrypoint }
    return (ConvertTo-NvJson $r -Compress)
}

function New-NvBackgroundNote([string]$Id, $At = '2026-10-15T02:55:00.000Z') {
    return (ConvertTo-NvJson ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'
                content = "<task-notification>`n<task-id>$Id</task-id>`n<status>completed</status>`n</task-notification>" }; timestamp = $At }) -Compress)
}

function New-NvBackgroundMsg([string]$Role, $Stop, [string]$Text = 'x') {
    return (ConvertTo-NvJson ([ordered]@{ type = $Role; message = [ordered]@{ role = $Role; stop_reason = $Stop
                    content = @([ordered]@{ type = 'text'; text = $Text }) }; timestamp = '2026-10-15T02:58:00.000Z' }) -Compress)
}

function New-NvBackgroundCase([string]$Name, [string]$Fn, $Rest, [string]$Zone = 'Korea Standard Time', [string]$Now = '2026-10-15T03:00:00.0000000Z') {
    $in = [ordered]@{ fn = $Fn; zone = $Zone; now = $Now }
    foreach ($k in $Rest.Keys) { $in[$k] = $Rest[$k] }
    return [ordered]@{ name = "$Fn $Name"; input = $in }
}

function Get-NvBackgroundEntry($E) {
    $o = [ordered]@{ SessionId = [string]$E.sid; Pid = [int]$E.pid; Status = [string]$E.status; Kind = [string]$E.kind; Entrypoint = [string]$E.entrypoint }
    $o['StartedAt'] = $E.startedAt
    return [pscustomobject]$o
}

Register-NvVector -Name 'overlay-background' -About "The background work an idle chat still has out, as the overlay's pass reads it: Step-ChatBackgroundLine, Update-ChatBackgroundScan, Select-ChatBackgroundOpen, Read-ChatLastWord, Test-ChatAgentDone, Get-ChatShellChildCount and Update-ChatOverlayBackground" -Cases {
    $wf = [ordered]@{ status = 'async_launched'; taskId = 'w1'; taskType = 'local_workflow'; workflowName = 'review'; runId = 'wf_run-1' }
    $agent = [ordered]@{ isAsync = $true; status = 'async_launched'; agentId = 'a1'; description = 'map it' }
    $shell = [ordered]@{ stdout = ''; stderr = ''; interrupted = $false; isImage = $false; backgroundTaskId = 'b1' }
    $stop = [ordered]@{ message = 'Successfully stopped task: b1'; task_id = 'b1'; task_type = 'local_bash'; command = 'npm test' }
    $lWf = New-NvBackgroundLine $wf '2026-10-15T02:30:00.000Z'
    $lAgent = New-NvBackgroundLine $agent '2026-10-15T02:40:00.000Z'
    $lShell = New-NvBackgroundLine $shell '2026-10-15T02:50:00.000Z'

    # --- step -----------------------------------------------------------------
    $step = { param($N, $Lines, $Zone = 'Korea Standard Time') New-NvBackgroundCase $N 'step' ([ordered]@{ lines = @($Lines) }) $Zone }
    & $step 'a workflow, an agent and a shell' @($lWf, $lAgent, $lShell)
    & $step 'a workflow by its name alone' @((New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; taskId = 'w2'; workflowName = $null })))
    & $step 'a plain task id is a task' @((New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; taskId = 't1'; taskType = 'local_bash' })))
    & $step 'an empty agent id starts nothing' @((New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; agentId = '' })))
    & $step 'async with neither id: a resumedAgentId beside it is not read' @((New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; resumedAgentId = 'a9' })))
    & $step 'a wake moves the agent to the end, at its time' @($lAgent, $lWf, (New-NvBackgroundNote 'a1'), (New-NvBackgroundLine ([ordered]@{ success = $true; resumedAgentId = 'a1' }) '2026-10-15T02:56:00.000Z'))
    & $step 'a wake with no notice between' @($lAgent, $lWf, (New-NvBackgroundLine ([ordered]@{ resumedAgentId = 'a1' }) '2026-10-15T02:57:00.000Z'))
    & $step 'a shell with an empty id is none' @((New-NvBackgroundLine ([ordered]@{ stdout = ''; backgroundTaskId = '' })))
    & $step 'TaskStop ends a shell' @($lShell, $lAgent, (New-NvBackgroundLine $stop))
    & $step 'a TaskStop that failed ends nothing' @($lShell, '{"type":"user","toolUseResult":"Error: No task found with ID: b1","task_type":"x"}')
    & $step 'a notification ends one' @($lWf, $lAgent, (New-NvBackgroundNote 'a1'))
    & $step 'so does a queued_command copy' @($lWf, (ConvertTo-NvJson ([ordered]@{ type = 'attachment'; attachment = [ordered]@{ type = 'queued_command'; prompt = '<task-notification><task-id>w1</task-id></task-notification>' } }) -Compress))
    & $step 'and a queue-operation copy' @($lWf, $lShell, (ConvertTo-NvJson ([ordered]@{ type = 'queue-operation'; operation = 'enqueue'; content = '<task-notification><task-id>b1</task-id></task-notification>' }) -Compress))
    & $step 'a line that does not parse still ends by its task-id' @($lWf, '{"broken <task-id>w1</task-id>')
    & $step 'status in capitals' @((New-NvBackgroundLine ([ordered]@{ status = 'ASYNC_LAUNCHED'; agentId = 'a2' })))
    & $step 'status true, the word elsewhere' @((New-NvBackgroundLine ([ordered]@{ status = $true; taskId = 'x1'; other = 'async_launched' })))
    & $step 'entrypoint SDK-CLI is print, sdk-ts is not' @((New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; agentId = 'a3' }) '2026-10-15T02:40:00.000Z' 'SDK-CLI'), (New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; agentId = 'a4' }) '2026-10-15T02:41:00.000Z' 'sdk-ts'))
    & $step 'a byte-order mark before the first line' @(([string][char]0xFEFF) + $lWf)
    & $step 'a stamp with no zone' @((New-NvBackgroundLine $agent '2026-10-15T02:40:00.000'))
    & $step 'a stamp with an offset' @((New-NvBackgroundLine $agent '2026-10-15T11:40:00.000+02:00'))
    & $step 'a stamp that is no time' @((New-NvBackgroundLine $agent 'yesterday'))
    & $step 'no stamp' @((New-NvBackgroundLine $agent $null))
    & $step 'a notification is by the id as written; TaskStop is case-blind' @((New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; agentId = 'Abc' })),
        (New-NvBackgroundNote 'abc'), (New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; taskId = 'Def' })),
        (New-NvBackgroundLine ([ordered]@{ task_id = 'DEF'; task_type = 'local_bash' })))
    & $step 'keys differing by case' @((New-NvBackgroundLine $wf).Replace('"taskId":"w1"', '"taskId":"w1","TaskID":"w1b"'))
    & $step 'a number for a task id' @((New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; taskId = 42 })), (New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; taskId = 0; workflowName = 'z' })))
    & $step 'the note: description, else the name, else the command' @((New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; taskId = 'n1'; description = ''; workflowName = 'wn'; command = 'c' })),
        (New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; taskId = 'n2'; command = 'cmd' })), (New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; taskId = 'n3'; runId = '' })))
    & $step 'a list result is none' @((New-NvBackgroundLine @('async_launched', 'x')))
    & $step 'a start line with no id ends what it names' @($lWf, (New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; note = '<task-id>w1</task-id>' })))
    & $step 'Pacific, in the hour the clocks go back' @((New-NvBackgroundLine $agent '2026-11-01T08:30:00.000Z'), (New-NvBackgroundLine $wf '2026-11-01T01:30:00.000')) 'Pacific Standard Time'

    # --- scan -----------------------------------------------------------------
    $all = @($lWf, $lAgent, $lShell, (New-NvBackgroundLine $stop), (New-NvBackgroundNote 'a1'), $lAgent.Replace('"a1"', '"a5"')) -join "`n"
    $scan = { param($N, $Text, $Calls) New-NvBackgroundCase $N 'scan' ([ordered]@{ text = @($Text); calls = @($Calls) }) }
    & $scan 'a small file whole' @($all + "`n") @([ordered]@{ max = 8388608 })
    $note = New-NvBackgroundNote 'w1'
    & $scan 'a last line still being written waits' @($all + "`n" + $note.Substring(0, 40)) @([ordered]@{ max = 8388608 },
        [ordered]@{ max = 8388608; append = @($note.Substring(40) + "`n") })
    & $scan '300 bytes at a time' @($all + "`n") @([ordered]@{ max = 300; untilDone = $true })
    & $scan 'CRLF lines' @(($all -replace "`n", "`r`n") + "`r`n") @([ordered]@{ max = 8388608 })
    & $scan 'a byte-order mark' @(([string][char]0xFEFF) + $lWf + "`n") @([ordered]@{ max = 8388608 })
    & $scan 'an empty file' @('') @([ordered]@{ max = 8388608 })
    & $scan 'one line, no LF yet' @($lWf) @([ordered]@{ max = 8388608 })
    & $scan 'a shrunk file is read again' @($all + "`n") @([ordered]@{ max = 8388608 }, [ordered]@{ max = 8388608; write = @($lWf + "`n") })
    & $scan 'another path starts again' @($lWf + "`n") @([ordered]@{ max = 8388608 }, [ordered]@{ max = 8388608; path = 'other.jsonl'; write = @($lAgent + "`n") })
    # lines longer than a piece: a word the first piece's end cuts in two,
    # one with no word, a word in a long line's first piece
    $pad = New-NvBackgroundLine ([ordered]@{ stdout = 'PAD'; backgroundTaskId = 'b2' }) '2026-10-15T02:54:00.000Z'
    $padAt = $pad.IndexOf('PAD')
    $padN = 40960 - 17 - ($pad.IndexOf('"backgroundTaskId"') - 3)
    $long1 = @($pad.Substring(0, $padAt), [ordered]@{ fill = 'p'; count = $padN }, ($pad.Substring($padAt + 3) + "`n"))
    $mid = (New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; agentId = 'a6'; description = 'two' }) '2026-10-15T02:55:00.000Z') + "`n"
    $big = New-NvBackgroundMsg 'assistant' $null 'BIG'
    $bigAt = $big.IndexOf('BIG')
    $long2 = @($big.Substring(0, $bigAt), [ordered]@{ fill = 'r'; count = 102400 }, ($big.Substring($bigAt + 3) + "`n"))
    $three = (New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; agentId = 'a7'; description = 'three' }) '2026-10-15T02:56:00.000Z') + "`n"
    $endNote = New-NvBackgroundNote 'a6'
    $endAt = $endNote.IndexOf('</task-notification>') + '</task-notification>'.Length
    $long3 = @($endNote.Substring(0, $endAt), [ordered]@{ fill = 'q'; count = 61440 }, ($endNote.Substring($endAt) + "`n"))
    $pieces = @($long1) + @($mid) + @($long2) + @($three) + @($long3)
    & $scan 'long lines whole' $pieces @([ordered]@{ max = 8388608 })
    & $scan 'long lines 300 at a time' $pieces @([ordered]@{ max = 300; untilDone = $true })
    & $scan 'long lines a byte at a time' $pieces @([ordered]@{ max = 1; untilDone = $true })
    & $scan 'a long line with no LF yet' @(($lWf + "`n"), $pad.Substring(0, $padAt), [ordered]@{ fill = 'p'; count = 50000 }) @([ordered]@{ max = 8388608 })
    $filler = ('{"type":"progress","data":"' + ('f' * 990) + '"}' + "`n")
    & $scan 'more than 8 MB takes two calls' @([ordered]@{ fill = $filler; count = 8600 }, ($lWf + "`n")) @([ordered]@{ max = 8388608 }, [ordered]@{ max = 8388608 })

    # --- select ---------------------------------------------------------------
    $sel = { param($N, $Lines, $Rest) $r = [ordered]@{ lines = @($Lines); since = '0001-01-01T00:00:00.0000000Z'; skipPrint = $false; shells = $true; dir = $true; files = [ordered]@{} }
        foreach ($k in $Rest.Keys) { $r[$k] = $Rest[$k] }
        New-NvBackgroundCase $N 'select' $r }
    $lPrint = New-NvBackgroundLine $wf '2026-10-15T02:30:00.000Z' 'sdk-cli'
    $lOld = New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; agentId = 'a0' }) '2026-10-15T01:00:00.000Z'
    $lNoAt = New-NvBackgroundLine ([ordered]@{ status = 'async_launched'; taskId = 't9' }) $null
    & $sel 'all of them' @($lWf, $lAgent, $lShell) ([ordered]@{})
    & $sel 'no shells' @($lWf, $lAgent, $lShell) ([ordered]@{ shells = $false })
    & $sel 'since: before it out, no time kept' @($lOld, $lAgent, $lNoAt) ([ordered]@{ since = '2026-10-15T02:00:00.0000000Z' })
    & $sel 'since at the start itself stays' @($lAgent) ([ordered]@{ since = '2026-10-15T02:40:00.0000000Z' })
    & $sel 'skip print' @($lPrint, $lAgent) ([ordered]@{ skipPrint = $true })
    & $sel 'print kept without skip' @($lPrint, $lAgent) ([ordered]@{})
    & $sel 'a run record written since the start ends a workflow' @($lWf, $lAgent) ([ordered]@{ files = [ordered]@{ 'workflows/wf_run-1.json' = [ordered]@{ text = @('{}'); mtime = '2026-10-15T02:45:00.0000000Z' } } })
    & $sel 'a second before the start still ends it' @($lWf) ([ordered]@{ files = [ordered]@{ 'workflows/wf_run-1.json' = [ordered]@{ text = @('{}'); mtime = '2026-10-15T02:29:59.0000000Z' } } })
    & $sel 'more than a second before is an earlier run' @($lWf) ([ordered]@{ files = [ordered]@{ 'workflows/wf_run-1.json' = [ordered]@{ text = @('{}'); mtime = '2026-10-15T02:29:58.9990000Z' } } })
    & $sel 'a record with no start time ends it' @((New-NvBackgroundLine $wf $null)) ([ordered]@{ files = [ordered]@{ 'workflows/wf_run-1.json' = [ordered]@{ text = @('{}'); mtime = '2020-01-01T00:00:00.0000000Z' } } })
    & $sel 'no session folder: records not looked at' @($lWf) ([ordered]@{ dir = $false; files = [ordered]@{ 'workflows/wf_run-1.json' = [ordered]@{ text = @('{}') } } })
    $done = (New-NvBackgroundMsg 'user' $null) + "`n" + (New-NvBackgroundMsg 'assistant' 'end_turn') + "`n"
    $notDone = (New-NvBackgroundMsg 'user' $null) + "`n" + (New-NvBackgroundMsg 'assistant' 'tool_use') + "`n"
    & $sel 'an agent whose last word ends its turn is over' @($lAgent, $lWf) ([ordered]@{ files = [ordered]@{ 'subagents/agent-a1.jsonl' = [ordered]@{ text = @($done) } } })
    & $sel 'one mid tool call is not' @($lAgent) ([ordered]@{ files = [ordered]@{ 'subagents/agent-a1.jsonl' = [ordered]@{ text = @($notDone) } } })
    & $sel 'one untouched since its start says nothing' @($lAgent) ([ordered]@{ files = [ordered]@{ 'subagents/agent-a1.jsonl' = [ordered]@{ text = @($done); mtime = '2026-10-15T02:39:59.0000000Z' } } })
    & $sel 'a folder named as the agent file is none' @($lAgent) ([ordered]@{ files = [ordered]@{ 'subagents/agent-a1.jsonl/x' = [ordered]@{ text = @($done) } } })

    # --- lastWord -------------------------------------------------------------
    $lw = { param($N, $Text) New-NvBackgroundCase $N 'lastWord' ([ordered]@{ text = @($Text) }) }
    foreach ($s in @('end_turn', 'stop_sequence', 'tool_use', 'refusal', 'max_tokens')) { & $lw "assistant $s" @((New-NvBackgroundMsg 'user' $null) + "`n" + (New-NvBackgroundMsg 'assistant' $s) + "`n") }
    & $lw 'assistant streaming' @((New-NvBackgroundMsg 'assistant' $null))
    & $lw 'user last' @((New-NvBackgroundMsg 'assistant' 'end_turn') + "`n" + (New-NvBackgroundMsg 'user' $null))
    & $lw 'a record with no message after it' @((New-NvBackgroundMsg 'assistant' 'end_turn') + "`n" + '{"type":"ai-title","aiTitle":"t"}' + "`n")
    & $lw 'no message at all' @('{"type":"ai-title","aiTitle":"t"}' + "`n")
    & $lw 'an empty file' @('')
    & $lw 'the last stop_reason counts' @('{"message":{"role":"assistant","stop_reason":"end_turn","x":{"stop_reason":"tool_use"}}}')
    & $lw 'a stop reason in capitals is none' @('{"message":{"role":"assistant","stop_reason":"END_TURN"}}')
    & $lw 'a role in capitals is passed over' @((New-NvBackgroundMsg 'assistant' 'end_turn') + "`n" + '{"message":{"role":"USER"}}')
    & $lw 'keys differing by case are read by words' @('{"message":{"role":"assistant","content":[{"input":{"Path":"a","path":"b"}}],"stop_reason":"end_turn"}}')
    $bigMsg = New-NvBackgroundMsg 'assistant' 'end_turn' 'BIG'
    $bmAt = $bigMsg.IndexOf('BIG')
    & $lw 'a last word of 100 KB' @([ordered]@{ fill = 'p'; count = 71680 }, ("`n" + (New-NvBackgroundMsg 'user' $null) + "`n" + $bigMsg.Substring(0, $bmAt)), [ordered]@{ fill = 'r'; count = 102400 }, ($bigMsg.Substring($bmAt + 3) + "`n"))
    & $lw '90 KB after it' @([ordered]@{ fill = 'p'; count = 71680 }, ("`n" + $bigMsg.Replace('BIG', 'x') + "`n" + '{"type":"attachment","text":"'), [ordered]@{ fill = 't'; count = 92160 }, ('"}' + "`n"))
    & $lw 'a cut first line is read at the next size' @('{"message":{"role":"assistant","stop_reason":"end_turn","pad":"', [ordered]@{ fill = 'p'; count = 70000 }, ('"}' + "`n" + '{"type":"x"}' + "`n"))
    & $lw 'nothing in the last 16 MB' @(((New-NvBackgroundMsg 'assistant' 'end_turn') + "`n"), [ordered]@{ fill = $filler; count = 17000 })

    # --- agentDone ------------------------------------------------------------
    $ad = { param($N, $Calls) New-NvBackgroundCase $N 'agentDone' ([ordered]@{ calls = @($Calls) }) }
    & $ad 'no file' @([ordered]@{ delete = $true; after = $null })
    & $ad 'done, not done, after its start' @([ordered]@{ text = @($done); after = $null }, [ordered]@{ text = @($notDone); after = '2026-10-15T02:00:00.0000000Z' },
        [ordered]@{ text = @($done); after = '2026-10-15T03:00:00.0000000Z' }, [ordered]@{ text = @($done); after = '2026-10-15T03:00:00.0010000Z' })
    $sameLen = $done.Replace('end_turn', 'tool_use')
    & $ad 'kept by length and time' @([ordered]@{ text = @($done); mtime = '2026-10-15T02:59:00.0000000Z'; after = $null },
        [ordered]@{ text = @($sameLen); mtime = '2026-10-15T02:59:00.0000000Z'; after = $null }, [ordered]@{ text = @($sameLen); mtime = '2026-10-15T02:59:01.0000000Z'; after = $null })
    & $ad 'a file with no answer, then one' @([ordered]@{ text = @([ordered]@{ fill = $filler; count = 17000 }); mtime = '2026-10-15T02:59:00.0000000Z'; after = $null },
        [ordered]@{ text = @($done); mtime = '2026-10-15T02:59:00.0000000Z'; after = $null })

    # --- shellCount -----------------------------------------------------------
    $sc = { param($N, $Rest) $r = [ordered]@{ pids = @(4242); windows = $true; rows = $null; age = 0; seam = $null }
        foreach ($k in $Rest.Keys) { $r[$k] = $Rest[$k] }
        New-NvBackgroundCase $N 'shellCount' $r }
    $rows = @('4242|bash.exe', '4242|BASH.EXE', '4242|zsh', '4242|sh', '4242|dash.exe', '4242|fish', '4242|pwsh.exe', '4242|bash.exe.bak', '4242|node.exe',
        '4243|bash.exe', '0|bash', '|bash', ' 4242|bash')
    & $sc 'the shells under one pid' ([ordered]@{ rows = $rows })
    & $sc 'under two' ([ordered]@{ pids = @(4242, 4243, 0, -5); rows = $rows })
    & $sc 'none of them' ([ordered]@{ pids = @(7); rows = $rows })
    & $sc 'no pids' ([ordered]@{ pids = @(0, -1); rows = $rows })
    & $sc 'no list' ([ordered]@{ rows = $null })
    & $sc 'not Windows' ([ordered]@{ windows = $false; rows = $rows })
    & $sc 'the list kept under 3 s' ([ordered]@{ rows = $rows; age = 2.9 })
    # a list taken again is the real one, which names no parent 4243 (no
    # Windows pid is odd), so 0 where the kept list says 1
    & $sc 'the list taken again at 3 s' ([ordered]@{ pids = @(4243); rows = $rows; age = 3 })
    & $sc 'the list kept from later than now is taken again' ([ordered]@{ pids = @(4243); rows = $rows; age = -1 })
    & $sc 'the kept list, the same pid' ([ordered]@{ pids = @(4243); rows = $rows; age = 2.9 })
    & $sc 'the seam sums' ([ordered]@{ pids = @(1, 2); seam = [ordered]@{ '1' = 1; '2' = 2 } })
    & $sc 'the seam unknown for one' ([ordered]@{ pids = @(1, 3); seam = [ordered]@{ '1' = 1; '3' = $null } })
    & $sc 'the seam off Windows' ([ordered]@{ pids = @(1); windows = $false; seam = [ordered]@{ '1' = 4 } })

    # --- update ---------------------------------------------------------------
    $up = { param($N, $Entries, $Texts, $Passes, $Rest, $Zone = 'Korea Standard Time', $Now = '2026-10-15T03:00:00.0000000Z')
        $r = [ordered]@{ entries = @($Entries); texts = $Texts; slice = 'none'; whole = $false; windows = $false; seam = $null; passes = @($Passes) }
        if ($Rest) { foreach ($k in $Rest.Keys) { $r[$k] = $Rest[$k] } }
        New-NvBackgroundCase $N 'update' $r $Zone $Now }
    $hourAgo = 1792029600000   # 2026-10-15T02:00:00Z
    $e1 = [ordered]@{ sid = 's1'; pid = 4242; status = 'idle'; kind = 'interactive'; entrypoint = 'claude-vscode'; startedAt = $hourAgo }
    $eBusy = [ordered]@{ sid = 's1'; pid = 4242; status = 'Busy'; kind = 'interactive'; entrypoint = 'claude-vscode'; startedAt = $hourAgo }
    $eLate = [ordered]@{ sid = 's1'; pid = 4242; status = 'idle'; kind = 'interactive'; entrypoint = 'claude-vscode'; startedAt = 1792032900000 }   # 02:55Z
    $ePrint = [ordered]@{ sid = 'S1'; pid = 5151; status = 'busy'; kind = 'print'; entrypoint = 'sdk-cli'; startedAt = $hourAgo }
    $eUpper = [ordered]@{ sid = 'S1'; pid = 4242; status = 'idle'; kind = 'interactive'; entrypoint = 'sdk-cli'; startedAt = $hourAgo }
    $eSdk = [ordered]@{ sid = 's1'; pid = 5252; status = 'idle'; kind = 'interactive'; entrypoint = 'sdk-ts'; startedAt = $hourAgo }
    $e2 = [ordered]@{ sid = 's2'; pid = 4343; status = 'idle'; kind = 'interactive'; entrypoint = 'cli'; startedAt = $hourAgo }
    $t1 = [ordered]@{ s1 = 's1.jsonl' }
    $t12 = [ordered]@{ s1 = 's1.jsonl'; s2 = 's2.jsonl' }
    $f = { param($Text, $Mtime) $o = [ordered]@{ text = @($Text) }; if ($Mtime) { $o['mtime'] = $Mtime }; $o }
    $pass = { param($Files, $Live = @(0), $Alive = @(0)) [ordered]@{ files = $Files; live = @($Live); alive = @($Alive) } }
    & $up 'an idle chat with a workflow out' @($e1) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lWf + "`n")) })))
    & $up 'busy says nothing, and keeps its reading' @($e1, $eBusy) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lWf + "`n")) })), (& $pass $null @(1) @(1)))
    & $up 'a start before the process' @($eLate) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lWf + "`n")) })))
    & $up 'a transcript untouched since the process started' @($eLate) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lWf + "`n") '2026-10-15T02:54:00.0000000Z') })))
    & $up 'no transcript path, no file' @($e1, $e2) ([ordered]@{ s2 = 's2.jsonl' }) @((& $pass $null @(0, 1) @(0, 1)))
    & $up 'a print run alive keeps what print made' @($e1, $ePrint) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lPrint + "`n")) }) @(0) @(0, 1)), (& $pass $null @(0) @(0)))
    & $up 'an SDK entrypoint counts as print' @($e1, $eSdk) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lPrint + "`n")) }) @(0) @(0, 1)))
    $lShell2 = New-NvBackgroundLine ([ordered]@{ stdout = ''; backgroundTaskId = 'b2' }) '2026-10-15T02:56:00.000Z'
    & $up 'shells: the newest as many as run' @($e1) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lShell + "`n" + $lShell2 + "`n")) }))) ([ordered]@{ seam = [ordered]@{ '4242' = 1 } })
    & $up 'shells: none running' @($e1) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lShell + "`n" + $lWf + "`n")) }))) ([ordered]@{ seam = [ordered]@{ '4242' = 0 } })
    & $up 'shells: unknown keeps them all' @($e1) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lShell + "`n" + $lShell2 + "`n")) }))) ([ordered]@{ seam = [ordered]@{ '4242' = $null } })
    & $up 'shells: off Windows with no seam, unknown' @($e1) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lShell + "`n")) })))
    & $up 'shells under a print run count' @($e1, $ePrint) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lShell + "`n" + $lShell2 + "`n")) }) @(0) @(0, 1))) ([ordered]@{ seam = [ordered]@{ '4242' = 0; '5151' = 2 } })
    & $up 'a mix, and the oldest start' @($e1) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lAgent + "`n" + $lShell + "`n" + $lWf + "`n" + $lNoAt + "`n")) }))) ([ordered]@{ seam = [ordered]@{ '4242' = 3 } })
    $sub = [ordered]@{ 's1.jsonl' = (& $f ($lAgent + "`n" + $lWf + "`n")); 's1/subagents/agent-a1.jsonl' = (& $f $done); 's1/workflows/wf_run-1.json' = (& $f '{}') }
    & $up 'the session folder ends an agent and a workflow' @($e1) $t1 @((& $pass $sub))
    & $up 'late: the first transcript is read, the next waits' @($e1, $e2) $t12 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lWf + "`n")); 's2.jsonl' = (& $f ($lAgent + "`n")) }) @(0, 1) @(0, 1)),
        (& $pass $null @(0, 1) @(0, 1))) ([ordered]@{ slice = 'late' })
    & $up 'late and whole: both' @($e1, $e2) $t12 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lWf + "`n")); 's2.jsonl' = (& $f ($lAgent + "`n")) }) @(0, 1) @(0, 1))) ([ordered]@{ slice = 'late'; whole = $true })
    & $up 'late: a transcript read before keeps its word' @($e1, $e2) $t12 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lWf + "`n")); 's2.jsonl' = (& $f ($lAgent + "`n")) }) @(0, 1) @(0, 1)),
        (& $pass ([ordered]@{ 's1.jsonl' = [ordered]@{ text = @($lShell + "`n"); append = $true }; 's2.jsonl' = [ordered]@{ text = @((New-NvBackgroundNote 'a1') + "`n"); append = $true } }) @(0, 1) @(0, 1))) ([ordered]@{ slice = 'late' })
    & $up 'a chat that left: its reading is dropped' @($e1, $e2) $t12 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lWf + "`n")); 's2.jsonl' = (& $f ($lAgent + "`n")) }) @(0, 1) @(0, 1)), (& $pass $null @(1) @(1)))
    $huge = [ordered]@{ text = @([ordered]@{ fill = $filler; count = 8600 }, ($lWf + "`n")) }
    & $up 'a long transcript counts once read to its end' @($e1) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = $huge })), (& $pass $null))
    & $up 'whole reads it in one pass' @($e1) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = $huge }))) ([ordered]@{ whole = $true })
    $eNoStart = [ordered]@{ sid = 's1'; pid = 4000004; status = 'idle'; kind = ''; entrypoint = ''; startedAt = $null }
    $eBadStart = [ordered]@{ sid = 's1'; pid = 4000008; status = 'idle'; kind = 'interactive'; entrypoint = ''; startedAt = 'soon' }
    $lAncient = New-NvBackgroundLine $wf '2020-01-01T00:00:00.000Z'
    & $up 'no start time and no process: every start counts' @($eNoStart) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lAncient + "`n")) })))
    & $up 'a start time that is no number' @($eBadStart) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lAncient + "`n")) })))
    $eProcStart = [ordered]@{ sid = 's1'; pid = 4000012; status = 'idle'; kind = 'interactive'; entrypoint = ''; startedAt = $null }
    & $up 'no start time: the process''s own' @($eProcStart) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lAncient + "`n" + $lWf + "`n")) }))) ([ordered]@{
            procs = @([ordered]@{ pid = 4000012; parent = 1; name = 'claude'; start = 134365044000000000 }) })   # 2026-10-15T02:20Z
    & $up 'the earliest process of the chat' @($eLate, $e1) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lWf + "`n")) }) @(0, 1) @(0, 1)))
    & $up 'the sid as the registry spells it' @($eUpper) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ($lPrint + "`n")) }) @(0) @(0)))
    $ePac = [ordered]@{ sid = 's1'; pid = 4242; status = 'idle'; kind = 'interactive'; entrypoint = 'cli'; startedAt = 1793516400000 }   # 2026-11-01T07:00Z
    & $up 'Pacific: a start in the repeated hour' @($ePac) $t1 @((& $pass ([ordered]@{ 's1.jsonl' = (& $f ((New-NvBackgroundLine $agent '2026-11-01T08:30:00.000Z') + "`n")) }))) $null 'Pacific Standard Time' '2026-11-01T09:45:00.0000000Z'

    # --- tasks ----------------------------------------------------------------
    # Get-ChatBackgroundTasks, each at -SkipPrint:$false and -SkipPrint:$true
    # (Show it's judgement asks for true: no print-mode process of the chat
    # still lives). `missing` writes no transcript.
    $tk = { param($N, $Text, $Rest) $r = [ordered]@{ text = @($Text); since = '0001-01-01T00:00:00.0000000Z'; skipPrint = $false; missing = $false; files = [ordered]@{} }
        foreach ($k in $Rest.Keys) { $r[$k] = $Rest[$k] }
        New-NvBackgroundCase $N 'tasks' $r }
    $lPrintAgent = New-NvBackgroundLine $agent '2026-10-15T02:40:00.000Z' 'sdk-cli'
    foreach ($sp in @($false, $true)) {
        & $tk "a print-mode run's agent, skipPrint $sp" @($lPrintAgent + "`n" + $lWf + "`n") ([ordered]@{ skipPrint = $sp })
        & $tk "a print-mode workflow beside a window's agent, skipPrint $sp" @($lPrint + "`n" + $lAgent + "`n") ([ordered]@{ skipPrint = $sp })
    }
    & $tk 'a shell is left out' @($lShell + "`n" + $lAgent + "`n") ([ordered]@{})
    & $tk 'since: before it out, no time kept' @($lOld + "`n" + $lAgent + "`n" + $lNoAt + "`n") ([ordered]@{ since = '2026-10-15T02:00:00.0000000Z' })
    & $tk 'a notification ends one' @($lWf + "`n" + $lAgent + "`n" + (New-NvBackgroundNote 'a1') + "`n") ([ordered]@{})
    $sd = [ordered]@{ 't/subagents/agent-a1.jsonl' = [ordered]@{ text = @($done) }; 't/workflows/wf_run-1.json' = [ordered]@{ text = @('{}') } }
    & $tk 'the session folder ends an agent and a workflow, print or not' @($lPrintAgent + "`n" + $lWf + "`n") ([ordered]@{ files = $sd })
    & $tk 'CRLF lines and an unterminated last line' @(($lWf + "`r`n" + $lAgent + "`r`n" + $lNoAt)) ([ordered]@{})
    & $tk 'a lone CR ends a line' @(($lWf + "`r" + $lAgent)) ([ordered]@{})
    & $tk 'a byte-order mark and a blank line' @((([string][char]0xFEFF) + $lWf + "`n`n" + $lAgent + "`n")) ([ordered]@{})
    & $tk 'an empty file' @('') ([ordered]@{})
    & $tk 'no file' @('') ([ordered]@{ missing = $true })
} -Expect {
    param($In, $Name)
    # the answer goes out in a holder: a list would be unrolled on its way
    # through the blocks
    $held = Use-NvTimeZone ([string]$In.zone) {
            Use-NvClock ([string]$In.now) {
                $wasSeam = $script:ChatShellChildSeam
                $wasList = $script:ChatShellChildList
                $wasWin = $script:ChatqIsWindows
                $script:ChatAgentDoneCache = @{}
                $script:ChatShellChildList = $null
                try {
                    $dir = Enter-NvData $Name
                    $now = [string]$In.now
                    $ans = switch ([string]$In.fn) {
                        'step' { ConvertTo-NvBackgroundOpen (New-NvBackgroundOpen $In.lines) }
                        'scan' {
                            $p = Join-Path $dir 't.jsonl'
                            Write-NvBackgroundFile $dir 't.jsonl' ([pscustomobject]@{ text = $In.text }) $now
                            $st = @{}
                            , @(foreach ($c in @($In.calls)) {
                                    if ($c.PSObject.Properties['path'] -and $c.path) { $p = Join-Path $dir ([string]$c.path) }
                                    if ($c.PSObject.Properties['write'] -and $null -ne $c.write) { Write-NvBackgroundFile $dir (Split-Path $p -Leaf) ([pscustomobject]@{ text = $c.write }) $now }
                                    if ($c.PSObject.Properties['append'] -and $null -ne $c.append) { Write-NvBackgroundFile $dir (Split-Path $p -Leaf) ([pscustomobject]@{ text = $c.append; append = $true }) $now }
                                    $n = 0
                                    do { Update-ChatBackgroundScan $st $p ([int64]$c.max); $n++ } while ($c.PSObject.Properties['untilDone'] -and $c.untilDone -and -not $st.Done -and $n -lt 400)
                                    [ordered]@{ offset = [int64]$st.Offset; done = [bool]$st.Done; calls = $n; open = @(@($st.Open.Keys) | ForEach-Object { [string]$_ }) }
                                })
                        }
                        'select' {
                            $sd = Join-Path $dir 's1'
                            Write-NvBackgroundFiles $sd $In.files $now
                            $since = (Get-NvBackgroundTime ([string]$In.since)).ToLocalTime()
                            $o = New-NvBackgroundOpen $In.lines
                            , @(Select-ChatBackgroundOpen $o $since -SkipPrint:([bool]$In.skipPrint) -Shells:([bool]$In.shells) -SessionDir $(if ($In.dir) { $sd } else { '' }) | ForEach-Object { [string]$_.Id })
                        }
                        'tasks' {
                            # the session folder is the transcript's name without its extension
                            if (-not $In.missing) { Write-NvBackgroundFile $dir 't.jsonl' ([pscustomobject]@{ text = $In.text }) $now }
                            Write-NvBackgroundFiles $dir $In.files $now
                            $since = (Get-NvBackgroundTime ([string]$In.since)).ToLocalTime()
                            , @(Get-ChatBackgroundTasks (Join-Path $dir 't.jsonl') $since -SkipPrint:([bool]$In.skipPrint) | ForEach-Object { [string]$_ })
                        }
                        'lastWord' {
                            Write-NvBackgroundFile $dir 'a.jsonl' ([pscustomobject]@{ text = $In.text }) $now
                            Read-ChatLastWord (Join-Path $dir 'a.jsonl')
                        }
                        'agentDone' {
                            , @(foreach ($c in @($In.calls)) {
                                    Write-NvBackgroundFile $dir 'agent-a1.jsonl' $c $now
                                    $after = if ($c.after) { (Get-NvBackgroundTime ([string]$c.after)).ToLocalTime() } else { $null }
                                    Test-ChatAgentDone (Join-Path $dir 'agent-a1.jsonl') $after
                                })
                        }
                        'shellCount' {
                            $script:ChatqIsWindows = [bool]$In.windows
                            if ($null -ne $In.seam) {
                                $answers = @{}
                                foreach ($pr in $In.seam.PSObject.Properties) { $answers[[int]$pr.Name] = $(if ($null -eq $pr.Value) { $null } else { [int]$pr.Value }) }
                                $script:ChatShellChildSeam = { param($p) $answers[[int]$p] }.GetNewClosure()
                            }
                            else { $script:ChatShellChildSeam = $null }
                            $rs = if ($null -eq $In.rows) { $null } else { [string[]]@($In.rows) }
                            $script:ChatShellChildList = @{ At = (Get-Date).AddSeconds(-[double]$In.age); Rows = $rs }
                            $pids = [int[]]@(foreach ($x in @($In.pids)) { [int]$x })
                            Get-ChatShellChildCount $pids
                        }
                        'update' {
                            $script:ChatqIsWindows = [bool]$In.windows
                            if ($null -ne $In.seam) {
                                $answers = @{}
                                foreach ($pr in $In.seam.PSObject.Properties) { $answers[[int]$pr.Name] = $(if ($null -eq $pr.Value) { $null } else { [int]$pr.Value }) }
                                $script:ChatShellChildSeam = { param($p) $answers[[int]$p] }.GetNewClosure()
                            }
                            else { $script:ChatShellChildSeam = $null }
                            if ($In.PSObject.Properties['procs']) {
                                # Get-ChatqEntryStart's Get-Process, over the case's table
                                $table = @(foreach ($q in @($In.procs)) { [pscustomobject]@{ Id = [int]$q.pid; StartTime = [datetime]::FromFileTime([long]$q.start) } })
                                function Get-Process {
                                    [CmdletBinding()] param([int]$Id)
                                    $q = @($table | Where-Object { $_.Id -eq $Id })
                                    if (-not $q.Count) { throw "no process $Id" }
                                    $q[0]
                                }
                            }
                            $entries = @(foreach ($e in @($In.entries)) { Get-NvBackgroundEntry $e })
                            $texts = @{}
                            foreach ($tp in $In.texts.PSObject.Properties) { $texts[$tp.Name] = @{ Path = (Join-Path $dir ([string]$tp.Value)) } }
                            $cache = @{}
                            $whole = [bool]$In.whole
                            , @(foreach ($ps in @($In.passes)) {
                                    Write-NvBackgroundFiles $dir $ps.files $now
                                    $live = @(foreach ($i in @($ps.live)) { $entries[[int]$i] })
                                    $alive = @(foreach ($i in @($ps.alive)) { $entries[[int]$i] })
                                    $bg = if ([string]$In.slice -eq 'late') {
                                        $sw = [System.Diagnostics.Stopwatch]::StartNew()
                                        Update-ChatOverlayBackground $cache $live $alive $texts $sw -SliceMs -1 -Whole:$whole
                                    }
                                    else { Update-ChatOverlayBackground $cache $live $alive $texts $null -Whole:$whole }
                                    $sids = [string[]]@($bg.Keys)
                                    [Array]::Sort($sids, [StringComparer]::Ordinal)
                                    $files = [string[]]@(foreach ($k in @($cache.Keys)) { ([string]$k).Substring($dir.Length + 1) })
                                    [Array]::Sort($files, [StringComparer]::Ordinal)
                                    [ordered]@{
                                        bg    = @(foreach ($s in $sids) {
                                                $b = $bg[$s]
                                                [ordered]@{ sid = $s; count = [int]$b.Count; workflows = [int]$b.Workflows; agents = [int]$b.Agents; shells = [int]$b.Shells
                                                    since = $(if ($null -ne $b.Since) { [int64]$b.Since } else { $null }) }
                                            })
                                        cache = @($files)
                                    }
                                })
                        }
                        default { throw "a case of fn '$($In.fn)'" }
                    }
                    @{ v = $ans }
                }
                finally {
                    $script:ChatShellChildSeam = $wasSeam
                    $script:ChatShellChildList = $wasList
                    $script:ChatqIsWindows = $wasWin
                    $script:ChatAgentDoneCache = @{}
                }
            }
        }
    return , $held.v
}
