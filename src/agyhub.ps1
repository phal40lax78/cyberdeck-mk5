# Cyberdeck Mk.5, src/agyhub.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, and alone by src/agy-hub-run.ps1 (the bridge) - so .NET and core
# cmdlets only, nothing of another part. The one client of the hub the VS Code
# Antigravity sidebar runs (docs/antigravity-spec.md, "The sidebar's hub
# store"): its API is how a job or a delete reaches a chat the sidebar has open,
# since a CLI turn into such a chat forks disk from the sidebar's view.

# How often the bridge looks at a chat's turn, and how long it waits for a turn
# it sent to show as begun (the tests set both down)
$script:ChatAgyHubPollSec = 2
$script:ChatAgyHubStartSec = 60
# Where a bridge notes that it sent its prompt, one file per chat: a cancel
# ends the hub's turn only when that turn is ours, not the user's own that the
# bridge is still waiting out
$script:ChatAgyHubSentDir = Join-Path (Split-Path -Parent $PSScriptRoot) 'data\agy-hub-sent'

function Get-ChatAgyHubSentPath { param([string]$Id) Join-Path $script:ChatAgyHubSentDir ($Id -replace '[^\w-]', '') }

function Get-ChatAgyHub {
    <#
    The live hub of an Antigravity home: among <home>\daemon\hub_*.json, newest
    write first, the first whose subclientType is hub and whose pid runs and
    started no later than the file's last write (a stale file whose pid was
    reused started after it). {Port, Pid, File}, or $null. -StartOf takes a pid
    and answers its start, UTC, or $null for none (the vector's stand-in).
    The token is in no value of this function: only the three fields are read.
    #>
    param([string]$AgyHome, [scriptblock]$StartOf)
    if (-not $StartOf) { $StartOf = { param($ProcId) try { (Get-Process -Id $ProcId -EA Stop).StartTime.ToUniversalTime() } catch { $null } } }
    $dir = Join-Path $AgyHome 'daemon'
    foreach ($f in @(Get-ChildItem -LiteralPath $dir -Filter 'hub_*.json' -File -EA SilentlyContinue | Sort-Object LastWriteTimeUtc -Descending)) {
        $j = try { [IO.File]::ReadAllText($f.FullName, [Text.Encoding]::UTF8) | ConvertFrom-Json } catch { $null }
        if (-not $j) { continue }
        $p = $j.PSObject.Properties
        if (-not ($p['subclientType'] -and $p['pid'] -and $p['httpPort'] -and [string]$p['subclientType'].Value -eq 'hub')) { continue }
        $procId = 0; $port = 0
        if (-not ([int]::TryParse([string]$p['pid'].Value, [ref]$procId) -and [int]::TryParse([string]$p['httpPort'].Value, [ref]$port) -and $port -gt 0)) { continue }
        $start = & $StartOf $procId
        if ($null -eq $start -or ([datetime]$start).ToUniversalTime() -gt $f.LastWriteTimeUtc) { continue }
        return [pscustomobject]@{ Port = $port; Pid = $procId; File = $f.FullName }
    }
    return $null
}

function Invoke-ChatAgyHub {
    <#
    One Connect call to the hub: the answer parsed, or a throw of fixed words -
    never the body, the URL or the token. The csrfToken is read from the hub's
    file here and goes onto the header only.
    #>
    param($Hub, [string]$Method, $Body, [int]$TimeoutSec = 30)
    $req = $null; $resp = $null
    try {
        $token = [string]([IO.File]::ReadAllText($Hub.File, [Text.Encoding]::UTF8) | ConvertFrom-Json).csrfToken
        $req = [System.Net.HttpWebRequest]::Create("http://127.0.0.1:$($Hub.Port)/exa.language_server_pb.LanguageServerService/$Method")
        $req.Method = 'POST'
        $req.Proxy = $null
        $req.Timeout = $TimeoutSec * 1000
        $req.ReadWriteTimeout = $TimeoutSec * 1000
        $req.ContentType = 'application/json'
        $req.Headers.Add('Connect-Protocol-Version', '1')
        $req.Headers.Add('x-codeium-csrf-token', $token)
        $bytes = [Text.UTF8Encoding]::new($false).GetBytes((ConvertTo-Json -InputObject $Body -Compress -Depth 8))
        $req.ContentLength = $bytes.Length
        $rs = $req.GetRequestStream()
        try { $rs.Write($bytes, 0, $bytes.Length) } finally { $rs.Dispose() }
        $resp = $req.GetResponse()
        $sr = [IO.StreamReader]::new($resp.GetResponseStream(), [Text.Encoding]::UTF8)
        try { $text = $sr.ReadToEnd() } finally { $sr.Dispose() }
        if ($text.Trim()) { return ($text | ConvertFrom-Json) }
        return $null
    }
    catch {
        $e = $_.Exception
        while ($e -and $e -isnot [System.Net.WebException]) { $e = $e.InnerException }
        if ($e -and $e.Response) { throw "the Antigravity sidebar answered HTTP $([int]$e.Response.StatusCode)" }
        throw 'the Antigravity sidebar did not answer'
    }
    finally { if ($resp) { $resp.Dispose() } }
}

