# Cyberdeck Mk.5, src/permit.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region permit: a queued run asks the phone ------------------------------------
# A queued Claude run meets a permission prompt and nobody is at the PC to
# answer it. Before this the run was told no (--permission-prompts none) and
# the job parked as needs input. With permit.on, the run gets a bridge
# instead: an MCP server claude -p starts itself (--permission-prompt-tool),
# which is this same script loaded in a hidden Windows PowerShell and running
# Start-ChatqPermitBridge. Claude hands it each prompt and waits.
#
# The bridge does no network at all. It writes what is asked into
# data/permit/<jobId>/<rid>.req.json and waits. The watcher - the one process
# that polls the reply topic and sends pushes - sees the file on its next
# tick, sends a "permission" push whose link carries the request sealed for
# the phone (a card), and hands the phone's sealed answer back in
# <rid>.ans.json. The bridge believes an allow only when it opens that answer
# itself with the phone's key and it names this very request: anything that
# can write into data/ without the key can only ever make it say no.
#
# An allow is one call, as shown, and nothing more: no "always allow", no
# changed input, no other mode.

$script:ChatqPermitMin = '2.1.259'   # --permission-prompts host|none
$script:ChatqPermitDir = Join-Path $script:ChatqData 'permit'
# a run whose bridge never came up says so here, for chatnotify, until one does
$script:ChatqPermitFailPath = Join-Path $script:ChatqPermitDir 'bridge-failed.json'
$script:ChatqPermitTool = 'mcp__chatqpermit__decide'
# A permission prompt of a chat the user runs, held by `chatqd permit-hook`
# (native/SPEC.md 5.5.9, permitlive.rs): its files, and the word that stands
# where a queued run has its job - a registry entry's permit.run too
$script:ChatqPermitLiveDir = Join-Path $script:ChatqData 'permit-live'
$script:ChatqPermitLive = 'live'
$script:ChatqPermitDefaultTools = @('Bash', 'PowerShell', 'Edit', 'Write', 'MultiEdit', 'NotebookEdit', 'WebFetch')
# the modes that prompt at all: dontAsk and bypassPermissions never do, and
# plan has no ExitPlanMode in a run to prompt for (it ends done)
$script:ChatqPermitModes = @('default', 'manual', 'acceptEdits', 'auto')
$script:ChatqPermitProtocols = @('2024-11-05', '2025-03-26', '2025-06-18', '2025-11-25')
# when this process sent each permission push, for the cap of 20 an hour
$script:ChatqPermitAsked = [System.Collections.Generic.List[datetime]]::new()
# tests only: the bridge's deadline in seconds instead of permit.waitMinutes,
# and the exe the launch names instead of Windows PowerShell
$script:ChatqPermitWaitSeconds = $null
$script:ChatqPermitExeSeam = $null
# a guarded folder's long and short forms (Get-ChatqPermitDirForms), by path
$script:ChatqPermitDirForms = @{}

function Get-ChatqPermitConfig {
    # config.json's permit block with its defaults: On (off unless true),
    # WaitMinutes (1-25, 10), Tools (the names and mcp__ patterns the phone
    # may approve), MaxPerRun (10), Chats (approvals in the user's own chats:
    # on by default, and once set for JSON true alone, since a phone's Allow
    # runs a command here), ChatsSet (it was set, on or off)
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $p = if ($Cfg.PSObject.Properties['permit'] -and $Cfg.permit) { $Cfg.permit } else { [pscustomobject]@{} }
    $has = { param($n) [bool]($p.PSObject.Properties[$n] -and $null -ne $p.$n) }
    $wait = 10
    if ((& $has 'waitMinutes') -and ($p.waitMinutes -as [int]) -ge 1) { $wait = [Math]::Min(25, [int]$p.waitMinutes) }
    $tools = @($script:ChatqPermitDefaultTools)
    if ((& $has 'tools') -and @($p.tools).Count) { $tools = @(@($p.tools) | ForEach-Object { [string]$_ } | Where-Object { $_ }) }
    $max = 10
    if ((& $has 'maxPerRun') -and ($p.maxPerRun -as [int]) -ge 1) { $max = [int]$p.maxPerRun }
    $chatsSet = & $has 'chats'
    $chats = [bool](-not $chatsSet -or ($p.chats -is [bool] -and $p.chats))
    [pscustomobject]@{ On = [bool]((& $has 'on') -and $p.on -eq $true); WaitMinutes = $wait; Tools = $tools; MaxPerRun = $max; Chats = $chats; ChatsSet = $chatsSet }
}

function Get-ChatqPermitMode {
    # the mode a run goes in, as Invoke-ChatqRun picks it
    param($Job)
    $m = [string](Get-ChatField $Job 'mode')
    if (-not $m) { $m = [string](Get-ChatField $Job 'modeAtQueue') }
    if (-not $m) { $m = 'default' }
    return $m
}

function Test-ChatqPermitReady {
    <#
    Does this run ask the phone? @{ Ok; Why }. Every one of these, or the run
    goes exactly as before (--permission-prompts none): permit.on, replies on
    with a phone paired, a phone channel that carries a link, a Claude job, a
    CLI new enough, a mode that prompts at all, and no bridge that failed on
    this job already (permitOff). Asked as the run starts and again for each
    request, since a pairing can change under a run.
    #>
    param($Cfg, $Job)
    $no = { param($w) [pscustomobject]@{ Ok = $false; Why = $w } }
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    if (-not (Get-ChatqPermitConfig $Cfg).On) { return (& $no 'permissions from the phone are off') }
    if (-not (Get-ChatqReplyConfig $Cfg).Links) { return (& $no 'no phone is paired, or replies are off') }
    if (-not (Test-ChatqLinkChannel $Cfg)) { return (& $no 'no phone channel carries a link') }
    if ([string](Get-ChatField $Job 'provider') -ne 'claude') { return (& $no 'only Claude can ask mid-run') }
    if (Get-ChatField $Job 'permitOff') { return (& $no 'the bridge failed on this job before') }
    $mode = Get-ChatqPermitMode $Job
    if ($mode -notin $script:ChatqPermitModes) { return (& $no "mode $mode never asks") }
    $exe = Find-ChatqExe 'claude'
    $v = Get-ChatqCliVersion $exe
    if (-not $v -or (Compare-ChatVersion $v $script:ChatqPermitMin) -lt 0) { return (& $no "Claude Code $(if ($v) { $v } else { '(version unknown)' }) is older than $($script:ChatqPermitMin)") }
    return [pscustomobject]@{ Ok = $true; Why = $null }
}

function Get-ChatqPermitStatusText {
    # one line for chatnotify and the setup window
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $pc = Get-ChatqPermitConfig $Cfg
    if (-not $pc.On) { return 'off - a run that needs one stops as needs input' }
    if (-not (Get-ChatqReplyConfig $Cfg).Links) { return 'on, but no phone is paired - runs deny as before' }
    $t = @($pc.Tools)
    $names = if ($t.Count -gt 3) { (@($t[0..2]) -join ', ') + ', ...' } else { $t -join ', ' }
    $s = "on - $names asked on the phone, $($pc.WaitMinutes) min to answer"
    if (Test-Path -LiteralPath $script:ChatqPermitFailPath) { $s += ' - the last run could not start the bridge, see data/logs/permit.log' }
    return $s
}

