# tests/vectors/overlay-judge.ps1: native/vectors/overlay-judge.json, who holds
# a chat when the chip opens it: Test-ChatVsCodeOwned and Stop-ChatIdleProcess
# -JudgeOnly (src/live-chats.ps1), with Test-ChatPrintLive and
# Get-ChatBackgroundTasks -SkipPrint (src/chatrm.ps1) under it. The Rust twin is
# native/overlay/collect/src/judge.rs; its runner is
# native/overlay/collect/tests/judge.rs. Kinds of input:
#
# - owned: Test-ChatVsCodeOwned of an entrypoint, a parent's name and the two
#   starts (FILETIMEs, null for none).
# - judge: Stop-ChatIdleProcess -JudgeOnly over input.entries, the live
#   registry (sid, pid, status, kind, entrypoint, startedAt in epoch ms), for
#   input.sid; the answer is OldProcess and HostPids. input.parents is what
#   $script:ChatParentSeam answers, by the entry's pid: {pid, name, start} or
#   null. The pids are odd, so Get-Process finds none of them and no child
#   start is known: a start is compared in the owned cases. input.transcript
#   is file (written from input.text, a list of strings joined, with mtime), missing
#   (a path with no file) or none (no path); input.files are more files under
#   the case's data/, named from it with their text and mtime (a workflow's
#   run record, which ends it).
#
# Every case runs in Korea Standard Time.

function Get-NvJudgeMs([string]$At) {
    return ([DateTimeOffset]::Parse($At, $script:NvInv)).ToUnixTimeMilliseconds()
}

function New-NvJudgeCase([string]$Name, [string]$Kind, $Rest) {
    $in = [ordered]@{ kind = $Kind; zone = 'Korea Standard Time' }
    foreach ($k in $Rest.Keys) { $in[$k] = $Rest[$k] }
    return [ordered]@{ name = "$Kind $Name"; input = $in }
}

function New-NvJudgeEntry([string]$Sid, [int]$EntryPid, [string]$Status = 'idle', [string]$Kind = 'interactive', [string]$Ep = 'claude-vscode', [string]$Start = '2026-10-15T02:00:00.000Z') {
    return [ordered]@{ sid = $Sid; pid = $EntryPid; status = $Status; kind = $Kind; entrypoint = $Ep; startedAt = (Get-NvJudgeMs $Start) }
}

function New-NvJudgeParent([int]$ParentPid, [string]$Name = 'Code', $Start = 134365000000000000) {
    return [ordered]@{ pid = $ParentPid; name = $Name; start = $Start }
}

function New-NvJudgeLine($Result, [string]$At, [string]$Entrypoint = 'claude-vscode') {
    # a tool result line as Claude Code writes it
    return (ConvertTo-NvJson ([ordered]@{ type = 'user'
                message = [ordered]@{ role = 'user'; content = @([ordered]@{ tool_use_id = 'toolu_bg'; type = 'tool_result'; content = 'launched' }) }
                toolUseResult = $Result; timestamp = $At; sessionId = 's1'; entrypoint = $Entrypoint }) -Compress)
}

function New-NvJudgeNote([string]$Id) {
    return (ConvertTo-NvJson ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'
                content = "<task-notification>`n<task-id>$Id</task-id>`n<status>completed</status>`n</task-notification>" }; timestamp = '2026-10-15T02:55:00.000Z' }) -Compress)
}

function Write-NvJudgeFile([string]$Path, $Text, [string]$Mtime) {
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Path) -Force
    [IO.File]::WriteAllText($Path, (-join @($Text)), $script:NvUtf8)
    [IO.File]::SetLastWriteTimeUtc($Path, ([datetime]::Parse($Mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)).ToUniversalTime())
}