function Get-ChatAgyHubField {
    # a field of a hub answer, $null where it is absent (no StrictMode throw)
    param($O, [string]$Name)
    if ($null -ne $O -and $O.PSObject.Properties[$Name]) { return $O.PSObject.Properties[$Name].Value }
    return $null
}

function Invoke-ChatAgyHubRun {
    <#
    The bridge: one prompt into a chat the sidebar's hub has, written as agy -p
    --output-format stream-json writes a run - init, one step_update per
    planner reply, result - so the watcher reads it as it reads agy. Returns
    agy's exit code: 0 for a SUCCESS result, 1 for any other. -Emit takes each
    line (the entry's stdout). Never retried as a network drop: after the send
    a retry would send twice. A cancel kills this process hard, so it cannot
    end the sidebar's turn itself: whoever kills it sends the hub's cancel
    (Stop-ChatAgyHubRun here, `agy-hub-run.ps1 -Cancel` for chatqd).
    #>
    param([string]$AgyHome, [int]$Port, [string]$Id, [string]$Prompt, [scriptblock]$Emit)
    $line = { param($o) $null = & $Emit (ConvertTo-Json -InputObject $o -Compress -Depth 8) }
    $fail = {
        param([string]$Why)
        if ($Why.Length -gt 200) { $Why = $Why.Substring(0, 199) + '...' }
        & $line ([ordered]@{ event = 'result'; result = [ordered]@{ status = 'ERROR'; error = $Why } })
        return 1
    }
    $hub = Get-ChatAgyHub $AgyHome
    if (-not $hub -or $hub.Port -ne $Port) { return (& $fail 'the Antigravity sidebar closed before the prompt was sent') }
    & $line ([ordered]@{ event = 'init'; conversation_id = $Id; init = [ordered]@{} })
    $idle = 'CASCADE_RUN_STATUS_IDLE'
    $get = { $t = Invoke-ChatAgyHub $hub 'GetCascadeTrajectory' @{ cascadeId = $Id }; $t }
    $stepsOf = { param($t) @(Get-ChatAgyHubField (Get-ChatAgyHubField $t 'trajectory') 'steps') | Where-Object { $null -ne $_ } }
    # a status the hub leaves out is the enum's first value, idle
    $statusOf = { param($t) $s = [string](Get-ChatAgyHubField $t 'status'); if ($s) { $s } else { $idle } }
    $pause = { Start-Sleep -Milliseconds ([int]($script:ChatAgyHubPollSec * 1000)) }
    $before = 0
    $sentPath = Get-ChatAgyHubSentPath $Id
    Remove-Item -LiteralPath $sentPath -Force -EA SilentlyContinue
    try {
        # the user's own turn in the sidebar: wait it out (the run's 4 h timeout and cancel bound it)
        $t = & $get
        while ((& $statusOf $t) -ne $idle) { & $pause; $t = & $get }
        $before = @(& $stepsOf $t).Count
        # noted first: a kill between the note and the send cancels a turn that is idle, which is harmless
        $null = New-Item -ItemType Directory -Path $script:ChatAgyHubSentDir -Force
        [IO.File]::WriteAllText($sentPath, '')
        $null = Invoke-ChatAgyHub $hub 'SendUserCascadeMessage' @{ cascadeId = $Id; items = @(@{ text = $Prompt }) }
    }
    catch { return (& $fail $_.Exception.Message) }
    $sentAt = Get-Date
    $busy = $false; $misses = 0; $turns = 0; $last = ''; $errText = $null
    $done = @{}
    while ($true) {
        & $pause
        try { $t = & $get; $misses = 0 }
        catch {
            if (++$misses -ge 3) { return (& $fail 'the Antigravity sidebar stopped answering mid-turn - the turn may still finish there') }
            continue
        }
        $steps = @(& $stepsOf $t)
        $isIdle = (& $statusOf $t) -eq $idle
        if (-not $isIdle) { $busy = $true }
        $fresh = $false
        for ($i = $before; $i -lt $steps.Count; $i++) {
            $pr = Get-ChatAgyHubField $steps[$i] 'plannerResponse'
            $em = Get-ChatAgyHubField $steps[$i] 'errorMessage'
            if ($null -ne $em -or [string](Get-ChatAgyHubField $steps[$i] 'type') -eq 'CORTEX_STEP_TYPE_ERROR_MESSAGE') {
                $se = [string](Get-ChatAgyHubField (Get-ChatAgyHubField $em 'error') 'shortError')
                $errText = if ($se) { $se } else { 'the Antigravity sidebar ended the turn with an error' }
                $fresh = $true
            }
            elseif ($null -ne $pr) {
                $fresh = $true
                # a reply is whole once a later step exists or the chat is idle
                if (-not $done.ContainsKey($i) -and ($i -lt $steps.Count - 1 -or $isIdle)) {
                    $done[$i] = $true
                    $turns++
                    $text = [string](Get-ChatAgyHubField $pr 'response')
                    if ($text) { $last = $text }
                    & $line ([ordered]@{ event = 'step_update'; step_update = [ordered]@{ step_index = $i; state = 'DONE'; step_type = 'agent_response'; text_delta = $text } })
                }
            }
        }
        if ($isIdle -and ($busy -or $fresh)) { break }
        if ($isIdle -and -not $busy -and ((Get-Date) - $sentAt).TotalSeconds -ge $script:ChatAgyHubStartSec) {
            return (& $fail 'the Antigravity sidebar did not start the turn')
        }
    }
    if ($errText) { return (& $fail $errText) }
    & $line ([ordered]@{ event = 'result'; result = [ordered]@{ status = 'SUCCESS'; response = $last; num_turns = $turns } })
    return 0
}

function Invoke-ChatAgyHubCancel {
    <#
    Ends the running turn of a chat in the sidebar: CancelCascadeInvocation
    {cascadeId} (answers {}; the turn's step is CANCELED and the chat IDLE).
    $true when the hub took it; $false for no hub on that port or a refusal -
    a cancel is best effort, the run is ended either way. Only a bridge that
    sent its prompt (its note, taken here) has a turn of its own to end; one
    still waiting out the user's turn sends nothing: $false.
    #>
    param([string]$AgyHome, [int]$Port, [string]$Id)
    $sent = Get-ChatAgyHubSentPath $Id
    if (-not (Test-Path -LiteralPath $sent)) { return $false }
    Remove-Item -LiteralPath $sent -Force -EA SilentlyContinue
    $hub = Get-ChatAgyHub $AgyHome
    if (-not $hub -or $hub.Port -ne $Port) { return $false }
    try { $null = Invoke-ChatAgyHub $hub 'CancelCascadeInvocation' @{ cascadeId = $Id } -TimeoutSec 10; return $true }
    catch { return $false }
}

function Stop-ChatAgyHubRun {
    <#
    Run after a hub run's bridge was killed: the bridge's own argument list
    (the launch's Args) names the home, the port and the chat, and
    the hub is sent the cancel. Any other run's list is left alone.
    #>
    param([string[]]$ArgList)
    $a = @($ArgList)
    $f = [array]::IndexOf($a, '-File')
    if ($f -lt 0 -or $f + 1 -ge $a.Count -or (Split-Path -Leaf $a[$f + 1]) -ne 'agy-hub-run.ps1') { return $false }
    $v = @{}
    foreach ($k in '-AgyHome', '-Port', '-Id') {
        $i = [array]::IndexOf($a, $k)
        if ($i -lt 0 -or $i + 1 -ge $a.Count) { return $false }
        $v[$k] = $a[$i + 1]
    }
    return (Invoke-ChatAgyHubCancel -AgyHome $v['-AgyHome'] -Port ([int]$v['-Port']) -Id $v['-Id'])
}

function Get-ChatqAgyHubBridge {
    # What a hub run is started as in agy's place: this PowerShell, and the bridge's entry
    return [pscustomobject]@{ Exe = (Get-Process -Id $PID).Path; Script = (Join-Path (Join-Path $script:ChatRoot 'src') 'agy-hub-run.ps1') }
}
