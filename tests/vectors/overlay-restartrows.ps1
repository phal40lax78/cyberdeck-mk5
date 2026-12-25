# tests/vectors/overlay-restartrows.ps1: native/vectors/overlay-restartrows.json,
# the overlay's restart rows (native/overlay/collect/src/restarts.rs): the
# chats a VS Code reload cut off, read from the host-work notes. Four kinds of
# case, each in a zone (input.zone: its Windows id, and the offsets the Rust
# runner reads it by); read by native/overlay/collect/tests/restartrows.rs:
#
# - look: Get-ChatRestartCutOffs (-Prune, -Once off, as a host's own pass
#   runs it) over input.passes sharing one cache. Before the first pass
#   input.files (transcripts, as overlay-cutoff.ps1 writes them),
#   input.notes (data/host-work files: {name, note} or {name, text}; a chat's
#   file '@<folder>/<name>' is that transcript's full path) and input.logs
#   (VS Code's main.log: {root a|b, dir, lines, mtime, [append], [bom]}) are
#   written; a pass at its now gives live (the registry's entries, startedAt
#   in epoch ms), jobs, asked (answered keys), alive (the host pids
#   Test-ChatHostAlive answers true for, kept to the next pass that names
#   them), and writes touch (transcripts), notes and logs first. Per pass the
#   rows (path from the projects folder, with '/'), whether a window waits for
#   VS Code's log (the Pending count), and the error a throw gives.
# - cause: Get-ChatHostEndCause of input.hp from input.from to input.to, over
#   input.logs.
# - mid: Test-ChatRestartMid and Test-ChatStoppedByHand of the last message
#   input.last {type, text, stop}, or null.
# - marks: Read-ChatqAskState over input.files in data/auto ({name, mtime}),
#   the clock at input.now: the keys, sorted.
#
# Times are UTC stamps; the log's own lines are local wall time, as VS Code
# writes them. Answers hold epoch ms.

$script:OverlayRestartAt = '2026-10-20T00:50:00.0000000Z'
$script:OverlayRestartHostStart = '2026-10-19T23:00:00.0000000Z'

function Get-NvRestartrowsKst { [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 } }
function Get-NvRestartrowsPacific { [ordered]@{ id = 'Pacific Standard Time'; change = '2026-11-01T09:00:00Z'; before = -420; after = -480 } }

function Get-NvRestartrowsMs([string]$Stamp) {
    return [int64][DateTimeOffset]::Parse($Stamp, $script:NvInv).ToUnixTimeMilliseconds()
}

function Get-NvRestartrowsUser($Text, $At = '2026-10-20T00:55:00.000Z', $Uuid = 'u-1', $Cwd = 'D:\w\proj') {
    $o = [ordered]@{ type = 'user' }
    if ($Uuid) { $o['uuid'] = $Uuid }
    if ($At) { $o['timestamp'] = $At }
    if ($Cwd) { $o['cwd'] = $Cwd }
    $o['message'] = [ordered]@{ role = 'user'; content = $Text }
    return (ConvertTo-NvJson $o -Compress)
}

function Get-NvRestartrowsAsst($Stop, $At = '2026-10-20T00:55:00.000Z', $Uuid = 'a-1', $Extra = $null) {
    $o = [ordered]@{ type = 'assistant' }
    if ($Uuid) { $o['uuid'] = $Uuid }
    if ($At) { $o['timestamp'] = $At }
    if ($Extra) { foreach ($k in @($Extra.Keys | Sort-Object)) { $o[$k] = $Extra[$k] } }
    $o['message'] = [ordered]@{ role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'ok' }); stop_reason = $Stop }
    return (ConvertTo-NvJson $o -Compress)
}

function Get-NvRestartrowsLaunch($Result, $At, $Entrypoint = 'claude-vscode') {
    # a tool result line as Claude Code writes it for work that goes on in the background
    $o = [ordered]@{ parentUuid = 'p1'; type = 'user'
        message = [ordered]@{ role = 'user'; content = @([ordered]@{ tool_use_id = 'toolu_bg'; type = 'tool_result'; content = 'launched' }) }
        toolUseResult = $Result; timestamp = $At; sessionId = 's1'; entrypoint = $Entrypoint }
    return (ConvertTo-NvJson $o -Compress)
}

function Get-NvRestartrowsDone([string]$Id, $At = '2026-10-20T00:52:00.000Z') {
    return (ConvertTo-NvJson ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'
                content = "<task-notification>`n<task-id>$Id</task-id>`n<status>completed</status>`n</task-notification>" }; timestamp = $At }) -Compress)
}

function New-NvRestartrowsFile([string]$Id, $Lines, $More = @{}, [string]$Mtime = '2026-10-20T00:55:00Z') {
    $f = [ordered]@{ id = $Id; lines = @($Lines); mtime = $Mtime }
    foreach ($k in @($More.Keys | Sort-Object)) { $f[$k] = $More[$k] }
    return $f
}

function New-NvRestartrowsChat([string]$Sid, $More = @{}) {
    $c = [ordered]@{ sessionId = $Sid; cwd = 'D:\w\proj'; file = "@D--work-proj/$Sid.jsonl"; why = 'turn'; size = 1; since = $null }
    foreach ($k in @($More.Keys | Sort-Object)) { $c[$k] = $More[$k] }
    return $c
}

function New-NvRestartrowsNote([string]$Name, $Chats, $More = @{}, $Drop = @()) {
    $hp = 0
    if (-not [int]::TryParse(($Name -replace '\..*$', ''), [ref]$hp)) { $hp = 0 }
    $n = [ordered]@{ v = 1; hostPid = $hp; hostStart = $script:OverlayRestartHostStart; at = $script:OverlayRestartAt; chats = @($Chats) }
    foreach ($k in @($More.Keys | Sort-Object)) { $n[$k] = $More[$k] }
    foreach ($k in @($Drop)) { $n.Remove($k) }
    return [ordered]@{ name = $Name; note = $n }
}

function Get-NvRestartrowsLogLine([string]$Local, [string]$Msg) { return "$Local [info] $Msg" }
function Get-NvRestartrowsExit([string]$Local, [int]$HostPid, [string]$Code = '0') { return (Get-NvRestartrowsLogLine $Local "Extension host with pid $HostPid exited with code: $Code, signal: unknown.") }
function Get-NvRestartrowsCrashed([string]$Local, [int]$HostPid) { return (Get-NvRestartrowsLogLine $Local "[UtilityProcess id: 4, type: extensionHost, pid: $HostPid]: crashed with code 133 and reason 'crashed'") }
function Get-NvRestartrowsGone([string]$Local, [string]$Reason) { return (Get-NvRestartrowsLogLine $Local "CodeWindow: renderer process gone (reason: $Reason, code: -536870904)") }
function New-NvRestartrowsLog($Lines, $More = @{}, [string]$Mtime = '2026-10-20T00:59:00Z', [string]$Dir = '20261020T090000') {
    $l = [ordered]@{ root = 'a'; dir = $Dir; lines = @($Lines); mtime = $Mtime }
    foreach ($k in @($More.Keys | Sort-Object)) { $l[$k] = $More[$k] }
    return $l
}

function Get-NvRestartrowsErr([string]$Message) {
    if ($Message -match '^Cannot convert') { return 'cast' }
    if ($Message -match 'Valid values are between') { return 'range' }
    return $Message
}

