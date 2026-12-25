# Cyberdeck Mk.5, src/codex-appserver.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region codex app-server, asked a few things ------------------------------------
# codex app-server speaks JSON-RPC over stdio: one JSON object per line each
# way, a request {id, method, params}, its reply {id, result} or {id, error},
# and notifications {method, params} with no id that it sends whenever it
# likes. The VS Code panel runs one per window, privately; chatq starts its
# own for the few questions only it can answer without a model turn - how
# much of the plan is used, which threads there are, how a turn ended.
#
# What a short-lived one does, measured on codex-cli 0.159.2 (TESTING.md,
# S-A4): it answers initialize in about 0.1 s and account/rateLimits/read in
# 0.5 to 1 s. It exits the moment its stdin ends, and a reply still being
# worked out then is never sent - so stdin cannot be written once and closed,
# as Invoke-ChatqProcess does; it stays open until every reply is in. Closed
# after that, the server exits by itself within 50 ms. A rate-limit read left
# auth.json as it was. Started on a CODEX_HOME that is not there, it makes
# one - its state databases and all - so a home that is not there is never
# handed to it.
#
# What chatq leaves out, on purpose: --strict-config (a config.toml field a
# newer panel wrote would fail every read here, for no gain), --no-daemon (a
# stdio app-server is its own server; the flag is for exec and the commands
# that may route through a shared daemon), --listen (stdio is the default),
# and --analytics-default-enabled (the panel's own opt-in, not chatq's). The
# environment is a run's (New-ChatqProcessStartInfo): OPENAI_API_KEY and
# CODEX_API_KEY dropped, so what is read is the ChatGPT login the jobs bill.