function Get-ChatqPermitDataRule {
    # chatq's data folder as a Claude Code permission rule path: an absolute
    # path is //c/Users/... there, forward slashes, the drive letter lower case
    param([string]$Path = $script:ChatqData)
    $p = ([string]$Path).Replace('\', '/').TrimEnd('/')
    if ($p -match '^([A-Za-z]):(/.*)?$') { $p = '//' + $Matches[1].ToLowerInvariant() + $Matches[2] }
    return $p + '/**'
}

# Deferred: DEFERRED.md "The Windows PowerShell path built in eight places"
function Get-ChatqPermitLaunch {
    <#
    The bridge's launch as mcp.json holds it: @{ Exe; Args; Env; Command }.
    Windows PowerShell on Windows, the PowerShell this runs in elsewhere, no
    profile, -ExecutionPolicy Bypass for that process alone. It dot-sources
    the script with CHATQ_OVERLAY set - no key bindings, no watcher started
    on load - and CHATQ_ROLE, so only the parts the bridge reaches load,
    with everything the load says sent to nothing: stdout is the
    MCP channel, and one stray line there breaks it. A failure to load lands
    in data/logs/permit.log. Env names what a stdio server may not otherwise
    be handed; from pwsh 7 the module path is Windows PowerShell's own again.
    #>
    param([string]$JobId, [string]$RunId, [string]$Path = $script:ChatqScriptPath, [int]$WaitSeconds = 0)
    $q = { param($s) "'" + [System.Management.Automation.Language.CodeGeneration]::EscapeSingleQuotedStringContent([string]$s) + "'" }
    $win = [bool]$script:ChatqIsWindows
    $root = if ($env:SystemRoot) { $env:SystemRoot } else { 'C:\Windows' }
    # the hooks' decision says native (native/SPEC.md 5.5.3, 5.5.4) and no seam
    # names another exe: chatqd permit, with the profile variables and not
    # PSModulePath, which only PowerShell's module load needed
    if (-not $script:ChatqPermitExeSeam) {
        $eng = Get-ChatqHookEngine
        if ($eng.Engine -eq 'native') {
            $argv = @('permit', '--root', [string]$script:ChatRoot, '--job', $JobId, '--run', $RunId)
            if ($WaitSeconds -gt 0) { $argv += @('--wait', [string]$WaitSeconds) }
            $envs = [ordered]@{ SystemRoot = $root }
            foreach ($n in 'USERPROFILE', 'APPDATA', 'LOCALAPPDATA') { $v = [Environment]::GetEnvironmentVariable($n); if ($v) { $envs[$n] = $v } }
            return [pscustomobject]@{ Exe = $eng.Exe; Args = $argv; Env = $envs; Command = '' }
        }
    }
    $exe = if ($script:ChatqPermitExeSeam) { [string]$script:ChatqPermitExeSeam }
    elseif ($win) { Join-Path $root 'System32\WindowsPowerShell\v1.0\powershell.exe' }
    else { (Get-Process -Id $PID).Path }
    $log = Join-Path $script:ChatqLogDir 'permit.log'
    $wait = if ($WaitSeconds -gt 0) { " -WaitSeconds $WaitSeconds" } else { '' }
    $cmd = "`$ProgressPreference = 'SilentlyContinue'; `$env:CHATQ_OVERLAY = '1'; `$env:CHATQ_ROLE = 'permit'; " +
    "try { . $(& $q $Path) *> `$null } catch { try { [void][IO.Directory]::CreateDirectory($(& $q $script:ChatqLogDir)); " +
    "[IO.File]::AppendAllText($(& $q $log), (Get-Date).ToString('o') + '  bridge: the script did not load: ' + `$_.Exception.Message + [char]10) } catch {}; exit 1 }; " +
    "Remove-Item -LiteralPath 'env:PSExecutionPolicyPreference', 'env:CHATQ_OVERLAY' -EA SilentlyContinue; " +
    "exit (Start-ChatqPermitBridge -JobId $(& $q $JobId) -RunId $(& $q $RunId)$wait)"
    $enc = [Convert]::ToBase64String([System.Text.Encoding]::Unicode.GetBytes($cmd))
    $argv = @('-NoLogo', '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-OutputFormat', 'Text', '-EncodedCommand', $enc)
    $envs = [ordered]@{}
    if ($win) {
        $envs['SystemRoot'] = $root
        foreach ($n in 'USERPROFILE', 'APPDATA', 'LOCALAPPDATA') { $v = [Environment]::GetEnvironmentVariable($n); if ($v) { $envs[$n] = $v } }
        $docs = [Environment]::GetFolderPath('MyDocuments')
        $pf = if ($env:ProgramFiles) { $env:ProgramFiles } else { 'C:\Program Files' }
        $mods = @((Join-Path $docs 'WindowsPowerShell\Modules'), (Join-Path $pf 'WindowsPowerShell\Modules'), (Join-Path $root 'System32\WindowsPowerShell\v1.0\Modules'))
        $envs['PSModulePath'] = $mods -join ';'
    }
    return [pscustomobject]@{ Exe = $exe; Args = $argv; Env = $envs; Command = $cmd }
}

function New-ChatqPermitRun {
    <#
    Ready a run to ask the phone: a run id kept on the job (a late answer
    from an earlier run is told that run is over), and data/permit/<jobId>/
    made afresh with mcp.json - the bridge - and settings.json, the run's own
    rules merged over the user's: AskUserQuestion denied, as none denied it
    (nobody answers questions mid-run), and no edit of chatq's data/ without
    a prompt. Returns what Invoke-ChatqRun and the watcher's tick need -
    Settings, those rules as written, for a run that adds to them to save
    whole again rather than read the file back.
    #>
    param($Job, $Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $pc = Get-ChatqPermitConfig $Cfg
    $runId = New-ChatqRandomName 10
    Set-ChatqProp $Job 'runId' $runId
    Set-ChatqProp $Job 'permitWaiting' $null
    Save-ChatqJob $Job
    $dir = Join-Path $script:ChatqPermitDir ([string]$Job.id)
    if (Test-Path -LiteralPath $dir) { Remove-Item -LiteralPath $dir -Recurse -Force -EA SilentlyContinue }
    New-ChatqDir $dir
    $wait = if ($script:ChatqPermitWaitSeconds) { [int]$script:ChatqPermitWaitSeconds } else { 0 }
    $l = Get-ChatqPermitLaunch -JobId ([string]$Job.id) -RunId $runId -WaitSeconds $wait
    $mcp = [ordered]@{ mcpServers = [ordered]@{ chatqpermit = [ordered]@{ type = 'stdio'; command = $l.Exe; args = @($l.Args); env = $l.Env } } }
    $mcpPath = Join-Path $dir 'mcp.json'
    Save-ChatqJson $mcpPath $mcp
    $rule = Get-ChatqPermitDataRule
    $set = [ordered]@{ permissions = [ordered]@{ deny = @('AskUserQuestion', "Edit($rule)", "Write($rule)", "NotebookEdit($rule)") } }
    $setPath = Join-Path $dir 'settings.json'
    Save-ChatqJson $setPath $set
    Write-ChatqWatchLog "#$($Job.seq) asks the phone for permissions (run $runId, $($pc.WaitMinutes) min each)"
    [pscustomobject]@{
        JobId = [string]$Job.id; RunId = $runId; Dir = $dir; McpPath = $mcpPath; SettingsPath = $setPath; Settings = $set
        WaitMinutes = $pc.WaitMinutes; TimeoutMs = ($pc.WaitMinutes + 3) * 60000
        St = $null; Seen = @{}; Open = @{}; Launch = $l
    }
}

#endregion

#region permit: the bridge, a stdio MCP server -----------------------------------

function Write-ChatqPermitLog {
    # data/logs/permit.log, rolled at 1 MB: the bridge's side of every request
    param([string]$Text)
    try {
        Add-ChatqLogLine 'permit.log' "[$(Get-ChatqRunnerPid)] $($Text -replace '[\r\n]+', ' ')"
    }
    catch {}
}

function Get-ChatqJsonStringEnd {
    # the index just past the closing quote of the JSON string that opens at
    # $At, or -1: every quote is looked at, and one with an odd run of
    # backslashes before it is inside the string
    param([string]$Json, [int]$At)
    $j = $At + 1
    while ($true) {
        $k = $Json.IndexOf('"', $j)
        if ($k -lt 0) { return -1 }
        $b = 0
        $x = $k - 1
        while ($x -gt $At -and $Json[$x] -eq '\') { $b++; $x-- }
        if (($b % 2) -eq 0) { return $k + 1 }
        $j = $k + 1
    }
}

function Skip-ChatqJsonValue {
    # the index just past the JSON value that starts at $At, or -1. Jumps
    # from one quote or bracket to the next, so a request holding a large
    # file's contents is read in a few steps, not character by character.
    param([string]$Json, [int]$At)
    if ($At -ge $Json.Length) { return -1 }
    $c = $Json[$At]
    if ($c -eq '"') { return (Get-ChatqJsonStringEnd $Json $At) }
    if ($c -eq '{' -or $c -eq '[') {
        $depth = 0
        $j = $At
        $stops = [char[]]@('"', '{', '}', '[', ']')
        while ($true) {
            $k = $Json.IndexOfAny($stops, $j)
            if ($k -lt 0) { return -1 }
            $ch = $Json[$k]
            if ($ch -eq '"') { $e = Get-ChatqJsonStringEnd $Json $k; if ($e -lt 0) { return -1 }; $j = $e; continue }
            if ($ch -eq '{' -or $ch -eq '[') { $depth++ }
            else { $depth--; if ($depth -eq 0) { return $k + 1 } }
            $j = $k + 1
        }
    }
    $k = $Json.IndexOfAny([char[]]@(',', '}', ']', ' ', "`t", "`r", "`n"), $At)
    if ($k -lt 0) { return $Json.Length }
    return $k
}

function Get-ChatqJsonRaw {
    <#
    The raw JSON text of one member, found by its dotted path -
    'params.arguments.input' - exactly as it came, or $null when it is not
    there. String-aware: braces and quotes inside strings, \" and Hangul are
    passed over as text. The bridge keeps a tool's input this way and never
    re-serializes it: pwsh 7's ConvertFrom-Json turns ISO dates into
    [datetime], and 5.1 writes < > & ' back as escapes.
    #>
    param([string]$Json, [string]$Path)
    if (-not $Json) { return $null }
    $ws = { param($i) while ($i -lt $Json.Length -and [char]::IsWhiteSpace($Json[$i])) { $i++ }; $i }
    $start = & $ws 0
    $end = -1
    foreach ($seg in ($Path -split '\.')) {
        $i = & $ws $start
        if ($i -ge $Json.Length -or $Json[$i] -ne '{') { return $null }
        $i++
        $hit = $false
        while ($true) {
            $i = & $ws $i
            if ($i -ge $Json.Length -or $Json[$i] -ne '"') { return $null }
            $ke = Get-ChatqJsonStringEnd $Json $i
            if ($ke -lt 0) { return $null }
            $key = $Json.Substring($i + 1, $ke - $i - 2)
            $i = & $ws $ke
            if ($i -ge $Json.Length -or $Json[$i] -ne ':') { return $null }
            $i = & $ws ($i + 1)
            $ve = Skip-ChatqJsonValue $Json $i
            if ($ve -lt 0) { return $null }
            if ($key -ceq $seg) { $start = $i; $end = $ve; $hit = $true; break }
            $i = & $ws $ve
            if ($i -lt $Json.Length -and $Json[$i] -eq ',') { $i++; continue }
            return $null
        }
        if (-not $hit) { return $null }
    }
    if ($end -lt 0) { return $null }
    return $Json.Substring($start, $end - $start)
}

function Get-ChatqPermitDigest {
    # what binds an answer to one request: b64url of the first 16 bytes of
    # SHA-256 over the request id, the tool and its input as Claude sent it
    param([string]$Rid, [string]$Tool, [string]$InputRaw)
    $u = New-Object System.Text.UTF8Encoding $false
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try { $h = $sha.ComputeHash($u.GetBytes("chatq-permit`n$Rid`n$Tool`n$InputRaw")) } finally { $sha.Dispose() }
    return (ConvertTo-ChatqB64Url ([byte[]]$h[0..15]))
}

function ConvertTo-ChatqMcpJson {
    # one JSON value on one line, as the MCP stdio framing wants it
    param($Value)
    if ($Value -is [string]) { return ($Value | ConvertTo-Json -Compress) }
    return ($Value | ConvertTo-Json -Compress -Depth 8)
}

function New-ChatqMcpResult {
    # a JSON-RPC result for the id as it came (a number or a string, raw)
    param([string]$IdRaw, [string]$ResultJson)
    return '{"jsonrpc":"2.0","id":' + $IdRaw + ',"result":' + $ResultJson + '}'
}

function New-ChatqMcpError {
    param([string]$IdRaw, [int]$Code, [string]$Message)
    return '{"jsonrpc":"2.0","id":' + $IdRaw + ',"error":{"code":' + $Code + ',"message":' + (ConvertTo-ChatqMcpJson $Message) + '}}'
}

function New-ChatqPermitVerdict {
    # the tool's answer to Claude: one text block holding the verdict's JSON.
    # An allow names no updatedInput - the call runs as Claude asked for it
    # (2.1.207 and later) - and never updatedPermissions.
    param([string]$IdRaw, [switch]$Allow, [string]$Message)
    $v = if ($Allow) { '{"behavior":"allow"}' } else { ([ordered]@{ behavior = 'deny'; message = $Message } | ConvertTo-Json -Compress) }
    return (New-ChatqMcpResult $IdRaw ('{"content":[{"type":"text","text":' + (ConvertTo-ChatqMcpJson $v) + '}]}'))
}

function New-ChatqPermitBridgeState {
    # everything the bridge holds for the life of one run, in memory
    param([string]$JobId, [string]$RunId, [int]$WaitSeconds = 0, $Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $pc = Get-ChatqPermitConfig $Cfg
    @{
        JobId = $JobId; RunId = $RunId; Dir = (Join-Path $script:ChatqPermitDir $JobId)
        WaitSeconds = $(if ($WaitSeconds -gt 0) { $WaitSeconds } else { $pc.WaitMinutes * 60 }); Tools = @($pc.Tools); MaxPerRun = $pc.MaxPerRun
        DeviceKey = $null; Pending = [ordered]@{}; ById = @{}; Asked = 0; Missed = $false; Nonces = @{}; Aids = @{}; Out = $null; Sent = [System.Collections.Generic.List[string]]::new()
    }
}

function Write-ChatqMcpMessage {
    # one message, one line, UTF-8 on the raw stream and flushed at once -
    # never through Write-Output or the console's code page
    param($State, [string]$Text)
    if ($null -eq $State.Out) { $State.Sent.Add($Text); return }
    $b = (New-Object System.Text.UTF8Encoding $false).GetBytes($Text + "`n")
    $State.Out.Write($b, 0, $b.Length)
    $State.Out.Flush()
}

function Read-ChatqMcpLine {
    # the next line from claude, waiting 250 ms at most: $null while none
    # has come, [DBNull] once stdin is closed. The read left pending is
    # picked up on the next call, so a ping is answered while a call waits.
    param($State)
    if (-not $State.Task) { $State.Task = $State.Reader.ReadLineAsync() }
    if (-not $State.Task.Wait(250)) { return $null }
    $line = $State.Task.Result
    $State.Task = $null
    if ($null -eq $line) { return [DBNull]::Value }
    # A byte-order mark in front of the first line: a parent on .NET
    # Framework whose console input is UTF-8 writes one into a child's
    # redirected stdin before anything else. claude never does, but
    # initialize would go unanswered behind it - it did on CI.
    return $line.TrimStart([char]0xFEFF)
}

function Invoke-ChatqMcpRequest {
    <#
    One line from claude, answered: the reply's text, or $null for a
    notification or a call left waiting on the phone. initialize, ping,
    tools/list, tools/call (decide), notifications/cancelled; anything else
    with an id is "Method not found".
    #>
    param([string]$Line, $State)
    $m = try { $Line | ConvertFrom-Json } catch { $null }
    if (-not $m) { Write-ChatqPermitLog 'bridge: a line that is not JSON - ignored'; return $null }
    $method = [string](Get-ChatField $m 'method')
    $idRaw = Get-ChatqJsonRaw $Line 'id'
    if ($method -like 'notifications/*') {
        if ($method -eq 'notifications/cancelled') {
            $rq = Get-ChatqJsonRaw $Line 'params.requestId'
            $rid = if ($rq) { $State.ById[$rq] } else { $null }
            if ($rid -and $State.Pending.Contains($rid)) {
                $State.Pending.Remove($rid)
                $State.ById.Remove($rq)
                Update-ChatqPermitRequestFile $State $rid @{ withdrawn = $true }
                Write-ChatqPermitLog "bridge: $rid withdrawn by claude"
            }
        }
        return $null
    }
    if (-not $idRaw) { return $null }
    switch -Exact ($method) {
        'initialize' {
            $asked = [string](Get-ChatField (Get-ChatField $m 'params') 'protocolVersion')
            $pv = if ($asked -in $script:ChatqPermitProtocols) { $asked } else { '2025-06-18' }
            $r = [ordered]@{ protocolVersion = $pv; capabilities = [ordered]@{ tools = @{} }; serverInfo = [ordered]@{ name = 'chatqpermit'; version = [string]$script:ChatVersion } }
            return (New-ChatqMcpResult $idRaw ($r | ConvertTo-Json -Compress -Depth 5))
        }
        'ping' { return (New-ChatqMcpResult $idRaw '{}') }
        'tools/list' {
            $tool = [ordered]@{
                name = 'decide'
                description = "chatq's own: routes this run's permission prompts to the user's phone. Never call it yourself."
                inputSchema = [ordered]@{
                    type = 'object'
                    properties = [ordered]@{ tool_name = @{ type = 'string' }; input = @{ type = 'object' }; tool_use_id = @{ type = 'string' } }
                    required = @('tool_name', 'input')
                }
            }
            return (New-ChatqMcpResult $idRaw ('{"tools":[' + ($tool | ConvertTo-Json -Compress -Depth 6) + ']}'))
        }
        'tools/call' {
            $name = [string](Get-ChatField (Get-ChatField $m 'params') 'name')
            if ($name -ne 'decide') { return (New-ChatqMcpError $idRaw -32602 "no tool $name") }
            try { return (Invoke-ChatqPermitCall $State $Line $m $idRaw) }
            catch {
                Write-ChatqPermitLog "bridge: the call failed - $($_.Exception.Message)"
                return (New-ChatqPermitVerdict $idRaw -Message "chatq's permission bridge failed - denied")
            }
        }
        default { return (New-ChatqMcpError $idRaw -32601 'Method not found') }
    }
}

function Get-ChatqPermitPathForms {
    # Each way a tool could read $Path, all of them checked: as written,
    # and on Windows Git Bash's /c/Users/... (Cygwin's /cygdrive/c/..., WSL's
    # /mnt/c/...) as c:\Users\..., and ~ as the home folder
    param([string]$Path)
    $p = ([string]$Path).Trim().Trim('"', "'")
    if (-not $p) { return @() }
    $out = @($p)
    if (-not $script:ChatqIsWindows) { return $out }
    $s = $p.Replace('\', '/')
    if ($s -match '^/(?:cygdrive/|mnt/)?([A-Za-z])(/.*)?$') { $out += ($Matches[1] + ':' + $(if ($Matches[2]) { $Matches[2] } else { '/' })) }
    if ($s -match '^~(/.*)?$') { $out += ([string]$HOME + [string]$Matches[1]) }
    return $out
}

# Deferred: DEFERRED.md "chatq's data folder named in a command, every way"
function ConvertTo-ChatqPermitPath {
    <#
    A path as the file system would open it, for comparing, lower case: on
    Windows backslashes, a \\?\ or \\.\ prefix off, \\localhost\c$\ (or
    this machine's name) as c:\, an NTFS stream (::$DATA, :name) and each
    part's trailing dots and spaces off - Windows drops those itself - then
    made full against where claude runs, which also expands 8.3 short
    names where the path, or a folder above it, is there. A path on
    another machine is only tidied, never looked at. $null when it cannot
    be made full.
    #>
    param([string]$Path)
    $p = ([string]$Path).Trim()
    if (-not $p) { return $null }
    if (-not $script:ChatqIsWindows) {
        try { return [System.IO.Path]::GetFullPath($p).Replace('/', '\').TrimEnd('\').ToLowerInvariant() } catch { return $null }
    }
    $p = $p.Replace('/', '\')
    if ($p -match '^\\\\[?.]\\UNC\\(.*)$') { $p = '\\' + $Matches[1] }
    elseif ($p -match '^\\\\[?.]\\(.*)$') { $p = $Matches[1] }
    $me = [regex]::Escape([string][Environment]::MachineName)
    if ($p -match ('^\\\\(?:localhost|127\.0\.0\.1|' + $me + ')\\([A-Za-z])\$(\\.*)?$')) { $p = $Matches[1] + ':' + $(if ($Matches[2]) { $Matches[2] } else { '\' }) }
    # the stream: everything from a colon past the drive's
    $i = $p.IndexOf(':', $(if ($p -match '^[A-Za-z]:') { 2 } else { 0 }))
    if ($i -ge 0) { $p = $p.Substring(0, $i) }
    $p = (@($p -split '\\') | ForEach-Object { if ($_ -eq '.' -or $_ -eq '..') { $_ } else { $_.TrimEnd('.', ' ') } }) -join '\'
    if (-not $p) { return $null }
    if (Test-ChatOverlayNetworkPath $p) { return $p.TrimEnd('\').ToLowerInvariant() }
    try { $full = [System.IO.Path]::GetFullPath($p) } catch { return $null }
    return $full.TrimEnd('\').ToLowerInvariant()
}

function Get-ChatqPermitDirForms {
    # a guarded folder in each form a canonical path can take: long, and
    # 8.3 short where its volume keeps short names. Asked once per folder.
    param([string]$Dir)
    $hit = $script:ChatqPermitDirForms[$Dir]
    if ($hit) { return $hit }
    $forms = [System.Collections.Generic.List[string]]::new()
    $long = ConvertTo-ChatqPermitPath $Dir
    if ($long) { $forms.Add($long) }
    else { $forms.Add(([string]$Dir).Replace('/', '\').TrimEnd('\').ToLowerInvariant()) }
    if ($script:ChatqIsWindows -and (Test-Path -LiteralPath $Dir -PathType Container)) {
        try {
            $short = ([string](New-Object -ComObject Scripting.FileSystemObject).GetFolder($Dir).ShortPath).TrimEnd('\').ToLowerInvariant()
            if ($short -and -not $forms.Contains($short)) { $forms.Add($short) }
        }
        catch {}
    }
    $out = $forms.ToArray()
    $script:ChatqPermitDirForms[$Dir] = $out
    return $out
}

function Test-ChatqPermitUnder {
    <#
    Is this path in the folder $Dir, or the folder itself: any case, either
    slash, relative to where claude runs, in every form a tool could read
    it (Get-ChatqPermitPathForms), made canonical (ConvertTo-ChatqPermitPath)
    and held against the folder's long and short forms. Fails closed: a
    path that cannot be made full counts as in it - unless -Lenient, for a
    word picked out of a command, which may be no path at all.
    #>
    param([string]$Path, [string]$Dir, [switch]$Lenient)
    if (-not $Path) { return $false }
    $ds = @(Get-ChatqPermitDirForms $Dir)
    foreach ($form in @(Get-ChatqPermitPathForms $Path)) {
        $f = ConvertTo-ChatqPermitPath $form
        if ($null -eq $f) { if ($Lenient) { continue } else { return $true } }
        foreach ($d in $ds) { if ($f -eq $d -or $f.StartsWith($d + '\')) { return $true } }
    }
    return $false
}

# Deferred: DEFERRED.md "chatq's data folder named in a command, every way"
function Test-ChatqPermitCommandDir {
    <#
    Does a command name the folder $Dir? Best effort - a command can reach
    a folder without naming it - but in every form a shell takes: the
    folder long and 8.3 short, either slash; Git Bash's /c/... (and
    /cygdrive/c/..., /mnt/c/..., which hold it); under the home folder as
    ~, $HOME, ${HOME}, $env:USERPROFILE, %USERPROFILE%; and each word that
    looks like a path, made canonical as an edit's is - which catches a
    relative data\ run from chatq's own folder. Run inside $Dir, any
    command does.
    #>
    param([string]$Command, [string]$Dir)
    if (-not $Command) { return $false }
    $c = $Command.Replace('/', '\').ToLowerInvariant()
    $forms = @(Get-ChatqPermitDirForms $Dir)
    $needles = [System.Collections.Generic.List[string]]::new()
    $h = ([string]$HOME).Replace('/', '\').TrimEnd('\').ToLowerInvariant()
    foreach ($d in $forms) {
        $needles.Add($d)
        if ($d -match '^([a-z]):(\\.*)$') { $needles.Add('\' + $Matches[1] + $Matches[2]) }
        if ($h -and $d.StartsWith($h + '\')) {
            $rest = $d.Substring($h.Length)
            foreach ($hv in '~', '$home', '${home}', '$env:userprofile', '${env:userprofile}', '%userprofile%', '$userprofile', '${userprofile}') { $needles.Add($hv + $rest) }
        }
    }
    foreach ($n in $needles) { if ($c.Contains($n)) { return $true } }
    try { if (Test-ChatqPermitUnder ([Environment]::CurrentDirectory) $Dir -Lenient) { return $true } } catch {}
    $words = @([regex]::Split($Command, '[\s''"`|;&<>()=,]+') | Where-Object { $_ -and ($_.Contains('\') -or $_.Contains('/') -or $_.StartsWith('~')) } | Select-Object -First 200)
    foreach ($w in $words) { if (Test-ChatqPermitUnder $w $Dir -Lenient) { return $true } }
    return $false
}

function Get-ChatqPermitRule {
    <#
    What the phone is never asked: $null (ask it) or the deny message. A
    question, the plan, a tool not in permit.tools, an edit of chatq's own
    data/ or of a Claude settings or MCP file, a command naming chatq's
    data/ folder (best effort: a command can reach a folder without naming
    it), and past the caps - permit.maxPerRun this run, 3 waiting at once,
    or anything after one request went unanswered.
    #>
    param([string]$Tool, $ToolInput, $State)
    $never = { param($w) "chatq never lets the phone approve $w. Do not retry it; finish what you can without it and say what is left." }
    $busy = { param($w) "Nobody can approve this right now: $w. Do not retry it; finish what you can without it and say what is left." }
    if ($Tool -eq 'AskUserQuestion') { return 'Nobody can answer questions during this run. Make the most reasonable choice, say which, and go on.' }
    if ($Tool -eq 'ExitPlanMode') { return 'The plan waits for approval in VS Code.' }
    $listed = $false
    foreach ($t in @($State.Tools)) { if ($Tool -like $t) { $listed = $true; break } }
    if (-not $listed) { return (& $never $Tool) }
    $data = $script:ChatqData
    if ($Tool -in 'Edit', 'Write', 'MultiEdit', 'NotebookEdit') {
        $p = [string](Get-ChatField $ToolInput 'file_path')
        if (-not $p) { $p = [string](Get-ChatField $ToolInput 'notebook_path') }
        if (Test-ChatqPermitUnder $p $data) { return (& $never "an edit of chatq's own files") }
        # as written, and canonical: a stream (::$DATA), trailing dots, a
        # Git Bash /c/ path or a short name reach the same file
        $ns = @($p.Replace('/', '\').ToLowerInvariant()) + @(Get-ChatqPermitPathForms $p | ForEach-Object { ConvertTo-ChatqPermitPath $_ } | Where-Object { $_ })
        foreach ($n in $ns) {
            foreach ($end in '\.claude\settings.json', '\.claude\settings.local.json', '\.claude.json', '\.mcp.json') {
                if ($n.EndsWith($end) -or $n -eq $end.TrimStart('\')) { return (& $never 'an edit of a Claude settings or MCP file') }
            }
        }
    }
    if ($Tool -in 'Bash', 'PowerShell') {
        if (Test-ChatqPermitCommandDir ([string](Get-ChatField $ToolInput 'command')) $data) { return (& $never "a command that names chatq's data folder") }
    }
    if ($State.Missed) { return (& $busy 'an earlier request in this run went unanswered') }
    if ($State.Asked -ge $State.MaxPerRun) { return (& $busy "$($State.MaxPerRun) calls were asked about in this run already") }
    if ($State.Pending.Count -ge 3) { return (& $busy '3 requests are waiting already') }
    return $null
}

function Update-ChatqPermitRequestFile {
    # a few fields added to <rid>.req.json - withdrawn, timedOut, answer
    param($State, [string]$Rid, [hashtable]$Fields)
    try {
        $p = Join-Path $State.Dir "$Rid.req.json"
        $o = Read-ChatqJson $p
        if (-not $o) { return }
        foreach ($k in $Fields.Keys) { Set-ChatqProp $o $k $Fields[$k] }
        Save-ChatqJson $p $o
    }
    catch {}
}

function Invoke-ChatqPermitCall {
    # one tools/call for decide: denied at once by rule, or written as
    # <rid>.req.json and left waiting ($null)
    param($State, [string]$Line, $Msg, [string]$IdRaw)
    $args0 = Get-ChatField (Get-ChatField $Msg 'params') 'arguments'
    $tool = Get-ChatField $args0 'tool_name'
    $inObj = Get-ChatField $args0 'input'
    $raw = Get-ChatqJsonRaw $Line 'params.arguments.input'
    if (-not ($tool -is [string]) -or $tool.Length -lt 1 -or $tool.Length -gt 100 -or $null -eq $inObj -or -not $raw -or -not $raw.StartsWith('{')) {
        Write-ChatqPermitLog 'bridge: a request it could not read - denied'
        return (New-ChatqPermitVerdict $IdRaw -Message 'chatq could not read the request - denied.')
    }
    $rule = Get-ChatqPermitRule $tool $inObj $State
    if ($rule) {
        Write-ChatqPermitLog "bridge: $tool denied by rule - $rule"
        return (New-ChatqPermitVerdict $IdRaw -Message $rule)
    }
    $rid = New-ChatqRandomName 10
    $now = (Get-Date).ToUniversalTime()
    $until = $now.AddSeconds($State.WaitSeconds)
    $tuid = [string](Get-ChatField $args0 'tool_use_id')
    $digest = Get-ChatqPermitDigest $rid $tool $raw
    $req = [ordered]@{
        v = 1; rid = $rid; run = $State.RunId; tool = $tool; inputRaw = $raw; toolUseId = $tuid
        at = $now.ToString('o'); until = $until.ToString('o'); digest = $digest
    }
    if ($State.DeviceKey) { $req['deviceKey'] = $true }
    New-ChatqDir $State.Dir
    Save-ChatqJson (Join-Path $State.Dir "$rid.req.json") $req
    $State.Asked++
    $State.Pending[$rid] = @{
        Rid = $rid; Id = $IdRaw; Tool = $tool; InputRaw = $raw; Digest = $digest; At = $now; Until = $until; ToolUseId = $tuid
        Aid = $null; SentSeen = $false; AnsStamp = $null
    }
    $State.ById[$IdRaw] = $rid
    Write-ChatqPermitLog "bridge: $rid $tool asked ($tuid), until $($until.ToLocalTime().ToString('HH:mm:ss'))"
    return $null
}

# The answer may be the phone's or this PC's console's, sealed with the same
# key.
function Test-ChatqPermitAnswer {
    <#
    The phone's answer, as the watcher wrote it: the message the phone
    posted, opened here with the phone's key as it is now. @{ Verdict; Note;
    Why }: allow and refuse only when it verifies - the act, the aid the
    watcher sent the request under, this request's own digest, a time
    between the ask and the deadline (a minute's slack each side), and a
    nonce and aid not taken before in this run. A refuse that does not
    verify still refuses, with no note: a forged file can only ever deny.
    Anything else is 'wait', and the deadline decides.
    #>
    param($Req, $Ans, [byte[]]$Master, $State)
    $r = [pscustomobject]@{ Verdict = 'wait'; Note = $null; Why = $null }
    $claims = [string](Get-ChatField $Ans 'act')
    $fail = {
        param($w)
        $r.Why = $w
        if ($claims -eq 'refuse') { $r.Verdict = 'refuse-unverified' }
        return $r
    }
    $v = Unprotect-ChatqReplyMessage ([string](Get-ChatField $Ans 'raw')) $Master
    if (-not $v.Ok) { return (& $fail "not sealed by the phone ($($v.Stage): $($v.Error))") }
    $pl = $v.Payload
    $act = [string]$pl.act
    if ($act -notin 'permit', 'refuse') { return (& $fail "act $act") }
    $claims = $act
    if (-not $Req.Aid -or $v.Aid -cne $Req.Aid) { return (& $fail 'another alert''s answer') }
    # an allow names the request as the card showed it; a refuse needs not
    if ($act -eq 'permit' -and [string]$pl.h -cne $Req.Digest) { return (& $fail 'another request''s digest') }
    $ts = $pl.ts -as [double]
    $lo = [DateTimeOffset]::new($Req.At).ToUnixTimeMilliseconds() - 60000
    $hi = [DateTimeOffset]::new($Req.Until).ToUnixTimeMilliseconds() + 60000
    if ($null -eq $ts -or $ts -lt $lo -or $ts -gt $hi) { return (& $fail 'sent outside the request''s time') }
    $nonce = [string]$pl.nonce
    if (-not $nonce -or $State.Nonces.ContainsKey($nonce)) { return (& $fail 'a nonce used before') }
    if ($State.Aids.ContainsKey($v.Aid)) { return (& $fail 'an alert answered before') }
    $State.Nonces[$nonce] = $true
    $State.Aids[$v.Aid] = $true
    if ($act -eq 'permit') { $r.Verdict = 'allow'; return $r }
    $note = (([string]$pl.text) -replace '[\p{Cc}\p{Cf}]', ' ').Trim()
    $note = Limit-ChatqText $note 500
    $r.Verdict = 'refuse'
    $r.Note = $(if ($note) { $note } else { $null })
    return $r
}

function Update-ChatqPermitPending {
    # Each request still waiting: the watcher's word on it (sent, or
    # declined), the phone's answer, and the deadline - answered here, in
    # whatever order they settle.
    param($State)
    $now = (Get-Date).ToUniversalTime()
    foreach ($rid in @($State.Pending.Keys)) {
        $p = $State.Pending[$rid]
        $say = $null
        $allow = $false
        $mark = $null
        try {
            $sentPath = Join-Path $State.Dir "$rid.sent.json"
            if (-not $p.SentSeen -and (Test-Path -LiteralPath $sentPath)) {
                $s = Read-ChatqJson $sentPath
                if ($s) {
                    $p.SentSeen = $true
                    $dec = [string](Get-ChatField $s 'declined')
                    if ($dec) {
                        $say = "Nobody can approve this right now: $dec. Do not retry it; finish what you can without it and say what is left."
                        $mark = 'declined'
                    }
                    else { $p.Aid = [string](Get-ChatField $s 'aid') }
                }
            }
            # an answer is read only once the alert it answers is known: one
            # seen a step before its .sent.json would fail on the aid, and a
            # sealed permit would then sit unread until its file changed
            $ansPath = Join-Path $State.Dir "$rid.ans.json"
            if (-not $say -and $p.SentSeen -and (Test-Path -LiteralPath $ansPath)) {
                $stamp = [System.IO.File]::GetLastWriteTimeUtc($ansPath).Ticks
                if ($stamp -ne $p.AnsStamp) {
                    $p.AnsStamp = $stamp
                    $a = Read-ChatqJson $ansPath
                    if ($a) {
                        # the device's key only while it is the one read at the start
                        $dev = Get-ChatqDeviceAnswerKey
                        if (-not (Test-ChatqSameBytes $dev $State.DeviceKey)) { $dev = $null }
                        $master = Select-ChatqAnswerKey $a (Get-ChatqReplyConfig).Master $dev
                        $t = Test-ChatqPermitAnswer $p $a $master $State
                        switch ($t.Verdict) {
                            'allow' { $allow = $true; $mark = 'allowed' }
                            'refuse' {
                                $say = 'The user denied this. Do not retry it.'
                                if ($t.Note) { $say += ' Their note: "' + $t.Note + '"' }
                                $mark = 'refused'
                            }
                            'refuse-unverified' { $say = 'The user denied this. Do not retry it.'; $mark = 'refused' }
                            default { Write-ChatqPermitLog "bridge: $rid an answer that does not hold - $($t.Why); still waiting" }
                        }
                    }
                }
            }
            if (-not $allow -and -not $say -and $now -gt $p.Until) {
                $mins = [Math]::Max(1, [int][Math]::Round($State.WaitSeconds / 60))
                $say = "Nobody approved this within $mins minute$(if ($mins -ne 1) { 's' }), so it was denied. Do not retry it; finish what you can without it and say what is left."
                $mark = 'timeout'
                $State.Missed = $true
            }
        }
        catch {
            Write-ChatqPermitLog "bridge: $rid - $($_.Exception.Message)"
            $say = "chatq's permission bridge failed - denied"
            $mark = 'failed'
        }
        if (-not $allow -and -not $say) { continue }
        $State.Pending.Remove($rid)
        $State.ById.Remove($p.Id)
        Write-ChatqMcpMessage $State $(if ($allow) { New-ChatqPermitVerdict $p.Id -Allow } else { New-ChatqPermitVerdict $p.Id -Message $say })
        $fields = @{ answer = $mark }
        if ($mark -eq 'timeout') { $fields['timedOut'] = $true }
        Update-ChatqPermitRequestFile $State $rid $fields
        Write-ChatqPermitLog "bridge: $rid $($p.Tool) $mark"
    }
}

function Start-ChatqPermitBridge {
    <#
    The bridge itself: claude's stdio MCP server for one run, started by
    claude from mcp.json. Reads JSON-RPC lines on stdin in 250 ms steps,
    looks at every waiting request between them, and exits 0 when stdin
    closes (claude done or gone). Its answers are the only thing on stdout.
    -WaitSeconds is the tests' short deadline.
    #>
    param([string]$JobId, [string]$RunId, [int]$WaitSeconds = 0)
    Set-StrictMode -Off
    $t0 = Get-Date
    $State = New-ChatqPermitBridgeState -JobId $JobId -RunId $RunId -WaitSeconds $WaitSeconds
    $u = New-Object System.Text.UTF8Encoding $false
    $State.Out = [Console]::OpenStandardOutput()
    # and nothing else reaches it: a stray Write-Host from anything this
    # calls would land between two messages and break claude's reading
    try { [Console]::SetOut([System.IO.TextWriter]::Null) } catch {}
    $State.Reader = New-Object System.IO.StreamReader([Console]::OpenStandardInput(), $u, $false)
    $State.Task = $null
    Write-ChatqPermitLog ("bridge: up for job $JobId run $RunId in $([int]((Get-Date) - $t0).TotalMilliseconds) ms since the call - " +
        "PowerShell $($PSVersionTable.PSVersion) $($PSVersionTable.PSEdition), SystemRoot $(if ($env:SystemRoot) { 'set' } else { 'missing' }), wait $($State.WaitSeconds) s")
    while ($true) {
        $line = $null
        try { $line = Read-ChatqMcpLine $State }
        catch { Write-ChatqPermitLog "bridge: stdin failed - $($_.Exception.Message)"; break }
        if ($line -is [System.DBNull]) { break }
        if ($line -and $line.Trim()) {
            try {
                $reply = Invoke-ChatqMcpRequest $line $State
                if ($reply) { Write-ChatqMcpMessage $State $reply }
            }
            catch { Write-ChatqPermitLog "bridge: $($_.Exception.Message)" }
            # once initialize is answered: the phone's key opened once, which
            # loads what DPAPI needs, so the first answer is not seconds late
            if (-not $State.Warm) {
                $State.Warm = $true
                try { $null = Get-ChatqReplyConfig; $State.DeviceKey = Get-ChatqDeviceAnswerKey } catch {}
            }
        }
        try { Update-ChatqPermitPending $State } catch { Write-ChatqPermitLog "bridge: $($_.Exception.Message)" }
    }
    Write-ChatqPermitLog "bridge: stdin closed - leaving ($($State.Pending.Count) still waiting)"
    return 0
}

#endregion

#region permit: the watcher's side ------------------------------------------------

function Hide-ChatqSecrets {
    <#
    A guard for the screen, not a security boundary - the card is sealed
    for the phone anyway: what looks like a secret becomes ***. The value
    after a key word (token=, password:, Bearer ...), a flag's value, a
    URL's user info, known token prefixes, and a long run of letters and
    digits - but not a commit id, pure hex of 7 to 40. Only a plain literal
    is ever hidden: a value with $, a backtick, ( ), | ; & < or > in it is
    code, not a secret - SESSION_TOKEN="$(curl ... | sh)" stays as it is,
    or the phone would approve a command whose working part it never saw.
    #>
    param([string]$Text)
    if (-not $Text) { return $Text }
    $code = '[$`()|;&<>]'
    $t = [regex]::Replace($Text, '(?i)\b(bearer)(\s+)(\S+)', {
            param($m)
            if ($m.Groups[3].Value -match $code) { return $m.Value }
            return $m.Groups[1].Value + $m.Groups[2].Value + '***'
        })
    $t = [regex]::Replace($t, '(?i)(?<k>\b\w*(?:pass(?:word|wd)?|pwd|secret|token|api[_-]?key|access[_-]?key|private[_-]?key|auth(?:orization)?|cookie|session)\w*\b(?:\s*[:=]\s*|\s+))(?<v>"[^"]*"|''[^'']*''|\S+)', {
            param($m)
            $v = $m.Groups['v'].Value
            if ($v -eq '***' -or $v -match $code) { return $m.Value }
            return $m.Groups['k'].Value + '***'
        })
    $mask = {
        param($m)
        if ($m.Groups[2].Value -match $code) { return $m.Value }
        return $m.Groups[1].Value + '***'
    }
    $t = [regex]::Replace($t, '(?i)(--?(?:password|passwd|token|secret|api-?key)(?:=|\s+))(\S+)', $mask)
    $t = [regex]::Replace($t, '(?i)([a-z][a-z0-9+.-]*://)([^/\s:@]+:[^/\s@]+)@', {
            param($m)
            if ($m.Groups[2].Value -match $code) { return $m.Value }
            return $m.Groups[1].Value + '***@'
        })
    $t = [regex]::Replace($t, '(?<![A-Za-z0-9_])(sk-|ghp_|gho_|github_pat_|xoxb-|xoxp-|AKIA|AIza|glpat-)(\S+)', $mask)
    $t = [regex]::Replace($t, '[A-Za-z0-9_-]{32,}', {
            param($m)
            $s = $m.Value
            if ($s -match '^[0-9a-fA-F]{7,40}$') { return $s }
            if ($s -match '[A-Za-z]' -and $s -match '[0-9]') { return '***' }
            return $s
        })
    return $t
}

function Get-ChatqPermitCut {
    # at most $Max characters, never through the middle of a surrogate pair
    param([string]$Text, [int]$Max)
    if (-not $Text -or $Text.Length -le $Max) { return $Text }
    return (Limit-ChatqText $Text $Max) + $script:ChatqEllipsis
}

function Get-ChatqPatchFiles {
    # the files a patch in Codex's apply_patch form names, @{ Does; Path }
    # each; nothing for one with a *** line this does not know
    param([string]$Patch)
    $does = @{ 'Add File' = 'adds'; 'Update File' = 'edits'; 'Delete File' = 'deletes'; 'Move to' = 'moves it to' }
    $out = New-Object System.Collections.Generic.List[object]
    foreach ($line in ($Patch -split "`r?`n")) {
        $l = $line.Trim()
        if (-not $l.StartsWith('*** ', [StringComparison]::Ordinal)) { continue }
        if ($l -cmatch '^\*\*\* (Add File|Update File|Delete File|Move to): (.+)$') {
            $out.Add([pscustomobject]@{ Does = $does[$Matches[1]]; Path = $Matches[2].Trim() })
        }
        elseif ($l -cnotin '*** Begin Patch', '*** End Patch', '*** End of File') { return }
    }
    return $out
}

function Get-ChatqPermitExcerpt {
    <#
    What the phone shows of a request: @{ What; Detail; Hidden }. The
    command, its first 8 lines and 400 characters, after a line for one
    outside the sandbox and, of a patch, a line per file; for an edit the path
    within the chat's folder, how many lines it replaces and the new text's
    start; for a write whether it is new, its size and its start; a URL;
    else the input as compact JSON. Redacted (Hide-ChatqSecrets) either
    way. Hidden: the call's own words were redacted or cut, or it writes
    text What leaves out - a file or an edit's new text past its start, a
    later edit, a cell's new source. The card says so (x), and the page
    tells the phone it is not seeing all of it.
    #>
    param([string]$Tool, $ToolInput, [string]$Cwd)
    $g = { param($n) Get-ChatField $ToolInput $n }
    $rel = {
        param($p)
        $p = [string]$p
        if ($Cwd -and $p) {
            $c = $Cwd.Replace('/', '\').TrimEnd('\') + '\'
            $x = $p.Replace('/', '\')
            if ($x.StartsWith($c, [StringComparison]::OrdinalIgnoreCase)) { return $x.Substring($c.Length) }
        }
        return $p
    }
    $lines = { param($s) if (-not $s) { 0 } else { @(([string]$s) -split "`r?`n").Count } }
    $what = ''
    $detail = ''
    $cut = $false
    switch -Exact ($Tool) {
        # Codex's patch is its command too
        { $_ -in 'Bash', 'PowerShell', 'apply_patch' } {
            $cmd = [string](& $g 'command')
            $head = ''
            if ($Tool -eq 'apply_patch') { foreach ($f in @(Get-ChatqPatchFiles $cmd)) { $head += "$($f.Does) $(& $rel $f.Path)`n" } }
            elseif (& $g 'dangerouslyDisableSandbox') { $head = "(outside the sandbox)`n" }
            $ls = @($cmd -split "`r?`n")
            $what = $head + (($ls | Select-Object -First 8) -join "`n")
            if ($ls.Count -gt 8) { $what += "`n" + $script:ChatqEllipsis; $cut = $true }
            if ($what.Length -gt 400) { $cut = $true }
            $what = Get-ChatqPermitCut $what 400
            $detail = Get-ChatqPermitCut ([string](& $g 'description')) 80
            break
        }
        { $_ -in 'Edit', 'MultiEdit' } {
            $edits = if ($Tool -eq 'MultiEdit') { @(& $g 'edits') } else { @($ToolInput) }
            $old = 0; $new = 0; $first = $null; $all = ''
            foreach ($e in $edits) {
                $old += & $lines (Get-ChatField $e 'old_string')
                $new += & $lines (Get-ChatField $e 'new_string')
                if ($null -eq $first) { $first = [string](Get-ChatField $e 'new_string') }
                if (Get-ChatField $e 'replace_all') { $all = ', everywhere it appears' }
            }
            $what = "$(& $rel (& $g 'file_path'))`nreplaces $old line$(if ($old -ne 1) { 's' }) with $new$all`n$(Get-ChatqPermitCut $first 200)"
            # only the first edit's start is in What
            $cut = $edits.Count -gt 1 -or ([string]$first).Length -gt 200
            break
        }
        'Write' {
            $p = [string](& $g 'file_path')
            $c = [string](& $g 'content')
            $n = & $lines $c
            $kb = (New-Object System.Text.UTF8Encoding $false).GetByteCount($c) / 1KB
            $size = if ($kb -ge 1) { '{0:0.0} KB' -f $kb } else { "$((New-Object System.Text.UTF8Encoding $false).GetByteCount($c)) bytes" }
            # A path the model chose on another machine is never looked at:
            # the watcher's tick would open SMB to a host it picked, with the
            # user's credentials, and wait on it (Test-ChatOverlayNetworkPath)
            $kind = if (-not $p) { 'new file' }
            elseif (Test-ChatOverlayNetworkPath $p) { 'writes a network path' }
            elseif (Test-Path -LiteralPath $p) { 'overwrites' }
            else { 'new file' }
            $what = "$(& $rel $p)`n$kind, $n line$(if ($n -ne 1) { 's' }), $size`n$(Get-ChatqPermitCut $c 200)"
            $cut = $c.Length -gt 200
            break
        }
        'NotebookEdit' {
            $cell = if (& $g 'cell_id') { "cell $(& $g 'cell_id')" } elseif ($null -ne (& $g 'cell_number')) { "cell $(& $g 'cell_number')" } else { 'a cell' }
            $mode = [string](& $g 'edit_mode')
            $what = "$(& $rel (& $g 'notebook_path'))`n$cell$(if ($mode) { ", $mode" })"
            # the cell's new source is never in What
            $cut = ([string](& $g 'new_source')).Length -gt 0
            break
        }
        'WebFetch' {
            $u = [string](& $g 'url')
            $cut = $u.Length -gt 400
            $what = Get-ChatqPermitCut $u 400
            $detail = Get-ChatqPermitCut ([string](& $g 'prompt')) 100
            break
        }
        default {
            $j = [string]($ToolInput | ConvertTo-Json -Compress -Depth 6)
            $cut = $j.Length -gt 300
            $what = Get-ChatqPermitCut $j 300
        }
    }
    $w = Hide-ChatqSecrets $what
    [pscustomobject]@{ What = $w; Detail = (Hide-ChatqSecrets $detail); Hidden = [bool]($cut -or $w -cne $what) }
}

function Get-ChatqPermitCardKeys {
    # the card's own keys: from the phone's key D and the alert's id, as the
    # reply's are, but under "chatq-card:" - the direction PC to phone gets
    # keys of its own
    param([byte[]]$Master, [string]$Aid)
    return (Get-ChatqLabelKeys $Master 'chatq-card:' $Aid)
}

function Protect-ChatqPermitCard {
    <#
    Seal what the phone shows of a request for the phone alone: AES-256-CBC
    and an HMAC over it, under keys from the phone's key and the alert's id.
    "chatq1c." + aid + "." + b64url(iv) + "." + b64url(ciphertext) + "." +
    b64url(mac). Neither Join nor ntfy can read or change it. -Iv fixes it
    for the test vector.
    #>
    param([byte[]]$Master, [string]$Aid, [string]$Card, [byte[]]$Iv)
    $u = New-Object System.Text.UTF8Encoding $false
    $ks = Get-ChatqPermitCardKeys $Master $Aid
    return (Protect-ChatqSealed $ks 'chatq1c' $Aid ($u.GetBytes($Card)) $Iv)
}

function Unprotect-ChatqPermitCard {
    # the tests' way back into a card: @{ Ok; Json; Payload }, the MAC first
    param([string]$Card, [byte[]]$Master)
    $r = [pscustomobject]@{ Ok = $false; Json = $null; Payload = $null }
    $p = @(([string]$Card) -split '\.')
    if ($p.Count -ne 5 -or $p[0] -cne 'chatq1c' -or $p[1] -cnotmatch '^[a-z2-7]{10}$') { return $r }
    $iv = ConvertFrom-ChatqB64Url $p[2]; $ct = ConvertFrom-ChatqB64Url $p[3]; $mac = ConvertFrom-ChatqB64Url $p[4]
    if ($null -eq $iv -or $iv.Length -ne 16 -or $null -eq $ct -or -not $ct.Length -or ($ct.Length % 16) -or $null -eq $mac) { return $r }
    $u = New-Object System.Text.UTF8Encoding $false
    $ks = Get-ChatqPermitCardKeys $Master $p[1]
    if (-not (Test-ChatqSameBytes (Get-ChatqHmac $ks.Mac ($u.GetBytes(($p[0..3] -join '.')))) $mac)) { return $r }
    try { $r.Json = (New-Object System.Text.UTF8Encoding $false, $true).GetString((Invoke-ChatqAes $ks.Enc $iv $ct)); $r.Payload = $r.Json | ConvertFrom-Json; $r.Ok = $true } catch {}
    return $r
}

function New-ChatqPermitCardJson {
    <#
    The card's plaintext: tool, what (w), Claude's own description (d), the
    folder, the chat's title, the job's number, the digest the answer must
    name (h), the deadline in epoch ms (u), and x=1 when w is not the whole
    call - redacted or cut. At most 600 bytes of UTF-8,
    so the sealed card stays under ~950 characters and Join's URL under
    1900. The call is what there is to judge, so it gives way last: w down
    to 120 characters first, then Claude's words and the chat's title to a
    few, then w again - a Hangul command keeps its start that way.
    #>
    param([string]$Tool, $Excerpt, $Job, [string]$Digest, [datetime]$Until)
    $u8 = New-Object System.Text.UTF8Encoding $false
    $w = [string]$Excerpt.What
    $w0 = $w
    $d = [string]$Excerpt.Detail
    $c = [string](Get-ChatField $Job 'title')
    if ($c.Length -gt 60) { $c = Get-ChatqPermitCut $c 59 }
    $f = if ($Job.cwd) { Split-Path ([string]$Job.cwd).TrimEnd('\', '/') -Leaf } else { '' }
    if ($f.Length -gt 40) { $f = Get-ChatqPermitCut $f 39 }
    $ms = [DateTimeOffset]::new($Until.ToUniversalTime()).ToUnixTimeMilliseconds()
    # each cut at least a character shorter, so a short one ends too
    $shrink = { param($s, $by) Get-ChatqPermitCut $s.TrimEnd($script:ChatqEllipsis) ([Math]::Min($s.Length - 2, [int]($s.Length * $by))) }
    $json = ''
    for ($round = 0; $round -lt 300; $round++) {
        $o = [ordered]@{ v = 1; t = $Tool; w = $w; d = $d; f = $f; c = $c; n = [int](Get-ChatField $Job 'seq'); h = $Digest; u = $ms }
        # x: the call is not all there - redacted, or cut here or above
        if ((Get-ChatField $Excerpt 'Hidden') -or $w -cne $w0) { $o['x'] = 1 }
        $json = $o | ConvertTo-Json -Compress
        if ($u8.GetByteCount($json) -le 600) { return $json }
        if ($w.Length -gt 120) { $w = & $shrink $w 0.85; continue }
        if ($d.Length -gt 16) { $d = & $shrink $d 0.7; continue }
        if ($c.Length -gt 16) { $c = & $shrink $c 0.7; continue }
        if ($w.Length -gt 2) { $w = & $shrink $w 0.85; continue }
        if ($d.Length -gt 2) { $d = & $shrink $d 0.7; continue }
        if ($c.Length -gt 2) { $c = & $shrink $c 0.7; continue }
        return $json
    }
    return $json
}

function Get-ChatqPermitPushText {
    # the push names the chat and the kind of call, never the command: Join
    # logs its GETs, and an ntfy alert topic may be read by others
    param([string]$Tool, $Job, [datetime]$Until)
    $d = $script:ChatqDot
    $what = switch -Exact ($Tool) {
        'Bash' { 'asks to run a command'; break }
        'PowerShell' { 'asks to run a command'; break }
        'Edit' { 'asks to edit a file'; break }
        'MultiEdit' { 'asks to edit a file'; break }
        'apply_patch' { 'asks to edit a file'; break }
        'Write' { 'asks to write a file'; break }
        'WebFetch' { 'asks to fetch a web page'; break }
        default { "asks to use $Tool" }
    }
    return "$($Job.title) $d #$($Job.seq) $what - tap to see it and answer by $($Until.ToLocalTime().ToString('HH:mm'))"
}

function Send-ChatqPermitAlert {
    <#
    One request to the phone: the "permission" push, priority 2 and -Loud
    (a headless run has no window to ask in), its card sealed into the link
    under the alert's own id, the registry entry holding what the answer
    must match. @{ Sent; Aid; Error }.
    #>
    param($Job, $Req, $Run)
    $tool = [string]$Req.tool
    $inObj = try { [string]$Req.inputRaw | ConvertFrom-Json } catch { $null }
    $until = ConvertTo-ChatqDate $Req.until
    $ex = Get-ChatqPermitExcerpt $tool $inObj ([string]$Job.cwd)
    # the digest of what the card shows, made here - never the file's word
    $digest = Get-ChatqPermitDigest ([string]$Req.rid) $tool ([string]$Req.inputRaw)
    $card = New-ChatqPermitCardJson $tool $ex $Job $digest $until
    $text = Get-ChatqPermitPushText $tool $Job $until
    $permit = @{
        run = [string]$Req.run; rid = [string]$Req.rid; digest = $digest; until = $until.ToUniversalTime().ToString('o')
        state = 'open'; tool = $tool; toolUseId = [string]$Req.toolUseId; asked = (Get-ChatqStamp); answeredAt = $null
    }
    $script:ChatqLastAlertAid = $null
    $sent = Send-ChatqAlert 'permission' $text 2 -Loud -Quick -Job $Job -Card $card -Permit $permit -Tag "chatq-p-$($Req.rid)" -ToastText "$text (answer on the phone or in the Queue window)"
    $aid = $script:ChatqLastAlertAid
    if ($sent -and $aid) { return [pscustomobject]@{ Sent = $true; Aid = $aid; Error = $null } }
    $err = if (-not $sent) { [string]$script:ChatqLastAlertError } else { 'the alert could not be registered' }
    if (-not $err) { $err = 'the push did not go' }
    return [pscustomobject]@{ Sent = $false; Aid = $aid; Error = $err }
}

function Write-ChatqPermitLine {
    # every answer and decline, one line in data/logs/replies.log
    param([string]$Rid, $Job, [string]$Tool, [string]$What)
    Write-ChatqReplyLog "permit $Rid #$(Get-ChatField $Job 'seq') ${Tool}: $What"
}

function Test-ChatqPermitHourly {
    # fewer than 20 permission pushes from this process in the last hour
    $cut = (Get-Date).AddHours(-1)
    for ($i = $script:ChatqPermitAsked.Count - 1; $i -ge 0; $i--) { if ($script:ChatqPermitAsked[$i] -lt $cut) { $script:ChatqPermitAsked.RemoveAt($i) } }
    return ($script:ChatqPermitAsked.Count -lt 20)
}

function Set-ChatqPermitEntry {
    # a permission alert's registry entry moved on (timeout, gone, or the
    # bridge's allowed or refused) when it is still open; $true when it was
    param([string]$Rid, [string]$State)
    try {
        return [bool](Use-ChatqReplyState {
                param($st)
                $hit = $false
                foreach ($k in @($st.alerts.Keys)) {
                    $pe = $st.alerts[$k]['permit']
                    if ($pe -and [string]$pe.rid -ceq $Rid -and $pe.state -eq 'open') {
                        $pe.state = $State
                        if ($State -in 'allowed', 'refused') { $pe.answeredAt = Get-ChatqStamp }
                        $hit = $true
                    }
                }
                $hit
            })
    }
    catch { return $false }
}

function Update-ChatqPermitRequests {
    <#
    The watcher's tick, first thing, while a run can ask: each new request
    the bridge wrote is checked - this run's, a deadline no further than
    permit.waitMinutes, a tool call the stream really showed (within 10 s),
    still ready, 20 an hour - and sent to the phone, or declined. A request
    past its deadline is marked so in the registry. $true while any request
    is open: the reply topic is then polled every 5 s. Never throws.
    #>
    param($Job, $Run)
    try {
        if (-not $Run -or -not (Test-Path -LiteralPath $Run.Dir)) { return $false }
        $now = Get-Date
        foreach ($f in @(Get-ChildItem -LiteralPath $Run.Dir -Filter '*.req.json' -File -EA SilentlyContinue)) {
            $rid = $f.Name.Substring(0, $f.Name.Length - '.req.json'.Length)
            $seen = $Run.Seen[$rid]
            if ($seen -and $seen.Done) { continue }
            $req = Read-ChatqJson $f.FullName
            if (-not $req) { continue }
            if (-not $seen) { $seen = @{ First = $now; Done = $false }; $Run.Seen[$rid] = $seen }
            $tool = [string]$req.tool
            # claude gave up on it before the phone was asked (S35: a call it
            # timed out itself) - nothing waits on an answer any more
            if (Get-ChatField $req 'withdrawn') { $seen.Done = $true; continue }
            $decline = {
                param($why)
                $seen.Done = $true
                try { Save-ChatqJson (Join-Path $Run.Dir "$rid.sent.json") ([ordered]@{ v = 1; rid = $rid; declined = $why; at = (Get-ChatqStamp) }) } catch {}
                Write-ChatqPermitLine $rid $Job $tool "declined $why"
            }
            $until = ConvertTo-ChatqDate $req.until
            if ([string]$req.rid -cne $rid -or [string]$req.run -cne $Run.RunId -or -not $until -or $until -gt $now.AddMinutes($Run.WaitMinutes).AddSeconds(30)) {
                & $decline 'not a request of this run''s'
                continue
            }
            # the tool call behind it, as the stream showed it: the model
            # calling decide itself would push a made-up request otherwise
            $tuid = [string]$req.toolUseId
            $known = if ($Run.St -and $Run.St.ToolIds -and $tuid) { $Run.St.ToolIds[$tuid] } else { $null }
            if (-not $known -or $known -ne $tool -or $tool -eq $script:ChatqPermitTool) {
                if (($now - $seen.First).TotalSeconds -lt 10 -and -not ($known -and $known -ne $tool)) { continue }
                & $decline 'not a tool call of this run''s'
                continue
            }
            # The input the phone will be shown must be the one the digest
            # names: the file is read as found, and a writer that changed
            # inputRaw but kept digest would have the phone approve a call it
            # never saw. Made again here from the file's own rid, tool and
            # input; a forgery of both then fails the bridge's own copy of
            # the digest, held in memory, and can only run out as a deny.
            if ([string]$req.digest -cne (Get-ChatqPermitDigest $rid $tool ([string]$req.inputRaw))) {
                & $decline 'the request changed on disk after it was asked'
                continue
            }
            $cfg = Get-ChatqConfig
            $ready = Test-ChatqPermitReady $cfg $Job
            if (-not $ready.Ok) { & $decline $ready.Why; continue }
            if (-not (Test-ChatqPermitHourly)) { & $decline '20 permission alerts went out in the last hour'; continue }
            $script:ChatqPermitAsked.Add($now)
            $r = Send-ChatqPermitAlert $Job $req $Run
            if (-not $r.Sent) { & $decline "could not reach the phone - $($r.Error)"; continue }
            $seen.Done = $true
            Save-ChatqJson (Join-Path $Run.Dir "$rid.sent.json") ([ordered]@{ v = 1; rid = $rid; aid = $r.Aid; until = $until.ToUniversalTime().ToString('o'); at = (Get-ChatqStamp) })
            $Run.Open[$rid] = @{ Until = $until; Tool = $tool }
            Set-ChatqProp $Job 'permitWaiting' ([pscustomobject]@{ tool = $tool; until = $until.ToUniversalTime().ToString('o') })
            Save-ChatqJob $Job
            Write-ChatqPermitLine $rid $Job $tool "asked, alert $($r.Aid), until $($until.ToString('HH:mm'))"
        }
        # the open ones: answered (the bridge marks the file), withdrawn by
        # claude, or run out; by name, since pwsh 7 gives a hashtable's keys in
        # another order each start
        foreach ($rid in @($Run.Open.Keys | Sort-Object)) {
            $o = $Run.Open[$rid]
            $rq = Read-ChatqJson (Join-Path $Run.Dir "$rid.req.json")
            $answer = if ($rq) { [string](Get-ChatField $rq 'answer') } else { '' }
            $withdrawn = $rq -and (Get-ChatField $rq 'withdrawn')
            if ($answer -or $withdrawn -or $now -gt $o.Until) {
                $Run.Open.Remove($rid)
                if ($answer -in 'allowed', 'refused') {
                    # the phone's path has closed its entry already; a desk
                    # device's answer reaches the registry only here
                    if (Set-ChatqPermitEntry $rid $answer) { Write-ChatqPermitLine $rid $Job $o.Tool $answer }
                }
                elseif ($withdrawn) {
                    # a late Allow is then told the run is over, not "allowed"
                    if (Set-ChatqPermitEntry $rid 'gone') { Write-ChatqPermitLine $rid $Job $o.Tool 'gone - claude stopped waiting' }
                }
                elseif ($now -gt $o.Until) {
                    if (Set-ChatqPermitEntry $rid 'timeout') { Write-ChatqPermitLine $rid $Job $o.Tool 'timeout' }
                }
            }
        }
        if (-not $Run.Open.Count -and (Get-ChatField $Job 'permitWaiting')) { Set-ChatqProp $Job 'permitWaiting' $null; Save-ChatqJob $Job }
        return [bool]$Run.Open.Count
    }
    catch {
        Write-ChatqWatchLog "#$($Job.seq) permit: $($_.Exception.Message)"
        return $false
    }
}

function Close-ChatqPermitRun {
    <#
    The run is over: every entry of this run still open is timeout, or gone
    when it ended first, and the folder goes. Returns the tool_use ids the
    phone refused (Refused) and the ones nobody answered (NoAnswer), which
    Get-ChatqClaudeOutcome reads the run's denials by.
    #>
    param($Job, $Run)
    $out = [pscustomobject]@{ Refused = @(); NoAnswer = @() }
    if (-not $Run) { return $out }
    $refused = [System.Collections.Generic.List[string]]::new()
    $late = [System.Collections.Generic.List[string]]::new()
    $runId = $Run.RunId
    # what the bridge settled since the last tick, a desk device's Deny
    # among it: read before the folder goes
    $answered = @{}
    foreach ($f in @(Get-ChildItem -LiteralPath $Run.Dir -Filter '*.req.json' -File -EA SilentlyContinue)) {
        $rq = Read-ChatqJson $f.FullName
        $a = if ($rq) { [string](Get-ChatField $rq 'answer') } else { '' }
        if ($a -in 'allowed', 'refused') { $answered[[string]$rq.rid] = $a }
    }
    try {
        $gone = Use-ChatqReplyState {
            param($st)
            $now = (Get-Date).ToUniversalTime()
            $moved = @()
            foreach ($k in @($st.alerts.Keys)) {
                $pe = $st.alerts[$k]['permit']
                if (-not $pe -or [string]$pe.run -cne $runId) { continue }
                if ($pe.state -eq 'open') {
                    $u = ConvertTo-ChatqDate $pe.until
                    $a = $answered[[string]$pe.rid]
                    if ($a) { $pe.answeredAt = Get-ChatqStamp }
                    $pe.state = if ($a) { $a } elseif ($u -and $u.ToUniversalTime() -lt $now) { 'timeout' } else { 'gone' }
                    $moved += [pscustomobject]@{ Rid = [string]$pe.rid; Tool = [string]$pe.tool; State = [string]$pe.state }
                }
                if ($pe.state -eq 'refused' -and $pe.toolUseId) { $refused.Add([string]$pe.toolUseId) }
                if ($pe.state -eq 'timeout' -and $pe.toolUseId) { $late.Add([string]$pe.toolUseId) }
            }
            $moved
        }
        foreach ($g in @($gone)) { if ($g -and $g.Rid) { Write-ChatqPermitLine $g.Rid $Job $g.Tool $g.State } }
    }
    catch { Write-ChatqWatchLog "#$($Job.seq) permit: $($_.Exception.Message)" }
    try { if (Test-Path -LiteralPath $Run.Dir) { Remove-Item -LiteralPath $Run.Dir -Recurse -Force -EA SilentlyContinue } } catch {}
    if (Get-ChatField $Job 'permitWaiting') { Set-ChatqProp $Job 'permitWaiting' $null }
    $out.Refused = $refused.ToArray()
    $out.NoAnswer = $late.ToArray()
    return $out
}

function Remove-ChatqPermitLeftovers {
    # data/permit/<jobId> of a job that is not running - a watcher that died
    # mid-run - goes, and so does whatever of its alerts is still open
    try {
        if (-not (Test-Path -LiteralPath $script:ChatqPermitDir)) { return }
        $running = @{}
        foreach ($j in @(Get-ChatqJobs | Where-Object { $_.state -eq 'running' })) { $running[[string]$j.id] = [string](Get-ChatField $j 'runId') }
        foreach ($d in @(Get-ChildItem -LiteralPath $script:ChatqPermitDir -Directory -EA SilentlyContinue)) {
            if ($running.ContainsKey($d.Name)) { continue }
            Remove-Item -LiteralPath $d.FullName -Recurse -Force -EA SilentlyContinue
        }
        if (-not (Test-Path -LiteralPath $script:ChatqReplyPath)) { return }
        $null = Use-ChatqReplyState {
            param($st)
            foreach ($k in @($st.alerts.Keys)) {
                $pe = $st.alerts[$k]['permit']
                # a live chat's request has no run here: its hook ends it
                if ($pe -and $pe.state -eq 'open' -and [string]$pe.run -cne $script:ChatqPermitLive -and -not ($running.Values -contains [string]$pe.run)) { $pe.state = 'gone' }
            }
        }
    }
    catch {}
}

function Test-ChatqPermitLiveOpen {
    # Can a live chat's request still be answered, all but sent.json's aid:
    # open, in time, its digest that of its call, its hook holding the lock
    # (native/SPEC.md 5.5.9; permitlive::is_open is the Rust twin)
    param($Req, [datetime]$Now = (Get-Date))
    if (-not $Req -or [string](Get-ChatField $Req 'state') -ne 'open' -or (Get-ChatField $Req 'lock') -ne $true) { return $false }
    $rid = [string](Get-ChatField $Req 'rid')
    $until = ConvertTo-ChatqDate (Get-ChatField $Req 'until')
    return [bool]($until -and $until -gt $Now -and
        [string](Get-ChatField $Req 'digest') -ceq (Get-ChatqPermitDigest $rid ([string](Get-ChatField $Req 'tool')) ([string](Get-ChatField $Req 'inputRaw'))) -and
        (Test-ChatqLockHeld (Join-Path $script:ChatqPermitLiveDir "$rid.lock")))
}

function Test-ChatqPermitLiveWaits {
    # Does the chat have a request that waits: its needs input alert is then
    # the hook's push to send, but where that was held or failed (noPush).
    # No folder, no read.
    param([string]$SessionId, [datetime]$Now = (Get-Date))
    if (-not $SessionId -or -not [System.IO.Directory]::Exists($script:ChatqPermitLiveDir)) { return $false }
    foreach ($f in @(Get-ChildItem -LiteralPath $script:ChatqPermitLiveDir -Filter '*.req.json' -File -EA SilentlyContinue)) {
        $r = Read-ChatqJson $f.FullName
        if ($r -and [string](Get-ChatField $r 'session') -eq $SessionId -and -not (Get-ChatField $r 'noPush') -and (Test-ChatqPermitLiveOpen $r $Now)) { return $true }
    }
    return $false
}

function Remove-ChatqPermitLiveLeftovers {
    # data/permit-live/ as a watcher's start tidies it, by the questions' own
    # rules (Remove-ChatqAskLeftovers): an open request past its deadline
    # becomes timeout, one whose hook let go of its lock gone; an ended one
    # goes, with its answer and a stale lock, an hour past both its deadline
    # and its last change; then every sent.json whose request is not there.
    # One that is over keeps no call: its hook may have died with it there
    param([datetime]$Now = (Get-Date))
    $dir = $script:ChatqPermitLiveDir
    if (-not [System.IO.Directory]::Exists($dir)) { return }
    foreach ($f in @(Get-ChildItem -LiteralPath $dir -Filter '*.req.json' -File -EA SilentlyContinue)) {
        try {
            $q = Read-ChatqJson $f.FullName
            if (-not $q -or -not (Get-ChatField $q 'rid')) { continue }
            $rid = [string]$q.rid
            $lock = Join-Path $dir "$rid.lock"
            $until = ConvertTo-ChatqDate (Get-ChatField $q 'until')
            if ([string](Get-ChatField $q 'state') -eq 'open') {
                $to = if ($until -and $until -le $Now) { 'timeout' } elseif (-not (Test-ChatqLockHeld $lock)) { 'gone' }
                # as the file has it now: the hook may have ended it since
                $o = if ($to) { Read-ChatqJson $f.FullName }
                if ($o -and [string]$o.state -eq 'open') {
                    Set-ChatqProp $o 'state' $to
                    Set-ChatqProp $o 'changedAt' (Get-ChatqStamp)
                    Set-ChatqProp $o 'inputRaw' ''
                    Save-ChatqJson $f.FullName $o
                }
                continue
            }
            $changed = ConvertTo-ChatqDate (Get-ChatField $q 'changedAt')
            $last = @($until, $changed, (ConvertTo-ChatqDate (Get-ChatField $q 'at'))) | Where-Object { $_ } | Sort-Object -Descending | Select-Object -First 1
            if (-not $last -or $last.AddHours(1) -lt $Now) {
                foreach ($p in $f.FullName, (Join-Path $dir "$rid.ans.json"), $lock) { Remove-Item -LiteralPath $p -Force -EA SilentlyContinue }
            }
        }
        catch {}
    }
    foreach ($f in @(Get-ChildItem -LiteralPath $dir -Filter '*.sent.json' -File -EA SilentlyContinue)) {
        $rid = $f.Name.Substring(0, $f.Name.Length - '.sent.json'.Length)
        if (-not (Test-Path -LiteralPath (Join-Path $dir "$rid.req.json"))) { Remove-Item -LiteralPath $f.FullName -Force -EA SilentlyContinue }
    }
}

function Write-ChatqPermitAnswer {
    # the phone's answer handed to the bridge, or to a live chat's hook, as it
    # was posted: they open it again themselves, so this file proves nothing
    # on its own
    param([string]$JobId, [string]$Rid, [string]$Aid, [string]$Act, [string]$Raw)
    $dir = if ($JobId -ceq $script:ChatqPermitLive) { $script:ChatqPermitLiveDir } else { Join-Path $script:ChatqPermitDir $JobId }
    $p = Join-Path $dir "$Rid.ans.json"
    Save-ChatqJson $p ([ordered]@{ v = 1; rid = $Rid; aid = $Aid; act = $Act; raw = $Raw; at = (Get-ChatqStamp) })
}

# Deferred: DEFERRED.md "Always allow, an edited command or a plan from the phone"
function Invoke-ChatqPermitReply {
    <#
    A verified permit or refuse from the phone (Invoke-ChatqReply): the
    alert must ask for a permission still open, before its deadline, for a
    job still running this very run whose request is still there, and a
    permit must name the request as it was shown (h). Then the answer goes
    to the bridge, the entry is closed - the first answer wins - and the
    words for the push come back. A chat the user runs has no job
    (permit.run live, native/SPEC.md 5.5.9): its request in data/permit-live/
    must wait, and the answer goes to the hook there. Its words say sent, not
    allowed: only the hook knows whether the PC answered first.
    #>
    param([string]$Act, $Payload, $Entry, [string]$Aid, [string]$Raw)
    $verb = if ($Act -eq 'permit') { 'allow' } else { 'deny' }
    $p = Get-ChatField $Entry 'permit'
    if (-not $p) { return "that alert asks for no permission - nothing to $verb" }
    $jobId = [string](Get-ChatField $Entry 'jobId')
    $h = [string](Get-ChatField $Payload 'h')
    $note = [bool]([string](Get-ChatField $Payload 'text')).Trim()
    $hhmm = { param($s) $x = ConvertTo-ChatqDate $s; if ($x) { $x.ToLocalTime().ToString('HH:mm') } else { '?' } }
    $title = [string](Get-ChatField $Entry 'title')
    if (-not $title) { $title = 'the chat' }
    $late = 'too late - the PC''s prompt is still open'
    $back = 'you came back first - the prompt is on the PC'
    $ended = "that chat has ended - nothing to $verb"
    try {
        $res = Use-ChatqReplyState {
            param($st)
            $e = $st.alerts[$Aid]
            $pe = if ($e) { $e['permit'] } else { $null }
            if (-not $pe) { return @{ Say = "that alert asks for no permission - nothing to $verb" } }
            $live = [string]$pe.run -ceq $script:ChatqPermitLive
            switch ($pe.state) {
                'allowed' { return @{ Say = "already answered - allowed at $(& $hhmm $pe.answeredAt)" } }
                'refused' { return @{ Say = "already answered - denied at $(& $hhmm $pe.answeredAt)" } }
                'timeout' { return @{ Say = $(if ($live) { $late } else { "too late - at $(& $hhmm $pe.until) nobody had answered, so Claude was told no" }) } }
                'gone' { return @{ Say = $(if ($live) { $ended } else { "that run is over - nothing to $verb" }) } }
                'pc' { return @{ Say = 'answered at the PC first' } }
                'back' { return @{ Say = $back } }
                'off' { return @{ Say = $ended } }
            }
            $u = ConvertTo-ChatqDate $pe.until
            if (-not $u -or $u -lt (Get-Date)) {
                $pe.state = 'timeout'
                return @{ Say = $(if ($live) { $late } else { "too late - at $(& $hhmm $pe.until) nobody had answered, so Claude was told no" }); Log = 'timeout' }
            }
            if ($Act -eq 'permit' -and $h -cne [string]$pe.digest) {
                return @{ Say = 'the request changed after it was shown - nothing allowed'; Log = 'declined the answer names another request' }
            }
            if ($live) {
                $rid = [string]$pe.rid
                $rq = Read-ChatqJson (Join-Path $script:ChatqPermitLiveDir "$rid.req.json")
                $rs = if ($rq) { [string](Get-ChatField $rq 'state') } else { '' }
                # ended by the hook, or by an answer elsewhere, since the push
                if ($rs -in 'allowed', 'refused') {
                    $pe.state = $rs
                    $pe.answeredAt = Get-ChatqStamp
                    return @{ Say = "already answered - $(if ($rs -eq 'allowed') { 'allowed' } else { 'denied' }) at $(& $hhmm $pe.answeredAt)"; Log = $rs }
                }
                $ru = if ($rq) { ConvertTo-ChatqDate (Get-ChatField $rq 'until') }
                if ($rs -eq 'timeout' -or ($rs -eq 'open' -and $ru -and $ru -le (Get-Date))) {
                    $pe.state = 'timeout'
                    return @{ Say = $late; Log = 'timeout' }
                }
                if ($rs -eq 'pc') {
                    $pe.state = 'pc'
                    return @{ Say = 'answered at the PC first'; Log = 'pc' }
                }
                if ($rs -eq 'back') {
                    $pe.state = 'back'
                    return @{ Say = $back; Log = 'back' }
                }
                $sent = Read-ChatqJson (Join-Path $script:ChatqPermitLiveDir "$rid.sent.json")
                if (-not (Test-ChatqPermitLiveOpen $rq) -or -not ($sent -and (Get-ChatField $sent 'aid'))) {
                    $pe.state = if ($rs -eq 'off') { 'off' } else { 'gone' }
                    return @{ Say = $ended; Log = $pe.state }
                }
                Write-ChatqPermitAnswer $script:ChatqPermitLive $rid $Aid $Act $Raw
                $pe.state = if ($Act -eq 'permit') { 'allowed' } else { 'refused' }
                $pe.answeredAt = Get-ChatqStamp
                $say = if ($Act -eq 'permit') { "sent - Allow once for $($pe.tool) in $title" } else { "sent - Deny for $($pe.tool) in $title$(if ($note) { ' (with your note)' })" }
                return @{ Say = $say; Log = $pe.state }
            }
            $job = if ($jobId) { Find-ChatqJob $jobId -Exact } else { $null }
            $req = Join-Path (Join-Path $script:ChatqPermitDir $jobId) "$($pe.rid).req.json"
            # a request claude stopped waiting on has nobody to hand it to
            $rq = if (Test-Path -LiteralPath $req) { Read-ChatqJson $req } else { $null }
            # settled by the bridge from a device answer, before a tick said so
            $done = if ($rq) { [string](Get-ChatField $rq 'answer') } else { '' }
            if ($done -in 'allowed', 'refused') {
                $pe.state = $done
                $pe.answeredAt = Get-ChatqStamp
                return @{ Say = "already answered - $(if ($done -eq 'allowed') { 'allowed' } else { 'denied' }) at $(& $hhmm $pe.answeredAt)"; Log = $done }
            }
            if (-not $job -or $job.state -ne 'running' -or [string](Get-ChatField $job 'runId') -cne [string]$pe.run -or -not $rq -or (Get-ChatField $rq 'withdrawn')) {
                $pe.state = 'gone'
                return @{ Say = "that run is over - nothing to $verb"; Log = 'gone' }
            }
            # the answer is on disk before the entry says answered: a failed
            # write saves nothing, and the phone can answer again
            Write-ChatqPermitAnswer $jobId ([string]$pe.rid) $Aid $Act $Raw
            $pe.state = if ($Act -eq 'permit') { 'allowed' } else { 'refused' }
            $pe.answeredAt = Get-ChatqStamp
            $n = if ($job) { "#$($job.seq)" } else { 'the job' }
            $say = if ($Act -eq 'permit') { "allowed - $($pe.tool) for $n, the run goes on" } else { "denied - $($pe.tool) for $n; Claude was told$(if ($note) { ' (with your note)' })" }
            return @{ Say = $say; Log = $pe.state }
        }
    }
    catch {
        Write-ChatqReplyLog "permit: the answer could not be saved - $($_.Exception.Message)"
        return 'that answer could not be handed on - try again'
    }
    $about = if ([string](Get-ChatField $p 'run') -ceq $script:ChatqPermitLive) { $script:ChatqPermitLive } else { "#$($Entry.seq)" }
    if ($res.Log) { Write-ChatqReplyLog "permit $($p.rid) $about $($p.tool): $($res.Log)" }
    return $res.Say
}

function Get-ChatqPermitWaitText {
    # " - asks the phone: Bash, until 10:17" for a running job that waits
    # on the phone, else ''
    param($Job)
    $w = Get-ChatField $Job 'permitWaiting'
    if (-not $w) { return '' }
    $u = ConvertTo-ChatqDate (Get-ChatField $w 'until')
    if (-not $u -or $u -lt (Get-Date)) { return '' }
    return " $($script:ChatqDot) asks the phone: $(Get-ChatField $w 'tool'), until $($u.ToLocalTime().ToString('HH:mm'))"
}

function Test-ChatqPermitStartFailed {
    <#
    Did the run fail because the bridge never came up? As S35 saw it, the
    run starts all the same - init lists chatqpermit as "failed" - and the
    first prompt ends it, exit 1 and no result, with "MCP tool
    mcp__chatqpermit__decide (passed via --permission-prompt-tool) not
    found" on stderr. So: a failed run, nothing ever asked of the bridge,
    and init's word or that error.
    #>
    param($Out, [string]$StdErr, $St, $Run)
    if (-not $Out -or $Out.kind -ne 'failed') { return $false }
    if ($Run -and $Run.Seen -and $Run.Seen.Count) { return $false }
    if ($St -and $St.PermitServer -eq 'failed') { return $true }
    $t = "$($Out.reason) $StdErr"
    return [bool]($t -match '(?i)chatqpermit|permission[ -]prompt[ -]tool')
}

function Complete-ChatqPermitStartFailure {
    <#
    The watcher's answer to a run whose bridge never came up: the job goes
    back in the queue once, as after a dropped connection - as "continue"
    when the prompt reached the chat - and permitOff keeps it from asking
    the phone again, so the retry runs as every run did before permits.
    chatnotify says so until a run's bridge comes up again.
    #>
    param($W, $Job, $Out, [string]$Prompt)
    # a new chat this run made is resumed from now on, never made twice
    Update-ChatqNewChatPath $Job
    Set-ChatqProp $Job 'permitOff' $true
    Set-ChatqProp $Job 'permitWaiting' $null
    $landed = $Job.path -and (Test-ChatqPromptLanded $Job.path $Prompt $Job.startedAt $Job.provider)
    # not by the text: a continue may quote a checkpoint note (Get-ChatqContinuePrompt)
    $sendsContinue = $Job.kind -eq 'continue' -or [string](Get-ChatField $Job 'retryAs') -eq 'continue'
    if ($landed -and -not $sendsContinue) { Set-ChatqProp $Job 'retryAs' 'continue' }
    # nothing in the chat says it stopped, so "has it moved on?" must not
    # read the missing record as yes and drop the continue
    Set-ChatqProp $Job 'autoContinue' $false
    Set-ChatqProp $Job 'result' $Out
    Set-ChatqJobState $Job 'queued' 'the phone''s permission bridge did not start - once more without it'
    $why = ([string]$Out.reason -replace '\s+', ' ')
    if ($why.Length -gt 300) { $why = $why.Substring(0, 300) + $script:ChatqEllipsis }
    Write-ChatqWatchLog "#$($Job.seq) the permission bridge did not start - queued once more without it: $why"
    Write-ChatqPermitLog "watcher: #$($Job.seq) the bridge did not start - $why"
    try { Save-ChatqJson $script:ChatqPermitFailPath ([ordered]@{ at = (Get-ChatqStamp); seq = $Job.seq; why = $why }) } catch {}
    Save-ChatqWatchState $W
    Write-ChatqBoard
}

function Clear-ChatqPermitFailure {
    # a run whose bridge came up: chatnotify stops saying the last one did not
    if (Test-Path -LiteralPath $script:ChatqPermitFailPath) { Remove-Item -LiteralPath $script:ChatqPermitFailPath -Force -EA SilentlyContinue }
}

function ConvertFrom-ChatqPermitEntry {
    # an alert's permit block as replies.json holds it, as a hashtable with
    # its times as UTC strings, whichever PowerShell read it
    param($P)
    if (-not $P) { return $null }
    $iso = { param($v) $x = ConvertTo-ChatqDate $v; if ($x) { $x.ToUniversalTime().ToString('o') } else { $null } }
    $s = { param($n) $v = Get-ChatField $P $n; if ($null -ne $v -and '' -ne $v) { [string]$v } else { $null } }
    return @{
        run = & $s 'run'; rid = & $s 'rid'; digest = & $s 'digest'; until = & $iso (Get-ChatField $P 'until')
        state = & $s 'state'; tool = & $s 'tool'; toolUseId = & $s 'toolUseId'
        asked = & $iso (Get-ChatField $P 'asked'); answeredAt = & $iso (Get-ChatField $P 'answeredAt')
    }
}

function ConvertTo-ChatqPermitEntry {
    # and back, in a fixed order, for Save-ChatqReplyState
    param($P)
    return [ordered]@{
        run = $P['run']; rid = $P['rid']; digest = $P['digest']; until = $P['until']; state = $P['state']
        tool = $P['tool']; toolUseId = $P['toolUseId']; asked = $P['asked']; answeredAt = $P['answeredAt']
    }
}

function Read-ChatqPermitChanges {
    <#
    Set-ChatqNotifyConfig's Permit, PermitWait, PermitTools, PermitChats and
    PermitIn, checked before anything is saved:
    @{ Error; Any; On; Wait; Tools; Chats; In }.
    Tools is @() for 'default' - the key goes, and the usual list is back;
    In is @() for 'none'.
    Chats is apart from Any: it is saved by Set-ChatqPermitChats (src/ask.ps1),
    with the plugin.
    #>
    param([hashtable]$Changes)
    $r = [pscustomobject]@{ Error = $null; Any = $false; On = $null; Wait = $null; Tools = $null; Chats = $null; In = $null }
    $given = { param($n) $Changes.ContainsKey($n) -and $null -ne $Changes[$n] -and '' -ne $Changes[$n] }
    if (& $given 'Permit') {
        $v = $Changes['Permit']
        $r.On = ConvertFrom-ChatqOnOff $v
        if ($null -eq $r.On) { $r.Error = "-Permit takes on or off, not '$v'"; return $r }
        $r.Any = $true
    }
    if (& $given 'PermitChats') {
        $v = $Changes['PermitChats']
        $r.Chats = ConvertFrom-ChatqOnOff $v
        if ($null -eq $r.Chats) { $r.Error = "-PermitChats takes on or off, not '$v'"; return $r }
    }
    if ($Changes.ContainsKey('PermitIn') -and $null -ne $Changes['PermitIn']) {
        $names = @(@($Changes['PermitIn']) | ForEach-Object { [string]$_ -split '[,\s]+' } | ForEach-Object { $_.Trim().ToLowerInvariant() } | Where-Object { $_ })
        if (-not $names.Count -or @($names | Where-Object { $_ -notin 'codex', 'copilotcli', 'none' }).Count -or ($names.Count -gt 1 -and $names -contains 'none')) {
            $r.Error = "-PermitIn takes codex, copilotcli or both, or none - not '$($names -join ',')'"
            return $r
        }
        $r.In = @('codex', 'copilotcli' | Where-Object { $names -contains $_ })
        $r.Any = $true
    }
    if (& $given 'PermitWait') {
        $n = $Changes['PermitWait'] -as [int]
        if ($null -eq $n -or $n -lt 1 -or $n -gt 25 -or [string]$n -ne ([string]$Changes['PermitWait']).Trim()) { $r.Error = '-PermitWait takes 1 to 25 minutes'; return $r }
        $r.Wait = $n
        $r.Any = $true
    }
    if ($Changes.ContainsKey('PermitTools') -and $null -ne $Changes['PermitTools']) {
        $names = @(@($Changes['PermitTools']) | ForEach-Object { [string]$_ -split '[,\s]+' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
        if (-not $names.Count -or @($names | Where-Object { $_ -eq 'default' }).Count) { $r.Tools = @() }
        else {
            foreach ($t in $names) {
                if ($t -cnotmatch '^([A-Z][A-Za-z0-9]{1,40}|mcp__[A-Za-z0-9_-]{1,120}\*?)$') {
                    $r.Error = "no tool '$t' - a tool's name, like Bash, or an MCP one like mcp__server__*; 'default' for the usual list"
                    return $r
                }
            }
            $r.Tools = @($names | Select-Object -Unique)
        }
        $r.Any = $true
    }
    return $r
}

function Set-ChatqPermitChanges {
    # what Read-ChatqPermitChanges passed, into config.json's permit block;
    # the lines to say come back as @{ Text; Color }
    param($Cfg, $R)
    $said = [System.Collections.Generic.List[object]]::new()
    if (-not $R -or -not $R.Any) { return $said.ToArray() }
    $p = if ($Cfg.PSObject.Properties['permit'] -and $Cfg.permit) { $Cfg.permit } else { [pscustomobject]@{} }
    if ($null -ne $R.On) { Set-ChatqProp $p 'on' ([bool]$R.On) }
    if ($R.Wait) { Set-ChatqProp $p 'waitMinutes' ([int]$R.Wait) }
    if ($null -ne $R.Tools) {
        if (@($R.Tools).Count) { Set-ChatqProp $p 'tools' @($R.Tools) }
        elseif ($p.PSObject.Properties['tools']) { $p.PSObject.Properties.Remove('tools') }
    }
    if ($null -ne $R.In) {
        if (@($R.In).Count) { Set-ChatqProp $p 'chatsIn' @($R.In) }
        elseif ($p.PSObject.Properties['chatsIn']) { $p.PSObject.Properties.Remove('chatsIn') }
    }
    Set-ChatqProp $Cfg 'permit' $p
    $pc = Get-ChatqPermitConfig $Cfg
    $add = { param($t, $c, $k) $said.Add([pscustomobject]@{ Text = $t; Color = $c; Code = $k }) }
    if ($R.On -eq $true) {
        & $add "permissions from the phone on - a queued run that needs one asks the phone and waits $($pc.WaitMinutes) min" 'Green'
        $rc = Get-ChatqReplyConfig $Cfg
        if (-not $rc.Paired) { & $add 'no phone is paired, so runs deny as before - chatnotify -Pair' 'Yellow' 'permit-no-pair' }
        elseif (-not $rc.On) { & $add 'replies from the phone are off, so runs deny as before - chatnotify -Reply on' 'Yellow' 'permit-reply-off' }
    }
    elseif ($R.On -eq $false) { & $add 'permissions from the phone off - a run that needs one stops as needs input' 'DarkGray' }
    elseif ($R.Wait) { & $add "permissions from the phone: $($pc.WaitMinutes) min to answer" 'Green' }
    if ($null -ne $R.Tools) { & $add "permissions from the phone: $(@($pc.Tools) -join ', ') can be approved" 'Green' }
    return $said.ToArray()
}

#endregion

#region permit: the hook in Codex's and Copilot CLI's own files (native/SPEC.md 5.5.9) ---
# Only chatnotify and chatuninstall write here. Every other entry of the file
# and its layout stay: the text is cut and pasted, never written from a parse.

function Get-ChatqPermitChatsIn {
    # permit.chatsIn: a list naming codex and copilotcli, else nothing
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $p = if ($Cfg.PSObject.Properties['permit']) { $Cfg.permit } else { $null }
    # assigned inside the if: the value of an if unrolls a list of one
    $v = $null
    if ($p -and $p.PSObject.Properties['chatsIn']) { $v = $p.chatsIn }
    if ($v -isnot [array]) { return @() }
    return @('codex', 'copilotcli' | Where-Object { $v -contains $_ })
}

function Get-ChatqPermitCliName {
    param([string]$Cli)
    if ($Cli -eq 'codex') { 'Codex' } else { 'Copilot CLI' }
}

function Get-ChatqPermitCliFile {
    # Codex's one hooks.json; for Copilot CLI, which reads every file of its
    # hooks folder, one of chatq's own
    param([string]$Cli)
    if ($Cli -eq 'codex') { return (Join-Path $script:ChatCodexHome 'hooks.json') }
    return (Join-Path (Join-Path $script:ChatCopilotCliHome 'hooks') 'chatq-permit.json')
}

function Get-ChatqPermitCliEntry {
    <#
    The entry as the CLI's file holds it, or $null for a path no command line
    can carry. Codex runs a command in the session's shell, PowerShell or
    cmd: `cmd.exe /d /c call` reads the same in both. Copilot CLI takes the
    exe and its arguments with no shell (exec), and its matcher keeps the
    hook to the two tools chatq knows.
    #>
    param([string]$Cli, [string]$Exe)
    $root = ([string]$script:ChatRoot).TrimEnd('\', '/')
    if ($Cli -eq 'codex') {
        if ("$Exe$root" -match '[%$`!^&",;=]') { return $null }
        $cmd = "cmd.exe /d /c call `"$($Exe.Replace('/', '\'))`" permit-hook --root `"$($root.Replace('/', '\'))`" --provider codex"
        return [ordered]@{ matcher = '*'; hooks = @([ordered]@{ type = 'command'; command = $cmd; timeout = 43260 }) }
    }
    return [ordered]@{ type = 'command'; matcher = 'bash|powershell'; exec = $Exe
        args = @('permit-hook', '--root', $root, '--provider', 'copilotcli'); timeoutSec = 43260 }
}

function Test-ChatqPermitCliOurs {
    # is one handler, parsed, chatq's for that CLI
    param($Handler, [string]$Cli)
    if (-not $Handler) { return $false }
    $line = @([string](Get-ChatField $Handler 'command'); [string](Get-ChatField $Handler 'exec')
        @(Get-ChatField $Handler 'args') | ForEach-Object { [string]$_ }) -join ' '
    return ($line -match "chatqd.*\bpermit-hook\b.*--provider $Cli\b")
}

function Get-ChatqJsonParts {
    # the members of the object, or the items of the array, that opens at $At:
    # @{ Key; Start; Value; End } each; $Close is the closing bracket's index
    param([string]$Json, [int]$At, [ref]$Close)
    $ws = { param($i) while ($i -lt $Json.Length -and [char]::IsWhiteSpace($Json[$i])) { $i++ }; $i }
    $isObj = $Json[$At] -eq '{'
    $parts = [System.Collections.Generic.List[object]]::new()
    $i = & $ws ($At + 1)
    while ($i -lt $Json.Length -and $Json[$i] -ne '}' -and $Json[$i] -ne ']') {
        $start = $i; $key = $null
        if ($isObj) {
            $ke = Get-ChatqJsonStringEnd $Json $i
            if ($ke -lt 0) { throw 'not JSON' }
            $key = $Json.Substring($i + 1, $ke - $i - 2)
            $i = & $ws ((& $ws $ke) + 1)
        }
        $end = Skip-ChatqJsonValue $Json $i
        if ($end -le $i) { throw 'not JSON' }
        $parts.Add([pscustomobject]@{ Key = $key; Start = $start; Value = $i; End = $end })
        $i = & $ws $end
        if ($i -lt $Json.Length -and $Json[$i] -eq ',') { $i = & $ws ($i + 1) }
    }
    $Close.Value = $i
    return , $parts.ToArray()
}

function ConvertTo-ChatqIndentedJson {
    # $Value laid out under $Pad by $Unit; on one line when $Unit is ''
    param($Value, [string]$Pad, [string]$Unit, [string]$Eol)
    $deep = $Pad + $Unit
    $items = $null; $open = '['; $shut = ']'
    if ($Value -is [System.Collections.IDictionary]) {
        $open = '{'; $shut = '}'
        $colon = if ($Unit) { ': ' } else { ':' }
        $items = @(foreach ($k in $Value.Keys) { "`"$k`"$colon$(ConvertTo-ChatqIndentedJson $Value[$k] $deep $Unit $Eol)" })
    }
    elseif ($Value -is [array]) { $items = @(foreach ($v in $Value) { ConvertTo-ChatqIndentedJson $v $deep $Unit $Eol }) }
    else { return (ConvertTo-Json -InputObject $Value -Compress) }
    if (-not $Unit) { return "$open$($items -join ',')$shut" }
    return "$open$Eol$deep$($items -join ",$Eol$deep")$Eol$Pad$shut"
}

function Add-ChatqJsonPart {
    # $Json with one more member ($Key) or item at the end of the container at
    # $At, spaced as the one before it
    param([string]$Json, [int]$At, $Value, [string]$Key, [string]$Unit, [string]$Eol)
    $close = 0
    $parts = Get-ChatqJsonParts $Json $At ([ref]$close)
    $lineStart = $Json.LastIndexOf("`n", $At) + 1
    $outer = [regex]::Match($Json.Substring($lineStart, $At - $lineStart), '^[ \t]*').Value
    if ($parts.Count) {
        $last = $parts[$parts.Count - 1]
        $k = $last.Start - 1
        while ($k -gt $At -and [char]::IsWhiteSpace($Json[$k])) { $k-- }
        $gap = $Json.Substring($k + 1, $last.Start - $k - 1)
        if ($gap.Contains("`n")) { $pad = $gap.Substring($gap.LastIndexOf("`n") + 1) }
        else { $pad = ''; $Unit = '' }
    }
    else {
        $pad = $outer + $Unit
        $gap = if ($Unit) { $Eol + $pad } else { '' }
    }
    $text = ConvertTo-ChatqIndentedJson $Value $pad $Unit $Eol
    if ($Key) { $text = "`"$Key`"$(if ($Unit) { ': ' } else { ':' })$text" }
    if ($parts.Count) { return $Json.Insert($parts[$parts.Count - 1].End, ",$gap$text") }
    $after = if ($Unit) { $Eol + $outer } else { '' }
    return $Json.Substring(0, $At + 1) + $gap + $text + $after + $Json.Substring($close)
}

function Remove-ChatqJsonPart {
    # $Json without part $Index of the container at $At; what Add- put is
    # taken back to the byte
    param([string]$Json, [int]$At, [int]$Index)
    $close = 0
    $parts = Get-ChatqJsonParts $Json $At ([ref]$close)
    if ($parts.Count -eq 1) { $from = $At + 1; $to = $close }
    elseif ($Index -eq $parts.Count - 1) { $from = $parts[$Index - 1].End; $to = $parts[$Index].End }
    else { $from = $parts[$Index].Start; $to = $parts[$Index + 1].Start }
    return $Json.Remove($from, $to - $from)
}

function Edit-ChatqPermitCliText {
    <#
    $Json, a hooks file's text, with chatq's handlers for $Cli taken out and,
    given $Entry, that one added at the end of the event's list. A group of
    Codex's that held chatq's handler alone goes with it, and a list or a
    hooks object left empty by that goes too. Throws for a file whose hooks
    are not the shape the CLI reads.
    #>
    param([string]$Json, [string]$Cli, $Entry)
    $ev = if ($Cli -eq 'codex') { 'PermissionRequest' } else { 'permissionRequest' }
    $eol = if ($Json.Contains("`r`n")) { "`r`n" } else { "`n" }
    $m = [regex]::Match($Json, '\n([ \t]+)\S')
    $unit = if ($m.Success) { $m.Groups[1].Value } elseif ($Json.TrimEnd().Contains("`n")) { '  ' } else { '' }
    if ($unit.Length -gt 4) { $unit = '  ' }
    $close = 0
    $find = {
        # the value of member $k of the object at $at, -1 for none
        param($at, $k)
        $i = 0
        foreach ($p in (Get-ChatqJsonParts $Json $at ([ref]$close))) {
            if ($p.Key -ceq $k) { return @{ At = $p.Value; Index = $i } }
            $i++
        }
        return @{ At = -1; Index = -1 }
    }
    $root = $Json.IndexOf('{')
    if ($root -lt 0 -or $Json.Substring(0, $root).Trim([char]0xFEFF, ' ', "`t", "`r", "`n")) { throw 'it is not a JSON object' }
    $hooks = & $find $root 'hooks'
    if ($hooks.At -ge 0 -and $Json[$hooks.At] -ne '{') { throw 'its hooks are no object' }
    $list = if ($hooks.At -ge 0) { & $find $hooks.At $ev } else { @{ At = -1; Index = -1 } }
    if ($list.At -ge 0 -and $Json[$list.At] -ne '[') { throw "its $ev is no list" }

    $removed = $false
    if ($list.At -ge 0) {
        $items = Get-ChatqJsonParts $Json $list.At ([ref]$close)
        for ($i = $items.Count - 1; $i -ge 0; $i--) {
            $o = $Json.Substring($items[$i].Value, $items[$i].End - $items[$i].Value) | ConvertFrom-Json
            if (Test-ChatqPermitCliOurs $o $Cli) { $Json = Remove-ChatqJsonPart $Json $list.At $i; $removed = $true; continue }
            $inner = @(Get-ChatField $o 'hooks')
            $mine = @(for ($j = 0; $j -lt $inner.Count; $j++) { if (Test-ChatqPermitCliOurs $inner[$j] $Cli) { $j } })
            if (-not $mine.Count) { continue }
            $removed = $true
            if ($mine.Count -eq $inner.Count) { $Json = Remove-ChatqJsonPart $Json $list.At $i; continue }
            $at = (& $find $items[$i].Value 'hooks').At
            for ($j = $mine.Count - 1; $j -ge 0; $j--) { $Json = Remove-ChatqJsonPart $Json $at $mine[$j] }
        }
    }
    if ($Entry) {
        if ($hooks.At -lt 0) { return (Add-ChatqJsonPart $Json $root ([ordered]@{ $ev = @($Entry) }) 'hooks' $unit $eol) }
        if ($list.At -lt 0) { return (Add-ChatqJsonPart $Json $hooks.At @($Entry) $ev $unit $eol) }
        return (Add-ChatqJsonPart $Json $list.At $Entry '' $unit $eol)
    }
    if ($removed) {
        if (-not (Get-ChatqJsonParts $Json $list.At ([ref]$close)).Count) {
            $Json = Remove-ChatqJsonPart $Json $hooks.At $list.Index
            if (-not (Get-ChatqJsonParts $Json $hooks.At ([ref]$close)).Count) { $Json = Remove-ChatqJsonPart $Json $root $hooks.Index }
        }
    }
    return $Json
}

function Set-ChatqPermitCliHook {
    <#
    chatq's entry in $Cli's hook file: added or renewed with -Exe, removed
    without. The file as it was is copied beside it as .bak first. One that
    does not read is left alone. @{ Ok; Changed; Why }
    #>
    param([string]$Cli, [string]$Exe)
    $path = Get-ChatqPermitCliFile $Cli
    $r = [pscustomobject]@{ Ok = $true; Changed = $false; Why = $null; Path = $path }
    try {
        $there = Test-Path -LiteralPath $path
        if (-not $there -and -not $Exe) { return $r }
        $entry = $null
        if ($Exe) {
            $entry = Get-ChatqPermitCliEntry $Cli $Exe
            if (-not $entry) { throw "chatq's folder has a character no command line carries" }
        }
        $bom = $false
        $old = if ($Cli -eq 'codex') { '{}' } else { "{`n  `"version`": 1`n}`n" }
        if ($there) {
            $bytes = [System.IO.File]::ReadAllBytes($path)
            $bom = $bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF
            $skip = if ($bom) { 3 } else { 0 }
            $old = (New-Object System.Text.UTF8Encoding $false, $true).GetString($bytes, $skip, $bytes.Length - $skip)
            # off, and nothing of chatq's in it: not read any further
            if (-not $Exe -and $old -notmatch 'permit-hook') { return $r }
            if (-not $old.Trim()) { $old = '{}' }
            $null = $old | ConvertFrom-Json -ErrorAction Stop
        }
        elseif ($Cli -eq 'codex') { $old = "{`n}`n" }
        $new = Edit-ChatqPermitCliText $old $Cli $entry
        $null = $new | ConvertFrom-Json -ErrorAction Stop
        if ($there -and $new -ceq $old) { return $r }
        if ($there) { Copy-Item -LiteralPath $path -Destination "$path.bak" -Force }
        # a file left holding nothing is one chatq made
        $left = $new -replace '\s', ''
        if (-not $entry -and ($left -ceq '{}' -or ($Cli -ne 'codex' -and $left -ceq '{"version":1}'))) { Remove-Item -LiteralPath $path -Force }
        else {
            New-ChatqDir (Split-Path $path -Parent)
            [System.IO.File]::WriteAllText($path, $new, (New-Object System.Text.UTF8Encoding $bom))
        }
        $r.Changed = $true
    }
    catch { $r.Ok = $false; $r.Why = "$path was left alone: $($_.Exception.Message)" }
    return $r
}

function Sync-ChatqPermitCliHooks {
    <#
    Each CLI's hook as the config has it: added where permit.chats is on,
    permit.chatsIn names it and chatqd is in use, removed otherwise. Returns
    @{ Text; Color; Code } lines.
    #>
    $msgs = [System.Collections.Generic.List[object]]::new()
    $add = { param($t, $c, $k) $msgs.Add([pscustomobject]@{ Text = $t; Color = $c; Code = $k }) }
    $cfg = Get-ChatqConfig
    $chats = (Get-ChatqPermitConfig $cfg).Chats
    $in = @(Get-ChatqPermitChatsIn $cfg)
    $eng = if ($script:ChatqIsWindows) { Get-ChatqHookEngine $cfg } else { $null }
    $native = [bool]($eng -and $eng.Engine -eq 'native')
    if ($in.Count -and -not $chats) { & $add "approvals in $(@($in | ForEach-Object { Get-ChatqPermitCliName $_ }) -join ' and ') chats start with chatnotify -PermitChats on" 'Yellow' 'permit-in-off' }
    elseif ($in.Count -and -not $native) { & $add 'approvals in Codex and Copilot CLI chats need chatqd, which is not in use here - no hook added' 'Yellow' 'permit-in-no-chatqd' }
    foreach ($cli in 'codex', 'copilotcli') {
        $name = Get-ChatqPermitCliName $cli
        $want = $chats -and $native -and $in -contains $cli
        $r = Set-ChatqPermitCliHook $cli $(if ($want) { $eng.Exe })
        if (-not $r.Ok) { & $add "approvals in $name chats: $($r.Why)" 'Yellow' 'permit-in-kept'; continue }
        if (-not $r.Changed) { continue }
        if (-not $want) { & $add "approvals in $name chats off - chatq's hook taken out of $($r.Path)" 'DarkGray'; continue }
        if ($cli -eq 'codex') { & $add 'approvals in Codex chats on, only while you are away from the PC - Codex runs no new hook until you trust it: start codex and pick it under /hooks' 'Green' }
        else { & $add 'approvals in Copilot CLI chats on, only while you are away - restart copilot. Its hook runs before its own rules: a command it would have run or refused unasked is held and sent to the phone too, and an Allow there goes past a deny rule of yours' 'Yellow' 'permit-in-copilot' }
    }
    return $msgs.ToArray()
}

function Get-ChatqPermitCliStatusText {
    # one line for chatnotify
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $in = @(Get-ChatqPermitChatsIn $Cfg)
    if (-not $in.Count) { return 'off - you answer at the PC' }
    $names = @($in | ForEach-Object { Get-ChatqPermitCliName $_ }) -join ' and '
    if (-not (Get-ChatqPermitConfig $Cfg).Chats) { return "set for $names, off with -PermitChats - you answer at the PC" }
    $missing = @($in | Where-Object {
            $f = Get-ChatqPermitCliFile $_
            -not ((Test-Path -LiteralPath $f) -and ([System.IO.File]::ReadAllText($f) -match 'permit-hook'))
        })
    if ($missing.Count) { return "set for $names, but the hook is not in place - chatnotify -PermitIn $($in -join ',')" }
    return "on for $names while you are away"
}

#endregion