function ConvertTo-NvRestartrowsRow($R, [string]$Projects) {
    $path = [string]$R.Path
    $rel = ($path.Substring($Projects.Length).TrimStart('\', '/') -replace '\\', '/')
    return [ordered]@{ id = [string]$R.Id; title = [string]$R.Title; group = [string]$R.Group
        atMs = $(if ($R.At -is [datetime]) { [int64](ConvertTo-ChatOverlayMs $R.At) } else { $null }); why = [string]$R.Why
        path = $rel; cwd = [string]$R.Cwd; limitUuid = [string]$R.LimitUuid; mid = [bool]$R.Mid; hostPid = [int]$R.HostPid; cause = [string]$R.Cause
        tasks = @(@($R.Tasks) | ForEach-Object { if ($_) { [ordered]@{ kind = [string]$_.Kind; id = [string]$_.Id; note = [string]$_.Note } } }) }
}

function Write-NvRestartrowsFiles([string]$Projects, $Files) {
    foreach ($f in @($Files)) {
        if ($null -eq $f) { continue }
        $dirName = if ($f.PSObject.Properties['dir']) { [string]$f.dir } else { 'D--work-proj' }
        $name = if ($f.PSObject.Properties['name']) { [string]$f.name } else { "$($f.id).jsonl" }
        $p = Join-Path (Join-Path $Projects $dirName) ($name -replace '/', '\')
        $null = New-Item -ItemType Directory -Path (Split-Path $p -Parent) -Force
        $text = if (@($f.lines).Count) { (@($f.lines) -join "`n") + "`n" } else { '' }
        [IO.File]::WriteAllBytes($p, $script:NvUtf8.GetBytes($text))
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
        if ($f.PSObject.Properties['sidecar']) {
            $sd = Join-Path (Split-Path $p -Parent) ([string]$f.id)
            $null = New-Item -ItemType Directory -Path $sd -Force
            [IO.File]::WriteAllText((Join-Path $sd 'custom-title.json'), [string]$f.sidecar, $script:NvUtf8)
        }
    }
}

function Write-NvRestartrowsNotes([string]$Dir, [string]$Projects, $Notes) {
    foreach ($w in @($Notes)) {
        if ($null -eq $w) { continue }
        $p = Join-Path $Dir ([string]$w.name)
        if ($w.PSObject.Properties['note']) {
            $n = Read-NvJson (ConvertTo-NvJson $w.note -Compress)
            if ($n -is [pscustomobject] -and $n.PSObject.Properties['chats']) {
                foreach ($c in @($n.chats)) {
                    if ($c -is [pscustomobject] -and $c.PSObject.Properties['file'] -and $c.file -is [string] -and $c.file.StartsWith('@')) {
                        $c.file = Join-Path $Projects (($c.file.Substring(1)) -replace '/', '\')
                    }
                }
            }
            $text = ConvertTo-NvJson $n -Compress
        }
        else { $text = [string]$w.text }
        [IO.File]::WriteAllText($p, $text, $script:NvUtf8)
        if ($w.PSObject.Properties['mtime']) { [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$w.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)) }
    }
}

function Write-NvRestartrowsLogs([string]$Root, $Logs) {
    foreach ($l in @($Logs)) {
        if ($null -eq $l) { continue }
        $d = Join-Path (Join-Path $Root ([string]$l.root)) ([string]$l.dir)
        $null = New-Item -ItemType Directory -Path $d -Force
        $p = Join-Path $d 'main.log'
        $eol = if ($l.PSObject.Properties['eol']) { [string]$l.eol } else { "`n" }
        $text = if ($l.PSObject.Properties['text']) { [string]$l.text } else { (@($l.lines) -join $eol) + $eol }
        $bytes = $script:NvUtf8.GetBytes($text)
        if ($l.PSObject.Properties['bom'] -and $l.bom) { $bytes = [byte[]](@(0xEF, 0xBB, 0xBF) + $bytes) }
        if ($l.PSObject.Properties['append'] -and $l.append) {
            $fs = [IO.File]::Open($p, [IO.FileMode]::Append)
            try { $fs.Write($bytes, 0, $bytes.Length) } finally { $fs.Dispose() }
        }
        else { [IO.File]::WriteAllBytes($p, $bytes) }
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$l.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
    }
}

function ConvertTo-NvRestartrowsLocal([string]$Stamp) {
    return [datetime]::Parse($Stamp, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
}

function Invoke-NvRestartrowsLook($In, [string]$Name) {
    $data = Enter-NvData $Name
    $hm = Join-Path $data 'claude'
    $projects = Join-Path $hm 'projects'
    $null = New-Item -ItemType Directory -Path $projects -Force
    $logRoot = Join-Path $data 'code-logs'
    $hw = $script:ChatHostWorkDir
    $null = New-Item -ItemType Directory -Path $hw -Force
    $wasHome = $script:ChatClaudeHome
    $wasAlive = $script:ChatHostAliveSeam
    $wasRoots = $script:ChatHostLogRootsSeam
    try {
        $script:ChatClaudeHome = $hm
        $script:OverlayRestartAlive = @()
        $script:ChatHostAliveSeam = { param($HostPid, $HostStart) return ($script:OverlayRestartAlive -contains [int]$HostPid) }
        $script:OverlayRestartRoots = @((Join-Path $logRoot 'a'), (Join-Path $logRoot 'b'))
        $script:ChatHostLogRootsSeam = { return @($script:OverlayRestartRoots) }
        Write-NvRestartrowsFiles $projects $In.files
        Write-NvRestartrowsNotes $hw $projects $In.notes
        Write-NvRestartrowsLogs $logRoot $In.logs
        $cache = @{}
        $out = New-Object System.Collections.Generic.List[object]
        foreach ($p in @($In.passes)) {
            if ($p.PSObject.Properties['alive']) { $script:OverlayRestartAlive = @(foreach ($x in @($p.alive)) { if ($null -ne $x) { [int]$x } }) }
            if ($p.PSObject.Properties['touch']) { Write-NvRestartrowsFiles $projects $p.touch }
            if ($p.PSObject.Properties['notes']) { Write-NvRestartrowsNotes $hw $projects $p.notes }
            if ($p.PSObject.Properties['logs']) { Write-NvRestartrowsLogs $logRoot $p.logs }
            $live = @(foreach ($e in @($p.live)) {
                    if ($e) { [pscustomobject]@{ SessionId = [string]$e.sessionId; Pid = [int]$e.pid; ProcStart = $e.procStart; StartedAt = $e.startedAt
                            Status = [string]$e.status; Cwd = [string]$e.cwd; Entrypoint = [string]$e.entrypoint; Kind = [string]$e.kind } }
                })
            $jobs = @(foreach ($j in @($p.jobs)) { if ($j) { [pscustomobject]@{ state = [string]$j.state; sessionId = $j.sessionId } } })
            $asked = @{}
            foreach ($k in @($p.asked)) { if ($k) { $asked[[string]$k] = $true } }
            $pending = @{}
            $err = $null
            $rows = @()
            $now = ConvertTo-NvRestartrowsLocal ([string]$p.now)
            try { $rows = @(Get-ChatRestartCutOffs -Live $live -Asked $asked -Jobs $jobs -Cache $cache -Pending $pending -Prune -Now $now) }
            catch { $err = Get-NvRestartrowsErr $_.Exception.Message }
            [void]$out.Add([ordered]@{ rows = @($rows | ForEach-Object { ConvertTo-NvRestartrowsRow $_ $projects }); pending = [bool]$pending.Count; error = $err })
        }
        $res = [ordered]@{ passes = $out.ToArray() }
        # after: the notes the passes left (the look prunes them), by name, as JSON
        if ($In.PSObject.Properties['after'] -and $In.after) {
            $res['notes'] = @(Get-ChildItem -LiteralPath $hw -File | Sort-Object { $_.Name } | ForEach-Object {
                    $t = [IO.File]::ReadAllText($_.FullName, $script:NvUtf8)
                    $j = try { Read-NvJson $t } catch { $t }
                    # the times as 7 digits (pwsh 7 writes a date it read with none), the transcripts under the projects folder as @/...
                    if ($j -is [pscustomobject]) {
                        foreach ($pr in @($j.PSObject.Properties)) {
                            if ($pr.Value -is [string] -and $pr.Value -match '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?Z$') {
                                $pr.Value = [datetime]::Parse($pr.Value, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffffff', $script:NvInv) + 'Z'
                            }
                        }
                        foreach ($c in @($j.chats)) {
                            if ($c -is [pscustomobject] -and $c.PSObject.Properties['file'] -and ([string]$c.file).StartsWith($projects)) {
                                $c.file = '@' + (([string]$c.file).Substring($projects.Length).TrimStart('\', '/') -replace '\\', '/')
                            }
                        }
                    }
                    [ordered]@{ name = $_.Name; note = $j } })
        }
        return $res
    }
    finally {
        $script:ChatClaudeHome = $wasHome
        $script:ChatHostAliveSeam = $wasAlive
        $script:ChatHostLogRootsSeam = $wasRoots
    }
}

Register-NvVector -Name 'overlay-restartrows' -About "The overlay's restart rows: Get-ChatRestartCutOffs over scripted passes, Get-ChatHostEndCause over VS Code's logs, Test-ChatRestartMid and Test-ChatStoppedByHand, Read-ChatqAskState; times are UTC, the zone Korea Standard Time unless a case says" -Cases {
    $kst = Get-NvRestartrowsKst
    $pac = Get-NvRestartrowsPacific
    $t0 = '2026-10-20T01:00:00Z'
    $sbU = { param($t = 'fix the build', $at = '2026-10-20T00:55:00.000Z', $uu = 'u-1', $cwd = 'D:\w\proj') Get-NvRestartrowsUser $t $at $uu $cwd }
    $sbA = { param($stop, $at = '2026-10-20T00:55:00.000Z', $uu = 'a-1') Get-NvRestartrowsAsst $stop $at $uu }
    $sbF = { param($id, $lines, $more = @{}) New-NvRestartrowsFile $id $lines $more }
    $sbC = { param($sid, $more = @{}) New-NvRestartrowsChat $sid $more }
    $sbN = { param($name, $chats, $more = @{}, $drop = @()) New-NvRestartrowsNote $name $chats $more $drop }
    # a pass: its now, and the keys it gives, sorted: a hashtable's order is each edition's own
    $sbP = { param($now = $t0, $more = @{}) $o = [ordered]@{ now = $now }; foreach ($k in @($more.Keys | Sort-Object)) { $o[$k] = $more[$k] }; $o }
    # a live entry: its startedAt as a UTC stamp
    $sbE = { param($sid, $procId, $st, $start, $kind = 'interactive', $ep = 'claude-vscode')
        [ordered]@{ sessionId = $sid; pid = $procId; procStart = 1; startedAt = $(if ($start) { Get-NvRestartrowsMs $start } else { 0 }); status = $st; cwd = 'D:\w\proj'; entrypoint = $ep; kind = $kind } }
    $sbL = { param($n, $files, $notes, $passes, $more = @{})
        $i = [ordered]@{ kind = 'look'; zone = $kst; files = @($files); notes = @($notes); logs = @(); passes = @($passes) }
        foreach ($k in @($more.Keys | Sort-Object)) { $i[$k] = $more[$k] }
        [ordered]@{ name = "look $n"; input = $i } }
    $one = { param($n, $lines, $chatMore = @{}, $noteMore = @{}, $passMore = @{}, $fileMore = @{})
        & $sbL $n @((& $sbF 'aaa' $lines $fileMore)) @((& $sbN '100.json' @((& $sbC 'aaa' $chatMore)) $noteMore)) @((& $sbP $t0 $passMore)) }
    $prompt = @((& $sbU))
    $tool = @((& $sbU), (& $sbA 'tool_use'))
    $lim = ',"isApiErrorMessage":true,"error":"rate_limit"'

    # --- what the last message owes -----------------------------------------
    & $one 'a prompt owing an answer' $prompt
    & $one 'an assistant tool_use' $tool
    & $one 'an assistant tool_use in capitals' @((& $sbU), (& $sbA 'TOOL_USE'))
    & $one 'a finished answer is no cut-off' @((& $sbU), (& $sbA 'end_turn'))
    & $one 'a stop_sequence is a finished answer' @((& $sbU), (& $sbA 'stop_sequence'))
    & $one 'an assistant message with no stop reason' @((& $sbU), (& $sbA $null))
    & $one 'a stop by hand after a tool call' @((& $sbU), (& $sbA 'tool_use'), (& $sbU '[Request interrupted by user for tool use]' '2026-10-20T00:55:30.000Z' 'u-2'))
    & $one 'a stop by hand, padded and in capitals' @((& $sbU ' [REQUEST INTERRUPTED BY USER]'))
    & $one 'a slash command record' @((& $sbU '<command-name>/clear</command-name>'))
    & $one 'a command output record in capitals' @((& $sbU '  <LOCAL-COMMAND-STDOUT>done</LOCAL-COMMAND-STDOUT>'))
    & $one 'a command tag that is not the first thing is a prompt' @((& $sbU 'run <command-name> now'))
    & $one 'the limit' @((& $sbU), (Get-NvRestartrowsAsst $null '2026-10-20T00:55:00.000Z' 'l-1' ([ordered]@{ isApiErrorMessage = $true; error = 'rate_limit' })))
    & $one 'a 529' @((& $sbU), (Get-NvRestartrowsAsst $null '2026-10-20T00:55:00.000Z' 'l-2' ([ordered]@{ isApiErrorMessage = $true; apiErrorStatus = 529 })))
    & $one 'a system record last' @((& $sbU), '{"type":"system","uuid":"s-1","timestamp":"2026-10-20T00:55:00.000Z","message":{"content":"x"}}')
    & $one 'a tool result is a user message' @('{"type":"user","uuid":"r-1","timestamp":"2026-10-20T00:55:00.000Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"out"}]}}')
    & $one 'no uuid on the record: h and the host pid' @((Get-NvRestartrowsUser 'go' '2026-10-20T00:55:00.000Z' $null))
    & $one 'a record the tail cannot parse is skipped for the one before' @((& $sbU), 'not json "message": {')
    & $sbL 'an empty transcript' @((& $sbF 'aaa' @())) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP))

    # --- the time the host went ---------------------------------------------
    & $one 'a turn written after the host went' $prompt @{} @{ goneAt = '2026-10-20T00:54:00.0000000Z' }
    & $one 'a turn at the host''s time stays' $prompt @{} @{ goneAt = '2026-10-20T00:55:00.0000000Z' }
    & $one 'goneAt in the note is the row''s time' $prompt @{} @{ goneAt = '2026-10-20T00:58:00.0000000Z' }
    & $one 'goneAt ahead of now counts from now' $prompt @{} @{ goneAt = '2026-10-20T02:00:00.0000000Z' }
    & $one 'goneAt no time counts from now' $prompt @{} @{ goneAt = 'later' }
    & $sbL 'a process started after the host went' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ live = @((& $sbE 'aaa' 10 'idle' '2026-10-20T00:57:00Z')) }))
    & $sbL 'a process started after now bounds nothing' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ live = @((& $sbE 'aaa' 10 'idle' '2026-10-20T01:00:30Z')) }))
    & $sbL 'a process started at the note''s time bounds the host before the turn' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ live = @((& $sbE 'aaa' 10 'idle' '2026-10-20T00:50:00Z')) }))
    & $sbL 'a process that outlived the host: marked, no row' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ live = @((& $sbE 'aaa' 10 'idle' '2026-10-20T00:40:00Z')) }))
    & $sbL 'a process that outlived the host, a minute apart: dropped' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @(
        (& $sbP $t0 @{ live = @((& $sbE 'aaa' 10 'idle' '2026-10-20T00:40:00Z')) }),
        (& $sbP '2026-10-20T01:01:00Z' @{ live = @((& $sbE 'aaa' 10 'idle' '2026-10-20T00:40:00Z')) }),
        (& $sbP '2026-10-20T01:01:30Z' @{ live = @() }))
    & $sbL 'a process that outlived the host seconds ago, gone by the next look: a row' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @(
        (& $sbP $t0 @{ live = @((& $sbE 'aaa' 10 'idle' '2026-10-20T00:40:00Z')) }),
        (& $sbP '2026-10-20T01:00:10Z' @{ live = @() }))
    & $sbL 'the older of two processes outlived the host' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ live = @((& $sbE 'aaa' 10 'idle' '2026-10-20T00:57:00Z'), (& $sbE 'aaa' 11 'idle' '2026-10-20T00:30:00Z')) }))
    & $sbL 'a process with no start of its own' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ live = @((& $sbE 'aaa' 2147483000 'idle' $null)) }))

    # --- what is at work ----------------------------------------------------
    foreach ($s in 'busy', 'waiting', 'BUSY') {
        & $sbL "a $s process of the chat" @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ live = @((& $sbE 'aaa' 10 $s '2026-10-20T00:57:00Z')) }))
    }
    & $sbL 'a process of another chat at work' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ live = @((& $sbE 'bbb' 10 'busy' '2026-10-20T00:57:00Z')) }))
    & $sbL 'a process that is not interactive' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ live = @((& $sbE 'aaa' 10 'idle' '2026-10-20T00:57:00Z' 'bg')) }))
    & $sbL 'an interactive process in capitals, idle' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ live = @((& $sbE 'aaa' 10 'idle' '2026-10-20T00:57:00Z' 'INTERACTIVE')) }))
    foreach ($s in 'queued', 'running', 'RUNNING', 'done', 'failed') {
        & $sbL "a $s job into the chat" @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ jobs = @([ordered]@{ state = $s; sessionId = 'aaa' }) }))
    }
    & $sbL 'a queued job into another chat, and one into none' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ jobs = @([ordered]@{ state = 'queued'; sessionId = 'bbb' }, [ordered]@{ state = 'queued'; sessionId = '' }) }))

    # --- answered -----------------------------------------------------------
    & $one 'an answered cut-off is no row' $prompt @{} @{} @{ asked = @('aaa_u-1') }
    & $one 'an answered key in other case' $prompt @{} @{} @{ asked = @('AAA_U-1') }
    & $one 'an answer to another record of the chat' $prompt @{} @{} @{ asked = @('aaa_u-2') }
    & $one 'answered, with no uuid on the record' @((Get-NvRestartrowsUser 'go' '2026-10-20T00:55:00.000Z' $null)) @{} @{} @{ asked = @('aaa_h100') }

    # --- the chat and its note ----------------------------------------------
    & $one 'a transcript shorter than the note saw' $prompt @{ size = 999999 }
    & $one 'a size that is a number in a string' $prompt @{ size = '2' }
    & $one 'a size that is no number: kept, no row' $prompt @{ size = 'abc' }
    & $one 'a size that is null' $prompt @{ size = $null }
    & $one 'no file in the chat' $prompt @{ file = '' }
    & $one 'a transcript that is not there' $prompt @{ file = '@D--work-proj/missing.jsonl' }
    & $one 'a path that is a folder' $prompt @{ file = '@D--work-proj' }
    foreach ($sid in 'a b', 'a_b', 'a.b', '', ('caf' + [char]0xE9)) {
        & $one "a session id of '$sid'" $prompt @{ sessionId = $sid }
    }
    & $one 'a session id with a final line feed' $prompt @{ sessionId = "aaa`n" }
    & $one 'a session id of letters and dashes' $prompt @{ sessionId = 'AaA-1-z' }
    & $one 'a cwd of the chat' $prompt @{ cwd = 'E:\other' }
    & $one 'no cwd in the chat: the last message''s' $prompt @{ cwd = '' }
    & $one 'no cwd anywhere' @((Get-NvRestartrowsUser 'go' '2026-10-20T00:55:00.000Z' 'u-1' $null)) @{ cwd = '' }
    & $one 'the cwd of an earlier record, the last an assistant''s' $tool @{ cwd = $null }
    & $one 'a title from the transcript' @('{"type":"ai-title","aiTitle":"Fix the build"}', (& $sbU))
    & $one 'a title from the sidecar' $prompt @{} @{} @{} @{ sidecar = '{"customTitle":"Renamed"}' }
    & $one 'no title: the session id' @((& $sbA 'tool_use'))
    & $sbL 'the group is the project folder' @((& $sbF 'aaa' $prompt @{ dir = 'E--other-proj' })) @((& $sbN '100.json' @((& $sbC 'aaa' @{ file = '@E--other-proj/aaa.jsonl' })))) @((& $sbP))
    & $sbL 'a chat in the note as an object' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' (& $sbC 'aaa'))) @((& $sbP))
    & $sbL 'chats null, empty, a string, nulls among them' @((& $sbF 'aaa' $prompt)) @(
        (& $sbN '100.json' $null @{ chats = $null }), (& $sbN '101.json' @()), (& $sbN '102.json' $null @{ chats = 'x' }), (& $sbN '103.json' @($null, (& $sbC 'aaa')))) @((& $sbP))
    & $sbL 'two chats, the first not valid' @((& $sbF 'aaa' $prompt), (& $sbF 'bbb' $tool)) @((& $sbN '100.json' @((& $sbC 'zzz' @{ file = '' }), (& $sbC 'bbb')))) @((& $sbP))
    & $sbL 'two chats of a note, the same time: their order' @((& $sbF 'aaa' $prompt), (& $sbF 'bbb' $tool)) @((& $sbN '100.json' @((& $sbC 'aaa'), (& $sbC 'bbb')))) @((& $sbP))
    & $sbL 'one chat in two notes' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa'))), (& $sbN '200.json' @((& $sbC 'aaa')))) @((& $sbP))
    & $sbL 'rows newest first' @((& $sbF 'aaa' $prompt), (& $sbF 'bbb' $tool)) @((& $sbN '100.json' @((& $sbC 'aaa')) @{ goneAt = '2026-10-20T00:57:00.0000000Z' }), (& $sbN '200.json' @((& $sbC 'bbb')) @{ goneAt = '2026-10-20T00:59:00.0000000Z' })) @((& $sbP))

    # --- the notes ----------------------------------------------------------
    $base1 = @{ files = @((& $sbF 'aaa' $prompt)); chats = @((& $sbC 'aaa')) }
    & $sbL 'the host still runs' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ alive = @(100) }))
    & $sbL 'another host runs' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP $t0 @{ alive = @(101) }))
    & $sbL 'a note just over 12 hours old' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')) @{ at = '2026-10-19T12:59:59.0000000Z' })) @((& $sbP))
    & $sbL 'a note exactly 12 hours old' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')) @{ at = '2026-10-19T13:00:00.0000000Z' })) @((& $sbP))
    & $sbL 'a note with no time, or one that is no time' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')) @{} @('at')), (& $sbN '101.json' @((& $sbC 'aaa')) @{ at = 'x' })) @((& $sbP))
    & $sbL 'files that are no notes' @((& $sbF 'aaa' $prompt)) @(
        [ordered]@{ name = '100.json'; text = 'not json' }, [ordered]@{ name = '101.json'; text = '[]' }, [ordered]@{ name = '102.json'; text = 'null' },
        (& $sbN 'x103.json' @((& $sbC 'aaa'))), (& $sbN '104a.json' @((& $sbC 'aaa'))), [ordered]@{ name = '105.txt'; text = '{}' }) @((& $sbP))
    & $sbL 'a note named in capitals, and one in Arabic-Indic digits' @((& $sbF 'aaa' $prompt), (& $sbF 'bbb' $tool)) @(
        (& $sbN '100.JSON' @((& $sbC 'aaa'))), (& $sbN (([string][char]0x663) + '.json') @((& $sbC 'bbb')) @{ hostPid = 3 })) @((& $sbP))
    & $sbL 'no host-work notes' @((& $sbF 'aaa' $prompt)) @() @((& $sbP))
    foreach ($v in @(@('missing', $null), @('a null', 'null'), @('an empty string', '""'), @('a string of digits', '"12"'), @('2.5', '2.5'), @('3.5', '3.5'), @('hex in a string', '"0x10"'), @('true', 'true'), @('negative', '-4'))) {
        $json = if ($v[1]) { $v[1] } else { $null }
        $txt = '{"hostPid":' + $(if ($v[1]) { $v[1] } else { 'null' }) + ',"at":"2026-10-20T00:50:00.0000000Z","chats":[{"sessionId":"aaa","file":"@D--work-proj/aaa.jsonl","size":1}]}'
        if ($v[0] -eq 'missing') { $txt = '{"at":"2026-10-20T00:50:00.0000000Z","chats":[{"sessionId":"aaa","file":"@D--work-proj/aaa.jsonl","size":1}]}' }
        & $sbL "a host pid: $($v[0])" @((& $sbF 'aaa' $prompt)) @([ordered]@{ name = '100.json'; text = $txt }) @((& $sbP))
    }
    foreach ($v in @('"abc"', '3000000000', '[1]', '{"a":1}')) {
        $txt = '{"hostPid":' + $v + ',"at":"2026-10-20T00:50:00.0000000Z","chats":[{"sessionId":"aaa","file":"@D--work-proj/aaa.jsonl","size":1}]}'
        & $sbL "a host pid that will not cast: $v" @((& $sbF 'aaa' $prompt)) @([ordered]@{ name = '200.json'; text = $txt }, (& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP))
    }
    & $sbL 'a pass at the clock put back: goneAt of an earlier look ahead of now' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @((& $sbP), (& $sbP '2026-10-20T00:59:00Z'))

    # --- why the host went ----------------------------------------------------
    & $one 'a cause in the note' $prompt @{} @{ cause = 'oom' }
    & $one 'a cause in the note, a crash' $prompt @{} @{ cause = 'crash' }
    & $one 'a cause in the note that is null: not looked up' $prompt @{} @{ cause = $null }
    & $one 'a cause in the note that is empty' $prompt @{} @{ cause = '' }
    $exit1 = New-NvRestartrowsLog @((Get-NvRestartrowsExit '2026-10-20 09:55:02.100' 100 '1'))
    $exit0 = New-NvRestartrowsLog @((Get-NvRestartrowsExit '2026-10-20 09:55:02.100' 100 '0'))
    $noExit = New-NvRestartrowsLog @((Get-NvRestartrowsLogLine '2026-10-20 09:55:02.100' 'something else'))
    & $one 'the log says the host crashed' $prompt | ForEach-Object { $_.input.logs = @($exit1); $_ }
    & $one 'the log says the host exited cleanly' $prompt | ForEach-Object { $_.input.logs = @($exit0); $_ }
    & $one 'the log has no exit yet: the chats wait' $prompt | ForEach-Object { $_.input.logs = @($noExit); $_ }
    & $one 'the log has no exit, 40 s after goneAt: no cause' $prompt @{} @{ goneAt = '2026-10-20T00:59:20.0000000Z' } | ForEach-Object { $_.input.logs = @($noExit); $_ }
    & $one 'the log has no exit, 10 s after goneAt: wait' $prompt @{} @{ goneAt = '2026-10-20T00:59:50.0000000Z' } | ForEach-Object { $_.input.logs = @($noExit); $_ }
    $oomLog = New-NvRestartrowsLog @((Get-NvRestartrowsGone '2026-10-20 09:55:00.000' 'oom'), (Get-NvRestartrowsExit '2026-10-20 09:55:02.000' 100 '0'))
    & $one 'a renderer out of memory, then the exit' $prompt | ForEach-Object { $_.input.logs = @($oomLog); $_ }
    $freshLog = New-NvRestartrowsLog @((Get-NvRestartrowsGone '2026-10-20 09:59:55.000' 'oom'), (Get-NvRestartrowsExit '2026-10-20 09:59:57.000' 100 '0')) @{} '2026-10-20T00:59:58Z'
    & $one 'a renderer line under 15 s old: the chats wait' $prompt | ForEach-Object { $_.input.logs = @($freshLog); $_ }
    & $sbL 'the log gets its exit line a moment on' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @(
        (& $sbP $t0), (& $sbP '2026-10-20T01:00:02Z' @{ logs = @((New-NvRestartrowsLog @((Get-NvRestartrowsExit '2026-10-20 10:00:01.000' 100 '1')) @{ append = $true } '2026-10-20T01:00:01Z')) })) @{ logs = @($noExit) }
    & $sbL 'no cause in 30 s: none, and asked again later' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @(
        (& $sbP $t0), (& $sbP '2026-10-20T01:00:31Z'),
        (& $sbP '2026-10-20T01:01:00Z' @{ logs = @((New-NvRestartrowsLog @((Get-NvRestartrowsExit '2026-10-20 10:00:50.000' 100 '1')) @{ append = $true } '2026-10-20T01:00:55Z')) })) @{ logs = @($noExit) }
    & $sbL 'no cause in two minutes: none for good' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @(
        (& $sbP $t0), (& $sbP '2026-10-20T01:02:30Z'),
        (& $sbP '2026-10-20T01:03:00Z' @{ logs = @((New-NvRestartrowsLog @((Get-NvRestartrowsExit '2026-10-20 10:02:50.000' 100 '1')) @{ append = $true } '2026-10-20T01:02:55Z')) })) @{ logs = @($noExit) }

    # --- what was lost: background work -------------------------------------
    $wf = Get-NvRestartrowsLaunch ([ordered]@{ status = 'async_launched'; taskId = 'w1'; taskType = 'local_workflow'; workflowName = 'review'; runId = 'wf_run-1' }) '2026-10-20T00:40:00.000Z'
    $ag = Get-NvRestartrowsLaunch ([ordered]@{ isAsync = $true; status = 'async_launched'; agentId = 'a1'; description = 'map it' }) '2026-10-20T00:41:00.000Z'
    $sh = Get-NvRestartrowsLaunch ([ordered]@{ stdout = ''; stderr = ''; interrupted = $false; isImage = $false; backgroundTaskId = 'b1' }) '2026-10-20T00:42:00.000Z'
    $fin = @((& $sbU), $wf, (& $sbA 'end_turn'))
    & $one 'a workflow out, the last answer finished, the note says background' $fin @{ why = 'background' }
    & $one 'the same, the note says a turn: the transcript is read all the same' $fin
    # the restart's own interrupt: a stop record within 5 s before the host's exit line (09:55:02.100 local, KST),
    # or 1 s after, is the restart's, not yours; no exit line known, or one out of that reach, and it is yours
    $stopTool = '[Request interrupted by user for tool use]'
    $own = { param($n, $at, $withLog = $true, $text = $stopTool)
        $c = & $one $n @((& $sbU), (& $sbA 'tool_use' '2026-10-20T00:54:00.000Z'), (& $sbU $text $at 'u-2'))
        $c.input.logs = @(if ($withLog) { New-NvRestartrowsLog @((Get-NvRestartrowsExit '2026-10-20 09:55:02.100' 100 '0')) })
        $c }
    & $own 'a stop 0.5 s before the host''s exit line is the restart''s own interrupt' '2026-10-20T00:55:01.600Z'
    & $own 'a stop 5 s before the exit line is the restart''s own' '2026-10-20T00:54:57.100Z'
    & $own 'a stop 5.001 s before the exit line is yours' '2026-10-20T00:54:57.099Z'
    & $own 'a stop 1 s after the exit line is the restart''s own' '2026-10-20T00:55:03.100Z'
    & $own 'a stop 1.001 s after the exit line is yours' '2026-10-20T00:55:03.101Z'
    & $own 'a stop 30 s before the exit line is yours' '2026-10-20T00:54:32.100Z'
    & $own 'a stop beside no exit line is yours' '2026-10-20T00:55:01.600Z' $false
    & $own 'your Esc on a plain reply 0.5 s before the exit line is yours' '2026-10-20T00:55:01.600Z' $true '[Request interrupted by user]'
    & $one 'a workflow out under a message owing an answer' @((& $sbU), $wf, (& $sbA 'tool_use'))
    & $one 'a workflow out under an answer with no stop reason' @((& $sbU), $wf, (& $sbA $null))
    & $one 'a workflow that was announced done' @((& $sbU), $wf, (Get-NvRestartrowsDone 'w1'), (& $sbA $null))
    & $one 'an agent out' @((& $sbU), $ag, (& $sbA 'end_turn')) @{ why = 'background' }
    & $one 'a shell the note does not count is no row' @((& $sbU), $sh, (& $sbA 'end_turn')) @{ why = 'background' }
    $sh2 = $sh.Replace('"b1"', '"b2"').Replace('00:42:00', '00:43:00')
    & $one 'a background command the note counted as running' @((& $sbU), $sh, (& $sbA 'end_turn')) @{ why = 'shell'; shells = 1 }
    & $one 'two out, one running: the newest' @((& $sbU), $sh, $sh2, (& $sbA 'end_turn')) @{ why = 'shell'; shells = 1 }
    & $one 'more running than are out: all of them' @((& $sbU), $sh, $sh2, (& $sbA 'end_turn')) @{ why = 'shell'; shells = 5 }
    & $one 'a background command that reported back' @((& $sbU), $sh, (Get-NvRestartrowsDone 'b1'), (& $sbA 'end_turn')) @{ why = 'shell'; shells = 1 }
    & $one 'a workflow and a background command' @((& $sbU), $sh, $wf, (& $sbA 'end_turn')) @{ why = 'background'; shells = 1 }
    & $one 'a background command from before the note''s since' @((& $sbU), $sh, (& $sbA 'end_turn')) @{ why = 'shell'; shells = 1; since = '2026-10-20T00:45:00.0000000Z' }
    & $one 'the note says a turn, with a count: the command under an answer finished since' @((& $sbU), $sh, (& $sbA 'end_turn')) @{ shells = 1 }
    $agQ = Get-NvRestartrowsLaunch ([ordered]@{ isAsync = $true; status = 'async_launched'; agentId = 'a1'; description = 'map it'; prompt = "why it says: didn't finish before the previous session ended</summary>" }) '2026-10-20T00:41:00.000Z'
    & $one 'an agent whose prompt quotes the reopened chat''s notice is out all the same' @((& $sbU), $agQ, (& $sbA 'end_turn')) @{ why = 'background' }
    & $one 'an agent whose answer quotes that notice''s words reported back' @((& $sbU), $ag, (Get-NvRestartrowsDone 'a1').Replace('</task-notification>', "<result>didn't finish before the previous session ended</result></task-notification>"), (& $sbA 'end_turn')) @{ why = 'background' }
    # what Claude Code writes into a chat opened again after the window went:
    # its work died with it - the loss itself, not an end
    $died = { param([string]$Id) ConvertTo-NvJson ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'
                    content = "<task-notification>`n<task-id>$Id</task-id>`n<status>stopped</status>`n<summary>Background shell command didn't finish before the previous session ended</summary>`n</task-notification>" }
                uuid = 'n-1'; timestamp = '2026-10-20T01:00:30.000Z'; origin = [ordered]@{ kind = 'task-notification' } }) -Compress }
    foreach ($x in @(@('a workflow', 'w1', $wf, @{ why = 'background' }), @('a background command', 'b1', $sh, @{ why = 'shell'; shells = 1 }))) {
        & $sbL "$($x[0]), its chat opened again: still a row" @((& $sbF 'aaa' @((& $sbU), $x[2], (& $sbA 'end_turn')))) @((& $sbN '100.json' @((& $sbC 'aaa' $x[3])))) @(
            (& $sbP), (& $sbP '2026-10-20T01:01:00Z' @{ touch = @((& $sbF 'aaa' @((& $sbU), $x[2], (& $sbA 'end_turn'), (& $died $x[1])) @{} '2026-10-20T01:00:31Z')) }))
    }
    & $one 'a print run''s work' @((& $sbU), (Get-NvRestartrowsLaunch ([ordered]@{ status = 'async_launched'; agentId = 'a3' }) '2026-10-20T00:41:00.000Z' 'sdk-cli'), (& $sbA 'end_turn')) @{ why = 'background' }
    & $one 'work out and a prompt owing an answer: both' @($wf, $ag, (& $sbU))
    & $one 'work out, oldest first' @((& $sbU), $ag, $wf, (& $sbA 'end_turn')) @{ why = 'background' }
    & $one 'work started before the note''s since' @((& $sbU), $wf, (& $sbA 'end_turn')) @{ why = 'background'; since = '2026-10-20T00:45:00.0000000Z' }
    & $one 'work started after the note''s since' @((& $sbU), $wf, (& $sbA 'end_turn')) @{ why = 'background'; since = '2026-10-20T00:30:00.0000000Z' }
    & $one 'a since that is no time' @((& $sbU), $wf, (& $sbA 'end_turn')) @{ why = 'background'; since = 'x' }
    & $sbL 'a workflow whose run record was written since' @((& $sbF 'aaa' @((& $sbU), $wf, (& $sbA 'end_turn'))), (& $sbF 'wfrun' @() @{ name = 'aaa/workflows/wf_run-1.json'; dir = 'D--work-proj' } '2026-10-20T00:50:00Z')) @((& $sbN '100.json' @((& $sbC 'aaa' @{ why = 'background' })))) @((& $sbP))
    & $sbL 'a workflow whose run record is older than its start' @((& $sbF 'aaa' @((& $sbU), $wf, (& $sbA 'end_turn'))), (& $sbF 'wfrun' @() @{ name = 'aaa/workflows/wf_run-1.json'; dir = 'D--work-proj' } '2026-10-20T00:30:00Z')) @((& $sbN '100.json' @((& $sbC 'aaa' @{ why = 'background' })))) @((& $sbP))
    $subEnd = '{"type":"assistant","timestamp":"2026-10-20T00:50:00.000Z","message":{"role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"done"}]}}'
    $subTool = '{"type":"assistant","timestamp":"2026-10-20T00:50:00.000Z","message":{"role":"assistant","stop_reason":"tool_use","content":[{"type":"text","text":"x"}]}}'
    & $sbL 'an agent whose own transcript ended its turn' @((& $sbF 'aaa' @((& $sbU), $ag, (& $sbA 'end_turn'))), (& $sbF 'agent' @($subEnd) @{ name = 'aaa/subagents/agent-a1.jsonl' } '2026-10-20T00:50:00Z')) @((& $sbN '100.json' @((& $sbC 'aaa' @{ why = 'background' })))) @((& $sbP))
    & $sbL 'an agent whose own transcript is mid-turn' @((& $sbF 'aaa' @((& $sbU), $ag, (& $sbA 'end_turn'))), (& $sbF 'agent' @($subTool) @{ name = 'aaa/subagents/agent-a1.jsonl' } '2026-10-20T00:50:00Z')) @((& $sbN '100.json' @((& $sbC 'aaa' @{ why = 'background' })))) @((& $sbP))
    & $sbL 'the transcript grows past the host''s time: no longer a row' @((& $sbF 'aaa' $prompt)) @((& $sbN '100.json' @((& $sbC 'aaa')))) @(
        (& $sbP), (& $sbP '2026-10-20T01:01:00Z' @{ touch = @((& $sbF 'aaa' @((& $sbU), (& $sbA 'end_turn' '2026-10-20T01:00:30.000Z')) @{} '2026-10-20T01:00:31Z')) }))
    & $sbL 'the same transcript twice: the cached look' @((& $sbF 'aaa' $fin)) @((& $sbN '100.json' @((& $sbC 'aaa' @{ why = 'background' })))) @((& $sbP), (& $sbP '2026-10-20T01:00:05Z'))

    # --- a zone with a changing clock ---------------------------------------
    & $sbL 'Pacific, the clock put back an hour: the turn is after the wall time of now' @((& $sbF 'aaa' @((& $sbU 'go' '2026-11-01T08:55:00.000Z')) @{} '2026-11-01T08:55:00Z')) @(
        (& $sbN '100.json' @((& $sbC 'aaa')) @{ at = '2026-11-01T08:50:00.0000000Z'; hostStart = '2026-11-01T07:00:00.0000000Z' })) @((& $sbP '2026-11-01T09:30:00Z')) @{ zone = $pac }
    & $sbL 'Pacific, a turn and now on one side of the change' @((& $sbF 'aaa' @((& $sbU 'go' '2026-11-01T10:55:00.000Z')) @{} '2026-11-01T10:55:00Z')) @(
        (& $sbN '100.json' @((& $sbC 'aaa')) @{ at = '2026-11-01T10:50:00.0000000Z'; hostStart = '2026-11-01T07:00:00.0000000Z' })) @((& $sbP '2026-11-01T11:00:00Z')) @{ zone = $pac }

    # --- Get-ChatHostEndCause ------------------------------------------------
    $cz = { param($n, $logs, $from = '2026-10-20T00:49:55Z', $to = $t0, $hp = 100)
        [ordered]@{ name = "cause $n"; input = [ordered]@{ kind = 'cause'; zone = $kst; hp = $hp; from = $from; to = $to; logs = @($logs) } } }
    $sbG = { param($local, $reason) Get-NvRestartrowsGone $local $reason }
    $sbX = { param($local, $code = '0', $hp = 100) Get-NvRestartrowsExit $local $hp $code }
    $sbLG = { param($lines, $more = @{}) New-NvRestartrowsLog $lines $more }
    & $cz 'no log folder at all' @()
    & $cz 'a log folder with no exit' @((& $sbLG @((Get-NvRestartrowsLogLine '2026-10-20 09:55:00.000' 'x'))))
    & $cz 'a clean exit with no renderer line' @((& $sbLG @((& $sbX '2026-10-20 09:55:02.000'))))
    & $cz 'a plain exit with a code' @((& $sbLG @((& $sbX '2026-10-20 09:55:02.000' '137'))))
    & $cz 'the crashed line' @((& $sbLG @((Get-NvRestartrowsCrashed '2026-10-20 09:55:02.000' 100))))
    & $cz 'the crashed line of another pid' @((& $sbLG @((Get-NvRestartrowsCrashed '2026-10-20 09:55:02.000' 1000))))
    & $cz 'the crashed line before the window' @((& $sbLG @((Get-NvRestartrowsCrashed '2026-10-20 09:49:50.000' 100))))
    & $cz 'the exit of another pid' @((& $sbLG @((& $sbX '2026-10-20 09:55:02.000' '0' 1000))))
    & $cz 'the exit before the window' @((& $sbLG @((& $sbX '2026-10-20 09:49:50.000' '0'))))
    & $cz 'a line after the window' @((& $sbLG @((& $sbX '2026-10-20 10:00:30.000' '1'))))
    foreach ($r in 'oom', 'OOM', 'crashed', 'abnormal-exit', 'killed', 'launch-failed', 'integrity-failure', 'clean-exit', 'unresponsive') {
        & $cz "a renderer gone: $r" @((& $sbLG @((& $sbG '2026-10-20 09:55:00.000' $r), (& $sbX '2026-10-20 09:55:02.000'))))
    }
    & $cz 'a renderer gone 10 s before the exit' @((& $sbLG @((& $sbG '2026-10-20 09:54:52.000' 'oom'), (& $sbX '2026-10-20 09:55:02.000'))))
    & $cz 'a renderer gone 11 s before the exit' @((& $sbLG @((& $sbG '2026-10-20 09:54:51.000' 'oom'), (& $sbX '2026-10-20 09:55:02.000'))))
    & $cz 'a renderer gone after the exit' @((& $sbLG @((& $sbX '2026-10-20 09:55:02.000'), (& $sbG '2026-10-20 09:55:03.000' 'oom'))))
    & $cz 'a renderer gone, the window not out yet' @((& $sbLG @((& $sbG '2026-10-20 09:55:00.000' 'oom'), (& $sbX '2026-10-20 09:55:02.000')))) '2026-10-20T00:49:55Z' '2026-10-20T00:55:12Z'
    & $cz 'a renderer gone, the window out, 5 s late' @((& $sbLG @((& $sbG '2026-10-20 09:55:00.000' 'oom'), (& $sbX '2026-10-20 09:55:02.000')))) '2026-10-20T00:49:55Z' '2026-10-20T00:55:15Z'
    & $cz 'another host exits in the same 10 s: none known' @((& $sbLG @((& $sbG '2026-10-20 09:55:00.000' 'oom'), (& $sbX '2026-10-20 09:55:02.000'), (& $sbX '2026-10-20 09:55:04.000' '0' 200))))
    & $cz 'two renderers gone and two hosts out: oom' @((& $sbLG @((& $sbG '2026-10-20 09:55:00.000' 'oom'), (& $sbG '2026-10-20 09:55:01.000' 'oom'), (& $sbX '2026-10-20 09:55:02.000'), (& $sbX '2026-10-20 09:55:04.000' '0' 200))))
    & $cz 'an exit of another host before the renderer line' @((& $sbLG @((& $sbX '2026-10-20 09:54:50.000' '0' 200), (& $sbG '2026-10-20 09:55:00.000' 'oom'), (& $sbX '2026-10-20 09:55:02.000'))))
    & $cz 'the latest of two renderer lines is the one' @((& $sbLG @((& $sbG '2026-10-20 09:54:58.000' 'killed'), (& $sbG '2026-10-20 09:55:00.000' 'oom'), (& $sbX '2026-10-20 09:55:02.000'), (& $sbX '2026-10-20 09:55:03.000' '0' 200))))
    & $cz 'a log written too long before the window' @((& $sbLG @((& $sbX '2026-10-20 09:55:02.000' '1')) @{} '2026-10-20T00:48:00Z'))
    & $cz 'a log written a minute before the window' @((& $sbLG @((& $sbX '2026-10-20 09:55:02.000' '1')) @{} '2026-10-20T00:48:55Z'))
    & $cz 'a folder whose name is no stamp' @((New-NvRestartrowsLog @((& $sbX '2026-10-20 09:55:02.000' '1')) @{} '2026-10-20T00:59:00Z' 'exthost'))
    & $cz 'a folder named in small letters' @((New-NvRestartrowsLog @((& $sbX '2026-10-20 09:55:02.000' '1')) @{} '2026-10-20T00:59:00Z' '20261020t090000'))
    & $cz 'a log with a byte-order mark and CRLF line ends' @((& $sbLG @((& $sbX '2026-10-20 09:55:02.000' '1')) @{ bom = $true; eol = "`r`n" }))
    & $cz 'a line that is not a log line' @((& $sbLG @('2026-10-20 09:55:02.000 Extension host with pid 100 exited with code: 1,')))
    & $cz 'a time that is no time: the whole answer is none' @((& $sbLG @((Get-NvRestartrowsCrashed '2026-10-20 09:55:01.000' 100), (Get-NvRestartrowsLogLine '2026-13-20 09:55:02.000' 'x'))))
    & $cz 'two roots, the exit in the second' @((& $sbLG @((Get-NvRestartrowsLogLine '2026-10-20 09:55:00.000' 'x'))), (New-NvRestartrowsLog @((& $sbX '2026-10-20 09:55:02.000' '1')) @{ root = 'b' }))
    & $cz 'a host pid of 0' @((& $sbLG @((& $sbX '2026-10-20 09:55:02.000' '1' 0)))) '2026-10-20T00:49:55Z' $t0 0
    & $cz 'an exit code with capitals in the message' @((& $sbLG @((Get-NvRestartrowsLogLine '2026-10-20 09:55:02.000' 'EXTENSION HOST WITH PID 100 EXITED WITH CODE: 1, SIGNAL: UNKNOWN'))))

    # --- Test-ChatRestartMid, Test-ChatStoppedByHand -------------------------
    $sbM = { param($n, $type, $text, $stop = $null) [ordered]@{ name = "mid $n"; input = [ordered]@{ kind = 'mid'; last = [ordered]@{ type = $type; text = $text; stop = $stop } } } }
    & $sbM 'an assistant tool_use' 'assistant' '' 'tool_use'
    & $sbM 'an assistant end_turn' 'assistant' 'x' 'end_turn'
    & $sbM 'an assistant, a stop reason in capitals' 'assistant' '' 'TOOL_USE'
    & $sbM 'an assistant with none' 'assistant' '' $null
    & $sbM 'a user prompt' 'user' 'hi'
    & $sbM 'a user prompt in capitals' 'USER' 'hi'
    & $sbM 'a user with no text' 'user' ''
    & $sbM 'a stop by hand' 'user' '[Request interrupted by user]'
    & $sbM 'a stop by hand for a tool, padded' 'user' " `t[request interrupted by user for tool use]"
    & $sbM 'a stop by hand, the bracket missing' 'user' 'Request interrupted by user'
    & $sbM 'an assistant''s words of a stop' 'assistant' '[Request interrupted by user]' 'tool_use'
    & $sbM 'a command name' 'user' '<command-name>/x</command-name>'
    & $sbM 'a command message padded' 'user' '  <Command-Message>x'
    & $sbM 'a command stderr' 'user' '<local-command-stderr>x'
    & $sbM 'a tag that is not a command' 'user' '<command-nam>x'
    & $sbM 'a system record' 'system' 'x'
    & $sbM 'no type' $null 'x'
    [ordered]@{ name = 'mid no last message'; input = [ordered]@{ kind = 'mid'; last = $null } }

    # --- Read-ChatqAskState --------------------------------------------------
    $sbK = { param($n, $files) [ordered]@{ name = "marks $n"; input = [ordered]@{ kind = 'marks'; zone = $kst; now = '2026-10-20T01:00:00Z'; files = @($files) } } }
    $mk = { param($name, $mtime = '2026-10-20T00:00:00Z') [ordered]@{ name = $name; mtime = $mtime } }
    & $sbK 'no auto folder' @()
    & $sbK 'keys of the answered' @((& $mk 'aaa_u-1.json'), (& $mk 'bbb_h100.json'), (& $mk 'ccc_x.shown'))
    & $sbK 'keys that do not fit' @((& $mk 'aaa.json'), (& $mk 'a_b_c.json'), (& $mk '_x.json'), (& $mk 'a_.json'), (& $mk 'a b_c.json'), (& $mk 'aaa_u.1.json'), (& $mk 'AAA_u-1.JSON'))
    & $sbK 'other extensions' @((& $mk 'aaa_u-1.txt'), (& $mk 'aaa_u-2.json.bak'), (& $mk 'aaa_u-3'))
    & $sbK 'the age limit' @((& $mk 'aaa_old.json' '2026-10-12T00:59:59Z'), (& $mk 'aaa_edge.json' '2026-10-12T01:00:00Z'), (& $mk 'aaa_new.json' '2026-10-12T01:00:01Z'))
    & $sbK 'a folder with a key''s name' @([ordered]@{ name = 'dir_key.json'; mtime = '2026-10-20T00:00:00Z'; isDir = $true })

    # --- the look's prune writes: the notes it leaves, and the marks it drops -
    $sbPr = { param($n, $notes, $passMore = @{}, $files = $null)
        $f = if ($files) { $files } else { @((& $sbF 'aaa' $prompt), (& $sbF 'bbb' $prompt)) }
        & $sbL "prune $n" $f @($notes) @((& $sbP $t0 $passMore)) @{ after = $true } }
    $two = @((& $sbC 'aaa'), (& $sbC 'bbb'))
    & $sbPr 'every chat kept: the note as it was' @((& $sbN '100.json' $two))
    & $sbPr 'one chat answered: the other kept' @((& $sbN '100.json' $two)) @{ asked = @('aaa_u-1') }
    & $sbPr 'every chat answered: the note goes' @((& $sbN '100.json' $two)) @{ asked = @('aaa_u-1', 'bbb_u-1') }
    & $sbPr 'a note over 12 hours old goes' @((& $sbN '100.json' $two @{ at = '2026-10-19T12:59:00.0000000Z' }))
    & $sbPr 'a note of a host still alive stays' @((& $sbN '100.json' $two)) @{ alive = @(100); asked = @('aaa_u-1') }
    & $sbPr 'a note that is no JSON goes' @([ordered]@{ name = '100.json'; text = 'not json' })
    & $sbPr 'a note with a name that is no pid stays' @((& $sbN 'abc.json' $two)) @{ asked = @('aaa_u-1', 'bbb_u-1') }
    & $sbPr 'a note of a host that went: goneAt and the cause kept' @((& $sbN '100.json' $two @{ goneAt = '2026-10-20T00:58:00.0000000Z' })) @{ asked = @('aaa_u-1') }
    & $sbPr 'a chat that finished its turn: dropped' @((& $sbN '100.json' $two)) @{} @((& $sbF 'aaa' @((& $sbU), (& $sbA 'end_turn'))), (& $sbF 'bbb' $prompt))
    $sbMp = { param($n, $files) [ordered]@{ name = "marksprune $n"; input = [ordered]@{ kind = 'marksprune'; zone = $kst; now = '2026-10-20T01:00:00Z'; files = @($files) } } }
    & $sbMp 'no auto folder' @()
    & $sbMp 'old json and shown go, new stay' @((& $mk 'aaa_old.json' '2026-10-12T00:59:59Z'), (& $mk 'aaa_old.shown' '2026-10-12T00:59:59Z'), (& $mk 'aaa_new.json'), (& $mk 'aaa_new.shown'))
    & $sbMp 'the edge stays' @((& $mk 'aaa_edge.json' '2026-10-12T01:00:00Z'), (& $mk 'aaa_edge.shown' '2026-10-12T01:00:00Z'))
    & $sbMp 'other extensions are not touched' @((& $mk 'aaa_old.txt' '2026-10-01T00:00:00Z'), (& $mk 'aaa_old' '2026-10-01T00:00:00Z'), (& $mk 'aaa_old.json.bak' '2026-10-01T00:00:00Z'))
    & $sbMp 'any name, the extension in capitals' @((& $mk 'weird name.JSON' '2026-10-01T00:00:00Z'), (& $mk 'k_x.Shown' '2026-10-01T00:00:00Z'))
    & $sbMp 'a folder is not a mark' @([ordered]@{ name = 'dir_key.json'; mtime = '2026-10-01T00:00:00Z'; isDir = $true })
} -Expect {
    param($In, $Name)
    $kind = [string]$In.kind
    if ($kind -eq 'mid') {
        $last = if ($null -eq $In.last) { $null } else { [pscustomobject]@{ Type = $In.last.type; Text = $In.last.text; StopReason = $In.last.stop } }
        return [ordered]@{ mid = [bool](Test-ChatRestartMid $last); hand = [bool](Test-ChatStoppedByHand $last) }
    }
    Use-NvTimeZone ([string]$In.zone.id) {
        if ($kind -eq 'look') { return (Invoke-NvRestartrowsLook $In $Name) }
        $data = Enter-NvData $Name
        if ($kind -eq 'marksprune') {
            if (@($In.files).Count) { $null = New-Item -ItemType Directory -Path $script:ChatqAutoDir -Force }
            foreach ($f in @($In.files)) {
                $p = Join-Path $script:ChatqAutoDir ([string]$f.name)
                if ($f.PSObject.Properties['isDir'] -and $f.isDir) { $null = New-Item -ItemType Directory -Path $p -Force; continue }
                [IO.File]::WriteAllText($p, '{}', $script:NvUtf8)
                [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
            }
            Use-NvClock ([string]$In.now) { $null = Read-ChatqAskState }
            $left = [string[]]@(if (Test-Path -LiteralPath $script:ChatqAutoDir) { Get-ChildItem -LiteralPath $script:ChatqAutoDir -Force | ForEach-Object { $_.Name } })
            [Array]::Sort($left, [StringComparer]::Ordinal)
            return [ordered]@{ left = @($left) }
        }
        if ($kind -eq 'marks') {
            $null = New-Item -ItemType Directory -Path $script:ChatqAutoDir -Force
            foreach ($f in @($In.files)) {
                $p = Join-Path $script:ChatqAutoDir ([string]$f.name)
                if ($f.PSObject.Properties['isDir'] -and $f.isDir) { $null = New-Item -ItemType Directory -Path $p -Force; continue }
                [IO.File]::WriteAllText($p, '{}', $script:NvUtf8)
                [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
            }
            if (-not @($In.files).Count) { Remove-Item -LiteralPath $script:ChatqAutoDir -Recurse -Force -EA SilentlyContinue }
            $keys = $null
            Use-NvClock ([string]$In.now) { $script:OverlayRestartKeys = @((Read-ChatqAskState -NoPrune).Keys) }
            $keys = [string[]]@($script:OverlayRestartKeys)
            $script:OverlayRestartKeys = $null
            [Array]::Sort($keys, [StringComparer]::Ordinal)
            return [ordered]@{ keys = @($keys) }
        }
        # cause
        $logRoot = Join-Path $data 'code-logs'
        Write-NvRestartrowsLogs $logRoot $In.logs
        $wasRoots = $script:ChatHostLogRootsSeam
        try {
            $script:OverlayRestartRoots = @((Join-Path $logRoot 'a'), (Join-Path $logRoot 'b'))
            $script:ChatHostLogRootsSeam = { return @($script:OverlayRestartRoots) }
            $c = Get-ChatHostEndCause ([int]$In.hp) (ConvertTo-NvRestartrowsLocal ([string]$In.from)) (ConvertTo-NvRestartrowsLocal ([string]$In.to))
            return [ordered]@{ cause = [string]$c }
        }
        finally { $script:ChatHostLogRootsSeam = $wasRoots }
    }
}