function Invoke-ChatqCodexRpc {
    <#
    Starts codex app-server on -CodexHome, says initialize and initialized,
    sends each request, and waits for every reply - then ends the server,
    always, a timeout or an error included. Never throws.

    -Method/-Params for one request; -Calls for several in one start, each
    @{ method = ...; params = ... } (params may be left out). -Experimental
    asks for the experimental methods and fields (thread/queue/*, ...).

    Returns {Ok, Why, Init, Results, Errors, Notes, Asked, Ms, Pid}:
      Ok       every request was answered, with a result or an error
      Why      when not Ok: 'no codex CLI', 'no Codex home at <path>',
               'did not start: ...', 'initialize: <error>', 'timed out',
               'exited'
      Init     initialize's result (userAgent, codexHome, platformOs)
      Results  one per request, in order: its result, $null for one that
               failed or was never answered - the "no data" every caller
               falls back from
      Errors   one per request: the error's message, $null for a result
      Notes    the notifications' method names, in order (skipped)
      Asked    the server's own requests, by method - each refused at once,
               so none waits on an answer chatq never gives
    thread/list always goes with useStateDbOnly:true, whatever was passed:
    left out or false, the server scans every rollout and repairs Codex's
    own thread database from them - a write, from what is meant as a read.
    #>
    param(
        [string]$Method, $Params, [object[]]$Calls,
        [string]$CodexHome = $script:ChatCodexHome,
        [switch]$Experimental, [int]$TimeoutSec = 15
    )
    $s = Start-ChatqCodexRpc @PSBoundParameters
    try {
        # a second at a time: the deadline Start set is what ends a wait
        $r = $null
        while (-not $r) { $r = Step-ChatqCodexRpc $s -WaitMs 1000 }
        return $r
    }
    catch { return (Close-ChatqCodexRpc $s "failed: $($_.Exception.Message)") }
    finally { $null = Close-ChatqCodexRpc $s 'failed: left unfinished' }
}

function Start-ChatqCodexRpc {
    <#
    Invoke-ChatqCodexRpc in pieces, for a caller that cannot wait - the
    Windows panel draws on the thread that asks: this starts the server
    and says initialize; Step-ChatqCodexRpc takes the replies in as they
    come, -WaitMs at a time, and hands back Invoke's result once there is
    one; Close-ChatqCodexRpc ends it early. The same parameters as Invoke;
    -TimeoutSec runs from the end of the version read, across every Step. Never throws: what
    stops it before a server runs is a session already done, its result
    waiting for the first Step.
    #>
    param(
        [string]$Method, $Params, [object[]]$Calls,
        [string]$CodexHome = $script:ChatCodexHome,
        [switch]$Experimental, [int]$TimeoutSec = 15
    )
    $list = @(@(if ($Method) { @{ method = $Method; params = $Params } }) + @($Calls | Where-Object { $_ }))
    $s = @{
        Sw = [System.Diagnostics.Stopwatch]::StartNew(); List = $list; Proc = $null; Pid = $null
        Phase = 'init'; Deadline = (Get-Date).AddSeconds($TimeoutSec); Done = $null
        Init = @{ Result = $null; Error = $null }
        St = @{
            Want = @{}; Task = $null
            Results = [object[]]::new($list.Count); Errors = [object[]]::new($list.Count)
            Notes = [System.Collections.Generic.List[string]]::new(); Asked = [System.Collections.Generic.List[string]]::new()
        }
    }
    try {
        $exe = Find-ChatqExe codex
        if (-not $exe) { $null = Close-ChatqCodexRpc $s 'no codex CLI'; return $s }
        if (-not $CodexHome) { $CodexHome = Get-ChatqHomeDir 'codex' '' }
        if (-not (Test-Path -LiteralPath $CodexHome -PathType Container)) { $null = Close-ChatqCodexRpc $s "no Codex home at $CodexHome"; return $s }
        # older than the floor: not asked at all - it would only answer
        # "unknown variant", a start's worth of nothing. Read again before
        # refusing: the cached version outlives an upgrade in place, and
        # refresh, the way to say "codex is new now", went on refusing
        $v = Get-ChatqCliVersion $exe
        if ($v -and (Compare-ChatVersion $v $script:ChatqCodexAppServerMin) -eq -1) { $v = Get-ChatqCliVersion $exe -Fresh }
        if ($v -and (Compare-ChatVersion $v $script:ChatqCodexAppServerMin) -eq -1) {
            $null = Close-ChatqCodexRpc $s "codex $v is older than $($script:ChatqCodexAppServerMin)"
            return $s
        }
        # the clock starts here, not at the top: an uncached `codex --version`
        # under load could eat the whole budget and time out the first RPC
        $s.Deadline = (Get-Date).AddSeconds($TimeoutSec)
        try {
            $psi = New-ChatqProcessStartInfo -Exe $exe -ArgList @('app-server') -SetEnv @{ CODEX_HOME = $CodexHome }
            $s.Proc = Start-ChatqProcess $psi
            $s.Pid = $s.Proc.Id
        }
        catch { $null = Close-ChatqCodexRpc $s "did not start: $($_.Exception.Message)"; return $s }
        # stderr read to its end beside: a full pipe would stall the server
        $null = $s.Proc.StandardError.ReadToEndAsync()
        $info = [ordered]@{ name = 'chatq'; version = $(if ($script:ChatVersion) { [string]$script:ChatVersion } else { '0' }) }
        $init = [ordered]@{ clientInfo = $info }
        if ($Experimental) { $init['capabilities'] = [ordered]@{ experimentalApi = $true } }
        $s.St.Want['0'] = -1
        if (-not (Send-ChatqCodexRpcLine $s.Proc ([ordered]@{ id = 0; method = 'initialize'; params = $init }))) { $null = Close-ChatqCodexRpc $s 'exited' }
    }
    catch { $null = Close-ChatqCodexRpc $s "failed: $($_.Exception.Message)" }
    return $s
}

function Step-ChatqCodexRpc {
    <#
    Takes in what the server of a Start-ChatqCodexRpc session has said,
    waiting up to -WaitMs for more; 0 reads only what is there already.
    $null while replies are still owed and its deadline is ahead; else the
    result, the server ended. Once initialize is answered the requests go
    out, all at once - the server works them side by side. -ExitWaitMs
    goes to Close-ChatqCodexRpc as the session ends: a panel's pass gives
    the server less time to leave by itself than a caller that can wait.
    #>
    param($S, [int]$WaitMs = 0, [int]$ExitWaitMs = 2000)
    if ($S.Done) { return $S.Done }
    $close = { param($why) Close-ChatqCodexRpc $S $why -ExitWaitMs $ExitWaitMs }
    try {
        $until = (Get-Date).AddMilliseconds($WaitMs)
        if ($S.Phase -eq 'init') {
            $why = Receive-ChatqCodexRpc $S.Proc $S.St $S.Deadline -Init $S.Init -Until $until
            if ($why -eq 'pending') { return $null }
            if ($why) { return (& $close $why) }
            if ($S.Init.Error) { return (& $close "initialize: $($S.Init.Error)") }
            if (-not (Send-ChatqCodexRpcLine $S.Proc ([ordered]@{ method = 'initialized' }))) { return (& $close 'exited') }
            for ($i = 0; $i -lt $S.List.Count; $i++) {
                $m = [string](Get-ChatField $S.List[$i] 'method')
                $msg = [ordered]@{ id = $i + 1; method = $m }
                $pa = Get-ChatqCodexRpcParams $m (Get-ChatField $S.List[$i] 'params')
                if ($null -ne $pa) { $msg['params'] = $pa }
                $S.St.Want[[string]($i + 1)] = $i
                if (-not (Send-ChatqCodexRpcLine $S.Proc $msg)) { return (& $close 'exited') }
            }
            $S.Phase = 'ask'
        }
        $why = Receive-ChatqCodexRpc $S.Proc $S.St $S.Deadline -Until $until
        if ($why -eq 'pending') { return $null }
        return (& $close $why)
    }
    catch { return (& $close "failed: $($_.Exception.Message)") }
}

function Close-ChatqCodexRpc {
    <#
    Ends a Start-ChatqCodexRpc session's server and keeps its result: Ok
    when -Why is empty. A session already done keeps the result it has, so
    a second close - a finally after the answer - changes nothing.
    -ExitWaitMs: how long the server gets to leave by itself first.
    #>
    param($S, [string]$Why, [int]$ExitWaitMs = 2000)
    if ($S.Done) { return $S.Done }
    $p = $S.Proc
    if ($p) {
        # End of stdin is the server's own way out; one that is still there a
        # moment later - hung on a request, or never read its input - is
        # ended with all it started
        try { $p.StandardInput.Close() } catch {}
        $gone = try { $p.WaitForExit($ExitWaitMs) } catch { $false }
        if (-not $gone) { Stop-ChatqTree $p; try { [void]$p.WaitForExit(5000) } catch {} }
        try { $p.Dispose() } catch {}
        $S.Proc = $null
    }
    $S.Phase = 'done'
    # initialize's answer only once it was a good one
    $init = if ($S.Init.Error) { $null } else { $S.Init.Result }
    $S.Done = [pscustomobject]@{ Ok = (-not $Why); Why = $(if ($Why) { $Why } else { $null }); Init = $init
        Results = $S.St.Results; Errors = $S.St.Errors; Notes = @($S.St.Notes); Asked = @($S.St.Asked)
        Ms = [int]$S.Sw.ElapsedMilliseconds; Pid = $S.Pid
    }
    return $S.Done
}

function Get-ChatqCodexRpcParams {
    # A request's params as they go out: thread/list's with useStateDbOnly
    # forced on (Invoke-ChatqCodexRpc says why), every other as given
    param([string]$Method, $Params)
    if ($Method -ne 'thread/list') { return $Params }
    $out = [ordered]@{}
    if ($Params -is [System.Collections.IDictionary]) { foreach ($k in $Params.Keys) { $out[[string]$k] = $Params[$k] } }
    elseif ($null -ne $Params) { foreach ($pr in $Params.PSObject.Properties) { $out[$pr.Name] = $pr.Value } }
    $out['useStateDbOnly'] = $true
    return $out
}

function Send-ChatqCodexRpcLine {
    # One message, one line, as raw UTF-8 bytes (Start-ChatqProcess says
    # why). $false when it cannot be written: the server has gone, and its
    # pipe with it.
    param($Proc, $Message)
    $b = (New-Object System.Text.UTF8Encoding $false).GetBytes((ConvertTo-Json $Message -Compress -Depth 20) + "`n")
    try {
        $Proc.StandardInput.BaseStream.Write($b, 0, $b.Length)
        $Proc.StandardInput.BaseStream.Flush()
        return $true
    }
    catch { return $false }
}

function Receive-ChatqCodexRpc {
    <#
    Reads the server's lines until every id in $State.Want is answered;
    $null then, else 'timed out' or 'exited'. A reply goes into $State's
    Results or Errors by its slot - or into -Init for initialize's, slot -1.
    A notification is noted and skipped. A request from the server is
    refused at once. A line that is no JSON is skipped; a reply that will
    not parse, but whose id can be read, counts as answered with an error,
    so one odd reply never waits out the timeout.
    -Until, sooner than -Deadline: 'pending' once it passes with replies
    still owed - a Step that may wait only so long. A line already in is
    taken past it all the same, so a poll that waits 0 ms still reads.
    #>
    param($Proc, $State, [datetime]$Deadline, [hashtable]$Init, $Until)
    while ($State.Want.Count) {
        if (-not $State.Task) { $State.Task = $Proc.StandardOutput.ReadLineAsync() }
        $now = Get-Date
        if ($now -ge $Deadline) { return 'timed out' }
        if (-not $State.Task.IsCompleted) {
            $end = if ($Until -is [datetime] -and $Until -lt $Deadline) { $Until } else { $Deadline }
            $left = ($end - $now).TotalMilliseconds
            if ($left -le 0) { return 'pending' }
            # waited a second at a time, so the deadline is looked at even
            # while the server says nothing
            $ready = $false
            try { $ready = $State.Task.Wait([int][Math]::Max(1, [Math]::Min($left, 1000))) } catch { return 'exited' }
            if (-not $ready) { continue }
        }
        if ($State.Task.IsFaulted -or $State.Task.IsCanceled) { return 'exited' }
        $line = $State.Task.Result
        $State.Task = $null
        if ($null -eq $line) { return 'exited' }
        if (-not $line.Trim()) { continue }
        $m = try { $line | ConvertFrom-Json } catch { $null }
        if (-not $m) {
            # codex writes its id first or last: {"id":3,"result":...} and
            # {"error":{...},"id":3} both
            $key = if ($line -match '^\{"id":(\d+),') { $Matches[1] } elseif ($line -match ',"id":(\d+)\}\s*$') { $Matches[1] } else { $null }
            if ($null -ne $key -and $State.Want.ContainsKey($key)) {
                $slot = $State.Want[$key]
                $State.Want.Remove($key)
                if ($slot -lt 0) { $Init.Error = 'a reply that could not be read' } else { $State.Errors[$slot] = 'a reply that could not be read' }
            }
            continue
        }
        $id = Get-ChatField $m 'id'
        $method = Get-ChatField $m 'method'
        if ($method) {
            if ($null -ne $id) {
                $null = Send-ChatqCodexRpcLine $Proc ([ordered]@{ id = $id; error = [ordered]@{ code = -32601; message = 'chatq answers no requests' } })
                $State.Asked.Add([string]$method)
            }
            else { $State.Notes.Add([string]$method) }
            continue
        }
        if ($null -eq $id) { continue }
        $key = [string]$id
        if (-not $State.Want.ContainsKey($key)) { continue }
        $slot = $State.Want[$key]
        $State.Want.Remove($key)
        $err = Get-ChatField $m 'error'
        $say = if ($null -ne $err) { $t = [string](Get-ChatField $err 'message'); if ($t) { $t } else { 'error' } } else { $null }
        if ($slot -lt 0) { $Init.Error = $say; $Init.Result = $(if ($null -eq $err) { Get-ChatField $m 'result' }) }
        elseif ($null -ne $err) { $State.Errors[$slot] = $say }
        else { $State.Results[$slot] = Get-ChatField $m 'result' }
    }
    return $null
}

#endregion

#region the Codex sidebar ----------------------------------------------------
# The VS Code Codex panel runs one private `codex app-server` per window (a
# child of Code.exe). `thread/queue/add` - what `codex queue` sends - reaches
# the panel only for a thread it has loaded; the panel then runs the item with
# no click, and any other thread's item waits for good (FUTURE_WORK.md
# "Deliver into a live Codex chat through `codex queue`", docs/
# provider-core-spec.md 5). So a Codex job for a thread the sidebar holds is
# queued, waited on for a short while, and - not taken - taken back with
# thread/queue/delete and run headless as ever. The thread is the sidebar's
# when its rollout is held open for writing (codex holds it for as long as the
# thread is loaded) and an extension's app-server runs; neither alone is
# enough (Test-ChatCodexSidebar). New-ChatqRunLaunch starts
# src/codex-sidebar-run.ps1, the bridge, in codex's place.

# the wait for the sidebar to take a queued item, counted in seconds the
# thread is not busy with another turn; how often the rollout is looked at; how
# long a turn may be open with no writer left before it is called closed
# mid-turn; and how long one app-server question may take (the tests set them
# down, and the bridge reads each from the CHATQ_NATIVE_SEAMS file as codexTakeSec,
# codexPollSec, codexGoneSec and codexRpcSec)
$script:ChatCodexSidebarTakeSec = 20
$script:ChatCodexSidebarPollSec = 1
$script:ChatCodexSidebarGoneSec = 10
$script:ChatCodexSidebarRpcSec = 15
# a turn open this long with no record written is a dead one, not the user's
$script:ChatCodexSidebarQuietMin = 10
# tests: $true or $false in place of looking for an extension's app-server
# (native-step.ps1's codexSidebarProcs, as chatqd's seam), so a twin run
# never sees this PC's own VS Code Codex; $null looks
$script:ChatCodexSidebarProcsSeam = $null

function Test-ChatCodexSidebarProc {
    <#
    Whether an extension's app-server runs: in -Table (Get-ChatProcessTable's
    @{ Pid; Parent; Name } by pid) a codex whose parent is Code or Code -
    Insiders, names case-blind with a trailing .exe cut. No command line is
    read; a false hit costs one queue item nobody takes. Pure.
    #>
    param($Table)
    if (-not $Table) { return $false }
    foreach ($p in @($Table.Values)) {
        if (([string]$p.Name -replace '\.exe$', '') -ne 'codex') { continue }
        $par = $Table[[int]$p.Parent]
        if ($par -and ([string]$par.Name -replace '\.exe$', '') -in 'Code', 'Code - Insiders') { return $true }
    }
    return $false
}

function Test-ChatCodexWriteHeld {
    # $true only for a rollout whose open, asking others to leave it no
    # writer, fails with a sharing violation: a missing file or any other
    # error is $false
    param([string]$Path)
    try { ([System.IO.FileStream]::new($Path, 'Open', 'Read', 'Read')).Dispose(); return $false }
    catch {
        $e = $_.Exception
        while ($e.InnerException) { $e = $e.InnerException }
        return ($e.HResult -eq -2147024864)
    }
}

# Deferred: DEFERRED.md "Codex sidebar delivery is Windows-only"
function Test-ChatCodexSidebar {
    # whether a thread's rollout is the sidebar's: held open for writing, and
    # an extension's app-server running
    param([string]$Rollout)
    if (-not $script:ChatqIsWindows -or -not $Rollout) { return $false }
    if (-not (Test-ChatCodexWriteHeld $Rollout)) { return $false }
    if ($null -ne $script:ChatCodexSidebarProcsSeam) { return [bool]$script:ChatCodexSidebarProcsSeam }   # tests
    return (Test-ChatCodexSidebarProc (Get-ChatProcessTable))
}

function Get-ChatqCodexSidebarBridge {
    # What a sidebar run is started as in codex's place: this PowerShell, and the bridge's entry
    return [pscustomobject]@{ Exe = (Get-Process -Id $PID).Path; Script = (Join-Path (Join-Path $script:ChatRoot 'src') 'codex-sidebar-run.ps1') }
}

function Remove-ChatCodexQueued {
    <#
    Takes a queued prompt back: the thread's queue is listed through a
    private app-server (thread/queue/list), and the item whose
    clientUserMessageId is -MsgId deleted (thread/queue/delete). 'deleted'
    when it was; 'gone' when it is not there - the sidebar took it, or it was
    never added - or the delete said false; 'unknown' when a session did not
    answer or an answer was an error.
    #>
    param([string]$Thread, [string]$MsgId, [string]$CodexHome = $script:ChatCodexHome)
    $l = Invoke-ChatqCodexRpc -Method 'thread/queue/list' -Params ([ordered]@{ threadId = $Thread }) -CodexHome $CodexHome -Experimental -TimeoutSec $script:ChatCodexSidebarRpcSec
    if (-not $l.Ok -or $l.Errors[0]) { return 'unknown' }
    $item = @(@(Get-ChatField $l.Results[0] 'data') | Where-Object { $_ -and [string](Get-ChatField $_ 'clientUserMessageId') -eq $MsgId })[0]
    if (-not $item) { return 'gone' }
    $d = Invoke-ChatqCodexRpc -Method 'thread/queue/delete' -Params ([ordered]@{ threadId = $Thread; queuedSubmissionId = [string](Get-ChatField $item 'id') }) -CodexHome $CodexHome -Experimental -TimeoutSec $script:ChatCodexSidebarRpcSec
    if (-not $d.Ok -or $d.Errors[0]) { return 'unknown' }
    if ((Get-ChatField $d.Results[0] 'deleted') -eq $true) { return 'deleted' }
    return 'gone'
}

function Read-ChatCodexRolloutFrom {
    # The complete lines a rollout holds from byte -From on, and the offset
    # after the last of them: {Pos, Lines}. -From -1: the last -Tail bytes,
    # from their first whole line. Opened shared with a writer.
    param([string]$Path, [int64]$From, [int]$Tail = 1048576)
    $fs = [System.IO.FileStream]::new($Path, 'Open', 'Read', 'ReadWrite,Delete')
    try {
        $len = $fs.Length
        $start = $From
        if ($From -lt 0) { $start = [Math]::Max([int64]0, $len - $Tail) }
        $n = [int][Math]::Max([int64]0, $len - $start)
        $buf = [byte[]]::new($n)
        $got = 0
        if ($n) {
            $null = $fs.Seek($start, 'Begin')
            while ($got -lt $n) { $r = $fs.Read($buf, $got, $n - $got); if ($r -le 0) { break }; $got += $r }
        }
    }
    finally { $fs.Dispose() }
    $first = 0
    # a tail that starts part way through a line: that piece is no record
    if ($From -lt 0 -and $start -gt 0) { $first = [Array]::IndexOf($buf, [byte]10, 0, $got) + 1 }
    $end = if ($got) { [Array]::LastIndexOf($buf, [byte]10, $got - 1) } else { -1 }
    if ($first -le 0 -and $From -lt 0 -and $start -gt 0) { return [pscustomobject]@{ Pos = $start + $got; Lines = @() } }
    if ($end -lt $first) { return [pscustomobject]@{ Pos = $start + $first; Lines = @() } }
    $text = [System.Text.UTF8Encoding]::new($false).GetString($buf, $first, $end + 1 - $first)
    return [pscustomobject]@{ Pos = $start + $end + 1; Lines = @($text -split "`r?`n" | Where-Object { $_ }) }
}

function ConvertFrom-ChatCodexRolloutLine {
    <#
    One rollout line as {Kind; Turn; Text; Type; At}, or $null for one the bridge
    does not read. Kind: start (task_started), done (task_complete, Text its
    last_agent_message), abort (turn_aborted), error (an error event, Text its
    message), user and assistant (a message's text, whitespace as written),
    tool (a tool call, Type its type); At the record's own time. The type is looked for unescaped first,
    so a mention inside a message's text never counts.
    #>
    param([string]$Line)
    if ($Line -notmatch '"type"\s*:\s*"(task_started|task_complete|turn_aborted|error|message|function_call|custom_tool_call|local_shell_call|web_search_call)"') { return $null }
    $o = try { $Line.TrimStart([char]0xFEFF) | ConvertFrom-Json } catch { return $null }
    $p = Get-ChatField $o 'payload'
    $pt = [string](Get-ChatField $p 'type')
    $turn = [string](Get-ChatField $p 'turn_id')
    $at = ConvertTo-ChatqDate (Get-ChatField $o 'timestamp')
    $rec = { param($k, $t, $x) [pscustomobject]@{ Kind = $k; Turn = $turn; Text = [string]$t; Type = [string]$x; At = $at } }
    if ([string](Get-ChatField $o 'type') -eq 'event_msg') {
        switch ($pt) {
            'task_started' { return (& $rec 'start' '' '') }
            'task_complete' { return (& $rec 'done' (Get-ChatField $p 'last_agent_message') '') }
            'turn_aborted' { return (& $rec 'abort' '' '') }
            'error' { return (& $rec 'error' (Get-ChatField $p 'message') '') }
        }
        return $null
    }
    if ([string](Get-ChatField $o 'type') -ne 'response_item') { return $null }
    if ($pt -eq 'message') {
        $role = [string](Get-ChatField $p 'role')
        if ($role -notin 'user', 'assistant') { return $null }
        $want = if ($role -eq 'user') { 'input_text' } else { 'output_text' }
        $text = (@(Get-ChatField $p 'content') | Where-Object { $_ -and [string](Get-ChatField $_ 'type') -eq $want } | ForEach-Object { [string](Get-ChatField $_ 'text') }) -join $(if ($role -eq 'user') { ' ' } else { "`n" })
        return (& $rec $role $text '')
    }
    if ($pt -in 'function_call', 'custom_tool_call', 'local_shell_call', 'web_search_call') { return (& $rec 'tool' '' $pt) }
    return $null
}

function Invoke-ChatCodexHeadless {
    # The headless run a sidebar run falls back to: -Exe with -ArgLine, the
    # launch's own line, the prompt on its stdin; its stdout lines go to -Emit,
    # its stderr bytes to ours, and its exit code is returned
    param([string]$Exe, [string]$ArgLine, [string]$Prompt, [scriptblock]$Emit)
    $psi = New-ChatqProcessStartInfo -Exe $Exe -ArgList @()
    $psi.Arguments = $ArgLine
    $p = Start-ChatqProcess $psi
    try {
        $err = [Console]::OpenStandardError()
        $copy = $p.StandardError.BaseStream.CopyToAsync($err)
        $b = [System.Text.UTF8Encoding]::new($false).GetBytes($Prompt)
        try { $p.StandardInput.BaseStream.Write($b, 0, $b.Length); $p.StandardInput.BaseStream.Flush() } catch {}
        try { $p.StandardInput.Close() } catch {}
        while ($null -ne ($l = $p.StandardOutput.ReadLine())) { $null = & $Emit $l }
        $p.WaitForExit()
        try { $null = $copy.Wait(5000); $err.Flush() } catch {}
        return $p.ExitCode
    }
    finally { try { $p.Dispose() } catch {} }
}

# Deferred: DEFERRED.md "Codex's own goals, and its queue as chatq's"
function Invoke-ChatCodexSidebarRun {
    <#
    The bridge: one prompt into a thread the Codex sidebar has loaded, written
    as codex exec --json writes a run - thread.started, turn.started,
    item.completed, error, turn.completed or turn.failed - so the watcher
    reads it as it reads codex, with codex's exit codes. -Emit takes each line
    (the entry's stdout). docs/provider-core-spec.md 5.4 has the steps; the
    letters below are its.
    The prompt is queued with thread/queue/add and the rollout followed from
    there: a turn that shows the prompt as its user message is the sidebar's
    take (step 3). Not taken within ChatCodexSidebarTakeSec of not-busy
    seconds, the item is deleted and -Exe runs headless with -ArgLine (F).
    Never sent twice: F runs only after an add refused, a delete that said
    deleted, or an unsure add that left no item and no turn. A cancel kills
    this process hard: whoever kills it runs Stop-ChatCodexSidebarRun.
    #>
    param([string]$Thread, [string]$Rollout, [string]$MsgId, [string]$Exe, [string]$ArgLine, [string]$Prompt, [scriptblock]$Emit,
        [string]$CodexHome = (Get-ChatCodexHomeOf $Rollout))
    if (-not $CodexHome) { $CodexHome = $script:ChatCodexHome }
    $line = { param($o) $null = & $Emit (ConvertTo-Json -InputObject $o -Compress -Depth 8) }
    $fail = {
        param([string]$Why)
        & $line ([ordered]@{ type = 'turn.failed'; error = [ordered]@{ message = $Why } })
        return 1
    }
    $headless = {
        param([string]$Why)
        & $line ([ordered]@{ type = 'chatq.sidebar'; route = 'headless'; why = $Why })
        return (Invoke-ChatCodexHeadless -Exe $Exe -ArgLine $ArgLine -Prompt $Prompt -Emit $Emit)
    }
    $want = ($Prompt -replace '\s+', ' ').Trim()
    $want = $want.Substring(0, [Math]::Min(60, $want.Length))
    $poll = { Start-Sleep -Milliseconds ([int]($script:ChatCodexSidebarPollSec * 1000)) }
    # the turn state of the rollout as the records say it, and its position
    $z = @{ Pos = [int64]-1; Open = $false; Turn = ''; Armed = $false; Taken = $false; Ours = ''; Err = $null; Done = $false; Aborted = $false; Last = ''; At = [datetime]::MinValue }
    $busy = {
        # an open turn written to lately: not a failed one that left no closer.
        # The file's time lags behind a writer that holds it open, so the
        # records' own count too
        if (-not $z.Open) { return $false }
        $w = try { (Get-Item -LiteralPath $Rollout -EA Stop).LastWriteTimeUtc } catch { return $false }
        if ($z.At -gt $w) { $w = $z.At }
        return ($w -gt [datetime]::UtcNow.AddMinutes(-$script:ChatCodexSidebarQuietMin))
    }
    # reads on, and takes each record in
    $pull = {
        $r = Read-ChatCodexRolloutFrom $Rollout $z.Pos
        $z.Pos = $r.Pos
        foreach ($l in $r.Lines) {
            $c = ConvertFrom-ChatCodexRolloutLine $l
            if (-not $c) { continue }
            if ($c.At -and $c.At.ToUniversalTime() -gt $z.At) { $z.At = $c.At.ToUniversalTime() }
            $mine = $z.Taken -and $z.Open -and $z.Turn -eq $z.Ours
            switch ($c.Kind) {
                'start' { $z.Open = $true; $z.Turn = $c.Turn }
                'user' {
                    if ($z.Armed -and -not $z.Taken -and $z.Open -and (($c.Text -replace '\s+', ' ').Trim()).Contains($want)) {
                        $z.Taken = $true; $z.Ours = $z.Turn
                        & $line ([ordered]@{ type = 'chatq.sidebar'; route = 'sidebar' })
                        & $line ([ordered]@{ type = 'thread.started'; thread_id = $Thread })
                        & $line ([ordered]@{ type = 'turn.started' })
                    }
                }
                'assistant' { if ($mine -and $c.Text) { & $line ([ordered]@{ type = 'item.completed'; item = [ordered]@{ type = 'agent_message'; text = $c.Text } }) } }
                'tool' { if ($mine) { & $line ([ordered]@{ type = 'item.completed'; item = [ordered]@{ type = $c.Type } }) } }
                'error' { if ($mine) { $z.Err = $c.Text; & $line ([ordered]@{ type = 'error'; message = $c.Text }) } }
                { $_ -in 'done', 'abort' } {
                    if ($mine -and (-not $c.Turn -or $c.Turn -eq $z.Ours)) {
                        if ($c.Kind -eq 'done') { $z.Done = $true; $z.Last = $c.Text } else { $z.Aborted = $true }
                    }
                    $z.Open = $false
                }
            }
        }
    }
    try {
        # 1: the user's own turn in the sidebar is waited out, so the prompt is queued behind it
        & $pull
        while (& $busy) {
            if (-not (Test-ChatCodexWriteHeld $Rollout)) { return (& $headless 'the sidebar let the chat go') }
            Start-Sleep -Milliseconds ([int]($script:ChatCodexSidebarPollSec * 2000))
            & $pull
        }
        # 2: queued; only records written from here on can be our take (an earlier
        # turn that holds the same words is history)
        $z.Armed = $true
        $add = Invoke-ChatqCodexRpc -Method 'thread/queue/add' -TimeoutSec $script:ChatCodexSidebarRpcSec -CodexHome $CodexHome -Experimental -Params ([ordered]@{
                threadId = $Thread; clientUserMessageId = $MsgId
                input = @([ordered]@{ type = 'text'; text = $Prompt; text_elements = @() })
            })
        if ($add.Ok -and $add.Errors[0]) { return (& $headless 'nothing queued') }
        $unsure = -not $add.Ok
        # 3: waited for; the clock counts the seconds the thread is not busy
        $clock = 0.0
        $at = Get-Date
        $held = $true
        while (-not $z.Taken) {
            & $poll
            & $pull
            $now = Get-Date
            if (-not (& $busy)) { $clock += ($now - $at).TotalSeconds }
            $at = $now
            if ($z.Taken) { break }
            $held = Test-ChatCodexWriteHeld $Rollout
            if (-not $held -or $clock -ge $script:ChatCodexSidebarTakeSec) { break }
        }
        if (-not $z.Taken) {
            # 4: not taken: taken back
            $gone = Remove-ChatCodexQueued -Thread $Thread -MsgId $MsgId -CodexHome $CodexHome
            if ($gone -eq 'unknown') { Start-Sleep -Seconds 2; $gone = Remove-ChatCodexQueued -Thread $Thread -MsgId $MsgId -CodexHome $CodexHome }
            if ($gone -eq 'unknown') { return (& $fail 'the Codex sidebar''s queue did not answer - the prompt may still be waiting there') }
            if ($gone -eq 'deleted') { return (& $headless $(if ($held) { 'not taken' } else { 'the sidebar let the chat go' })) }
            # the sidebar took it: its turn is looked for another minute
            $until = (Get-Date).AddSeconds(60)
            while (-not $z.Taken -and (Get-Date) -lt $until) { & $poll; & $pull }
            if (-not $z.Taken) {
                if ($unsure) { return (& $headless 'nothing queued') }
                return (& $fail 'the Codex sidebar took the prompt but no turn showed')
            }
        }
        # 5-7: our turn followed to its end
        $goneAt = $null
        while ($true) {
            if ($z.Done) {
                if ($z.Err -and -not $z.Last) { return (& $fail $z.Err) }
                & $line ([ordered]@{ type = 'turn.completed' })
                return 0
            }
            if ($z.Aborted) { return (& $fail 'stopped in the Codex sidebar') }
            if (Test-ChatCodexWriteHeld $Rollout) { $goneAt = $null }
            elseif ($null -eq $goneAt) { $goneAt = Get-Date }
            elseif (((Get-Date) - $goneAt).TotalSeconds -ge $script:ChatCodexSidebarGoneSec) { return (& $fail 'the Codex sidebar closed mid-turn - the turn did not finish') }
            & $poll
            & $pull
        }
    }
    catch { return (& $fail $_.Exception.Message) }
}

function Stop-ChatCodexSidebarRun {
    <#
    Run after a sidebar run's bridge was killed: the bridge's own argument
    list (the launch's Args) names the thread, its rollout and the queue
    item, and the item, if still queued, is deleted - so a cancelled prompt
    never runs later. A turn the sidebar already took runs on: nothing
    outside its app-server can stop it. Any other run's list is left alone.
    Deferred: DEFERRED.md "A Codex sidebar turn runs on after a cancel"
    #>
    param([string[]]$ArgList)
    $a = @($ArgList)
    $f = [array]::IndexOf($a, '-File')
    if ($f -lt 0 -or $f + 1 -ge $a.Count -or (Split-Path -Leaf $a[$f + 1]) -ne 'codex-sidebar-run.ps1') { return $false }
    $v = @{}
    foreach ($k in '-Thread', '-Rollout', '-MsgId') {
        $i = [array]::IndexOf($a, $k)
        if ($i -lt 0 -or $i + 1 -ge $a.Count) { return $false }
        $v[$k] = $a[$i + 1]
    }
    $h = Get-ChatCodexHomeOf $v['-Rollout']
    if (-not $h) { $h = $script:ChatCodexHome }
    return ((Remove-ChatCodexQueued -Thread $v['-Thread'] -MsgId $v['-MsgId'] -CodexHome $h) -ne 'unknown')
}

#endregion