Register-NvVector -Name 'overlay-judge' -About "Who holds a chat when the chip opens it: Test-ChatVsCodeOwned and Stop-ChatIdleProcess -JudgeOnly, with Test-ChatPrintLive and Get-ChatBackgroundTasks -SkipPrint under it" -Cases {
    $wf = [ordered]@{ status = 'async_launched'; taskId = 'w1'; taskType = 'local_workflow'; workflowName = 'review'; runId = 'wf_run-1' }
    $agent = [ordered]@{ isAsync = $true; status = 'async_launched'; agentId = 'a1'; description = 'map it' }
    $shell = [ordered]@{ stdout = ''; stderr = ''; interrupted = $false; isImage = $false; backgroundTaskId = 'b1' }
    $lWf = (New-NvJudgeLine $wf '2026-10-15T02:30:00.000Z') + "`n"
    $lWfOld = (New-NvJudgeLine $wf '2026-10-15T01:30:00.000Z') + "`n"
    $lAgent = (New-NvJudgeLine $agent '2026-10-15T02:40:00.000Z') + "`n"
    $lShell = (New-NvJudgeLine $shell '2026-10-15T02:50:00.000Z') + "`n"
    $lPrint = (New-NvJudgeLine $wf '2026-10-15T02:30:00.000Z' 'sdk-cli') + "`n"
    $lNote = (New-NvJudgeNote 'w1') + "`n"

    # --- owned --------------------------------------------------------------
    $early = 134365000000000000
    $late = 134365000010000000   # a second later
    $own = { param($N, $Ep, $Parent, $PStart, $CStart) New-NvJudgeCase $N 'owned' ([ordered]@{ entrypoint = $Ep; parent = $Parent; parentStart = $PStart; childStart = $CStart }) }
    & $own 'claude-vscode under Code' 'claude-vscode' 'Code' $null $null
    & $own 'no entrypoint passes' '' 'Code' $null $null
    & $own 'the entrypoint in another case' 'Claude-VSCode' 'Code' $null $null
    & $own 'a cli entrypoint is not a window''s' 'cli' 'Code' $null $null
    & $own 'an SDK entrypoint is not a window''s' 'sdk-cli' 'Code' $null $null
    & $own 'a shell for a parent' 'claude-vscode' 'pwsh' $null $null
    & $own 'Code - Insiders' 'claude-vscode' 'Code - Insiders' $null $null
    & $own 'code in lower case' 'claude-vscode' 'code' $null $null
    & $own 'CODE - INSIDERS in upper case' 'claude-vscode' 'CODE - INSIDERS' $null $null
    & $own 'Code.exe is not the name' 'claude-vscode' 'Code.exe' $null $null
    & $own 'Code Helper is not Code' 'claude-vscode' 'Code Helper' $null $null
    & $own 'no parent name' 'claude-vscode' '' $null $null
    & $own 'the parent started first' 'claude-vscode' 'Code' $early $late
    & $own 'the parent started later: its pid was reused' 'claude-vscode' 'Code' $late $early
    & $own 'both started together' 'claude-vscode' 'Code' $early $early
    & $own 'only the parent''s start is known' 'claude-vscode' 'Code' $late $null
    & $own 'only the child''s start is known' 'claude-vscode' 'Code' $null $early
    & $own 'a cli entrypoint is not a window''s whatever the starts' 'cli' 'Code' $early $late

    # --- judge --------------------------------------------------------------
    $j = {
        param($N, $Sid, $Entries, $Parents, $Extra = $null)
        $r = [ordered]@{ sid = $Sid; entries = @($Entries); parents = $Parents; transcript = 'none' }
        if ($Extra) { foreach ($k in $Extra.Keys) { $r[$k] = $Extra[$k] } }
        New-NvJudgeCase $N 'judge' $r
    }
    $e1 = New-NvJudgeEntry 's1' 4000001
    $e2 = New-NvJudgeEntry 's1' 4000003
    $p1 = [ordered]@{ '4000001' = (New-NvJudgeParent 4000101) }
    $p12 = [ordered]@{ '4000001' = (New-NvJudgeParent 4000101); '4000003' = (New-NvJudgeParent 4000101) }
    $p12b = [ordered]@{ '4000001' = (New-NvJudgeParent 4000101); '4000003' = (New-NvJudgeParent 4000103 'Code - Insiders') }
    $file = { param($Text, $Mtime = '2026-10-15T03:00:00.000Z') [ordered]@{ transcript = 'file'; text = @($Text); mtime = $Mtime } }

    & $j 'no entries at all' 's1' @() ([ordered]@{})
    & $j 'no entry of this chat' 's1' @((New-NvJudgeEntry 's2' 4000005)) ([ordered]@{ '4000005' = (New-NvJudgeParent 4000105) })
    & $j 'an idle window process' 's1' @($e1) $p1
    & $j 'the sid in another case' 'S1' @($e1) $p1
    & $j 'no kind and no entrypoint is a window''s too' 's1' @((New-NvJudgeEntry 's1' 4000001 'idle' '' '')) $p1
    & $j 'print mode by its SDK entrypoint' 's1' @($e1, (New-NvJudgeEntry 's1' 4000007 'idle' 'interactive' 'sdk-cli')) ([ordered]@{ '4000001' = (New-NvJudgeParent 4000101) })
    & $j 'print mode by its kind' 's1' @($e1, (New-NvJudgeEntry 's1' 4000007 'idle' 'print' 'sdk-cli')) ([ordered]@{ '4000001' = (New-NvJudgeParent 4000101) })
    & $j 'a kind that is not interactive is print mode too' 's1' @((New-NvJudgeEntry 's1' 4000007 'idle' 'bg' '')) ([ordered]@{})
    & $j 'an SDK entrypoint in another case is not print mode' 's1' @((New-NvJudgeEntry 's1' 4000001 'idle' 'interactive' 'SDK-CLI')) $p1
    & $j 'another chat''s print run is nothing to this one' 's1' @($e1, (New-NvJudgeEntry 's2' 4000007 'idle' 'print' 'sdk-cli')) $p1
    & $j 'busy' 's1' @((New-NvJudgeEntry 's1' 4000001 'busy')) $p1
    & $j 'waiting, in another case' 's1' @((New-NvJudgeEntry 's1' 4000001 'Waiting')) $p1
    & $j 'one of two busy' 's1' @($e1, (New-NvJudgeEntry 's1' 4000003 'busy')) $p12
    & $j 'two entries under one parent' 's1' @($e1, $e2) $p12
    & $j 'two parents, in the entries'' order' 's1' @($e1, $e2) $p12b
    & $j 'two parents, the other order' 's1' @($e2, $e1) $p12b
    & $j 'a parent pid of 0 is no host' 's1' @($e1) ([ordered]@{ '4000001' = (New-NvJudgeParent 0) })
    & $j 'a terminal parent' 's1' @($e1) ([ordered]@{ '4000001' = (New-NvJudgeParent 4000101 'pwsh') })
    & $j 'a null parent' 's1' @($e1) ([ordered]@{ '4000001' = $null })
    & $j 'a cli entrypoint under Code is a terminal''s' 's1' @((New-NvJudgeEntry 's1' 4000001 'idle' 'interactive' 'cli')) $p1
    & $j 'a window and a terminal: other, the window''s host kept' 's1' @($e1, $e2) ([ordered]@{ '4000001' = (New-NvJudgeParent 4000101); '4000003' = (New-NvJudgeParent 4000103 'bash') })
    & $j 'a terminal first, then a window: other, the host kept' 's1' @($e2, $e1) ([ordered]@{ '4000001' = (New-NvJudgeParent 4000101); '4000003' = (New-NvJudgeParent 4000103 'bash') })
    & $j 'a terminal''s claude mid-turn is other, not held' 's1' @((New-NvJudgeEntry 's1' 4000001 'busy' 'interactive' 'cli')) $p1
    & $j 'a window busy beside a terminal idle' 's1' @((New-NvJudgeEntry 's1' 4000001 'busy'), (New-NvJudgeEntry 's1' 4000003 'idle' 'interactive' 'cli')) $p12
    & $j 'a held chat with an unowned parent' 's1' @((New-NvJudgeEntry 's1' 4000001 'busy')) ([ordered]@{ '4000001' = $null })

    # background work, after the transcript's own start
    & $j 'a workflow out after the start' 's1' @($e1) $p1 (& $file $lWf)
    & $j 'the same workflow, ended' 's1' @($e1) $p1 (& $file ($lWf + $lNote))
    & $j 'an agent out' 's1' @($e1) $p1 (& $file $lAgent)
    & $j 'a background Bash alone holds nothing' 's1' @($e1) $p1 (& $file $lShell)
    & $j 'a start before the process started is ignored' 's1' @($e1) $p1 (& $file $lWfOld)
    & $j 'a print-mode run''s start is left out' 's1' @($e1) $p1 (& $file $lPrint)
    & $j 'the last line has no newline' 's1' @($e1) $p1 (& $file ($lWf.TrimEnd("`n")))
    & $j 'CRLF line ends and a BOM' 's1' @($e1) $p1 (& $file (([string][char]0xFEFF) + ($lAgent -replace "`n", "`r`n")))
    & $j 'CR alone ends a line' 's1' @($e1) $p1 (& $file (($lAgent + $lNote) -replace "`n", "`r"))
    & $j 'a transcript untouched since the process started' 's1' @($e1) $p1 (& $file $lWf '2026-10-15T01:00:00.000Z')
    & $j 'a transcript written at the very start' 's1' @($e1) $p1 (& $file $lWf '2026-10-15T02:00:00.000Z')
    & $j 'each entry counts from its own start' 's1' @($e1, (New-NvJudgeEntry 's1' 4000003 'idle' 'interactive' 'claude-vscode' '2026-10-15T01:00:00.000Z')) $p12 (& $file $lWfOld)
    & $j 'a process started after the work began' 's1' @((New-NvJudgeEntry 's1' 4000001 'idle' 'interactive' 'claude-vscode' '2026-10-15T02:45:00.000Z')) $p1 (& $file $lWf)
    & $j 'no transcript path' 's1' @($e1) $p1 ([ordered]@{ transcript = 'none' })
    & $j 'a transcript that is not there' 's1' @($e1) $p1 ([ordered]@{ transcript = 'missing' })
    & $j 'busy is held before the transcript is read' 's1' @((New-NvJudgeEntry 's1' 4000001 'busy')) $p1 ([ordered]@{ transcript = 'missing' })
    & $j 'work out beside a terminal: other' 's1' @((New-NvJudgeEntry 's1' 4000001 'idle' 'interactive' 'cli')) $p1 (& $file $lWf)
    & $j 'work out, and the host named' 's1' @($e1, $e2) $p12b (& $file $lWf)
    $rec = [ordered]@{ transcript = 'file'; text = @($lWf); mtime = '2026-10-15T03:00:00.000Z'
        files = [ordered]@{ 't/workflows/wf_run-1.json' = [ordered]@{ text = @('{}'); mtime = '2026-10-15T02:45:00.000Z' } } }
    & $j 'a workflow whose run record is newer than its start' 's1' @($e1) $p1 $rec
    $old = [ordered]@{ transcript = 'file'; text = @($lWf); mtime = '2026-10-15T03:00:00.000Z'
        files = [ordered]@{ 't/workflows/wf_run-1.json' = [ordered]@{ text = @('{}'); mtime = '2026-10-15T02:00:00.000Z' } } }
    & $j 'a run record older than its start does not end it' 's1' @($e1) $p1 $old
    $msg = { param($Role, $Stop) (ConvertTo-NvJson ([ordered]@{ type = $Role; message = [ordered]@{ role = $Role; stop_reason = $Stop; content = @([ordered]@{ type = 'text'; text = 'x' }) }; timestamp = '2026-10-15T02:58:00.000Z' }) -Compress) + "`n" }
    $done = (& $msg 'user' $null) + (& $msg 'assistant' 'end_turn')
    $mid = (& $msg 'user' $null) + (& $msg 'assistant' 'tool_use')
    $ended = [ordered]@{ transcript = 'file'; text = @($lAgent); mtime = '2026-10-15T03:00:00.000Z'
        files = [ordered]@{ 't/subagents/agent-a1.jsonl' = [ordered]@{ text = @($done); mtime = '2026-10-15T03:00:00.000Z' } } }
    & $j 'an agent whose own file ends its turn' 's1' @($e1) $p1 $ended
    $going = [ordered]@{ transcript = 'file'; text = @($lAgent); mtime = '2026-10-15T03:00:00.000Z'
        files = [ordered]@{ 't/subagents/agent-a1.jsonl' = [ordered]@{ text = @($mid); mtime = '2026-10-15T03:00:00.000Z' } } }
    & $j 'an agent whose own file is mid-turn' 's1' @($e1) $p1 $going
} -Expect {
    param($In, $Name)
    # the answer goes out in a holder: a list would be unrolled on its way
    # through the blocks
    $held = Use-NvTimeZone ([string]$In.zone) {
            $wasSeam = $script:ChatParentSeam
            try {
                $ans = switch ([string]$In.kind) {
                    'owned' {
                        $ps = if ($null -eq $In.parentStart) { $null } else { [datetime]::FromFileTime([long]$In.parentStart) }
                        $cs = if ($null -eq $In.childStart) { $null } else { [datetime]::FromFileTime([long]$In.childStart) }
                        [bool](Test-ChatVsCodeOwned ([string]$In.entrypoint) ([string]$In.parent) $ps $cs)
                    }
                    'judge' {
                        $dir = Enter-NvData $Name
                        $path = ''
                        switch ([string]$In.transcript) {
                            'file' { $path = Join-Path $dir 't.jsonl'; Write-NvJudgeFile $path $In.text ([string]$In.mtime) }
                            'missing' { $path = Join-Path $dir 'gone.jsonl' }
                        }
                        if ($In.PSObject.Properties['files']) {
                            foreach ($f in $In.files.PSObject.Properties) { Write-NvJudgeFile (Join-Path $dir $f.Name) $f.Value.text ([string]$f.Value.mtime) }
                        }
                        $answers = @{}
                        foreach ($pp in $In.parents.PSObject.Properties) {
                            $answers[[int]$pp.Name] = if ($null -eq $pp.Value) { $null } else {
                                @{ Pid = [int]$pp.Value.pid; Name = [string]$pp.Value.name; StartTime = $(if ($null -eq $pp.Value.start) { $null } else { [datetime]::FromFileTime([long]$pp.Value.start) }) }
                            }
                        }
                        $script:ChatParentSeam = { param($e) $answers[[int]$e.Pid] }.GetNewClosure()
                        $live = @(foreach ($e in @($In.entries)) {
                                [pscustomobject]@{ SessionId = [string]$e.sid; Pid = [int]$e.pid; Status = [string]$e.status; Kind = [string]$e.kind; Entrypoint = [string]$e.entrypoint; StartedAt = [int64]$e.startedAt }
                            })
                        $r = Stop-ChatIdleProcess -SessionId ([string]$In.sid) -Transcript $path -ConfigDir $dir -Live $live -JudgeOnly
                        [ordered]@{ old = [string]$r.OldProcess; hosts = @(foreach ($h in @($r.HostPids)) { [int]$h }) }
                    }
                    default { throw "a case of kind '$($In.kind)'" }
                }
                @{ v = $ans }
            }
            finally { $script:ChatParentSeam = $wasSeam }
        }
    return , $held.v
}
