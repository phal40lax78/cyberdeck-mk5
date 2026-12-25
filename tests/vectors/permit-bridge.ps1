# tests/vectors/permit-bridge.ps1: native/vectors/permit-bridge.json.
# The permit bridge's pure core (src/permit.ps1): the MCP replies
# Invoke-ChatqMcpRequest returns, the rule engine (Get-ChatqPermitRule and
# PowerShell's -like on the tool list), the request a call becomes
# (Invoke-ChatqPermitCall: Save-ChatqJson of the ordered object, its digest),
# the verdicts Update-ChatqPermitPending sends and the line framing
# (Read-ChatqMcpLine). Read by native/crates/chatq-core/tests/permit_bridge_vectors.rs,
# which gives chatq_core::permitbridge the same inputs.
#
# Run for real, over a sandbox data/: all of it. Stubbed: New-ChatqRandomName
# (rid0000001, rid0000002, ... in the order calls are accepted),
# Update-ChatqPermitRequestFile (records what it was asked to add; the file it
# would rewrite is the host's, not this vector's), Test-ChatqPermitAnswer (the
# case says what it answers per request: answer-permit.json pins the check
# itself) and Get-ChatqReplyConfig. $script:ChatVersion is the case's version,
# so a release does not change this file.
#
# The machine is the case's world: $HOME is the folder above the data folder
# and [Environment]::CurrentDirectory is where the case says (the home by
# default), and a placeholder in a line or a path names what only this run
# knows: {data} the data folder, {data/} with forward slashes, {gb} as Git
# Bash names it (/c/...), {unc} as \\localhost\c$\..., {uncm} as
# \\<this machine>\c$\..., {home}, {home/}, {leaf} (the data folder's name)
# and {machine}. In a JSON line the backslashes are written doubled.
#
# The replies pass through ConvertTo-Json, which differs (5.1 writes ' as
# \u0027): a case whose answer differs carries both, and the Rust runner
# checks each flavour. A text that is not strict JSON is no case: native parses
# strictly (native/SPEC.md 5.5.6 D3).

$script:NvPmVersion = '7.8.9'

function Get-NvPmAt([int]$Sec) {
    return ([datetime]::new(2026, 10, 15, 12, 0, 0, [System.DateTimeKind]::Utc).AddSeconds($Sec)).ToString('o', $script:NvInv)
}

function Get-NvPmPaths([string]$Data, [string]$Machine) {
    $d = $Data.TrimEnd('\')
    $drive = $d.Substring(0, 1)
    $rest = $d.Substring(2)
    $home_ = Split-Path -Parent $d
    return [ordered]@{
        '{data}' = $d
        '{data/}' = $d.Replace('\', '/')
        '{gb}' = '/' + $drive.ToLowerInvariant() + $rest.Replace('\', '/')
        '{unc}' = '\\localhost\' + $drive + '$' + $rest
        '{uncm}' = '\\' + $Machine + '\' + $drive + '$' + $rest
        '{home}' = $home_
        '{home/}' = $home_.Replace('\', '/')
        '{leaf}' = (Split-Path -Leaf $d)
        '{machine}' = $Machine
    }
}

function Expand-NvPmText([string]$Text, $Paths, [bool]$Json) {
    foreach ($k in @($Paths.Keys)) {
        $v = [string]$Paths[$k]
        if ($Json) { $v = $v.Replace('\', '\\') }
        $Text = $Text.Replace($k, $v)
    }
    return $Text
}

function Expand-NvPmValue($Value, $Paths) {
    # strings inside a value read from the case, placeholders filled
    if ($Value -is [string]) { return (Expand-NvPmText $Value $Paths $false) }
    if ($Value -is [System.Management.Automation.PSCustomObject]) {
        foreach ($p in @($Value.PSObject.Properties)) { $p.Value = Expand-NvPmValue $p.Value $Paths }
        return $Value
    }
    if ($Value -is [System.Array]) { return , @(foreach ($x in $Value) { Expand-NvPmValue $x $Paths }) }
    return $Value
}

function Enter-NvPmWorld($In, [string]$Case) {
    $null = Enter-NvData $Case
    $paths = Get-NvPmPaths $script:ChatqData ([string][Environment]::MachineName)
    $w = @{ Paths = $paths; HomeWas = [string]$HOME; CwdWas = [Environment]::CurrentDirectory }
    Set-Variable -Name HOME -Value $paths['{home}'] -Force -Scope Global
    $cwd = if ($null -ne $In.PSObject.Properties['cwd'] -and $null -ne $In.cwd) { Expand-NvPmText ([string]$In.cwd) $paths $false } else { $paths['{home}'] }
    [Environment]::CurrentDirectory = $cwd
    return $w
}

function Exit-NvPmWorld($W) {
    [Environment]::CurrentDirectory = $W.CwdWas
    Set-Variable -Name HOME -Value $W.HomeWas -Force -Scope Global
}

function Get-NvPmReqNames($Dir) {
    if (-not (Test-Path -LiteralPath $Dir)) { return @() }
    return @(Get-ChildItem -LiteralPath $Dir -Filter '*.req.json' | ForEach-Object { $_.Name } | Sort-Object)
}

function Invoke-NvPmSession($In, [string]$Case) {
    $w = Enter-NvPmWorld $In $Case
    $verWas = $script:ChatVersion
    $script:ChatVersion = [string]$In.version
    $script:pmRids = 0
    $script:pmUpdates = [System.Collections.Generic.List[object]]::new()
    $script:pmAnswers = @{}
    function New-ChatqRandomName { param([int]$Length) $script:pmRids++; return ('rid' + $script:pmRids.ToString('0000000')) }
    function Update-ChatqPermitRequestFile {
        param($State, [string]$Rid, [hashtable]$Fields)
        $f = [ordered]@{}
        foreach ($k in @($Fields.Keys | Sort-Object)) { $f[[string]$k] = $Fields[$k] }
        $script:pmUpdates.Add([ordered]@{ rid = $Rid; fields = $f })
    }
    function Get-ChatqReplyConfig { [pscustomobject]@{ Master = $null } }
    function Test-ChatqPermitAnswer {
        param($Req, $Ans, [byte[]]$Master, $State)
        $a = $script:pmAnswers[[string]$Req.Rid]
        if ($null -eq $a) { return [pscustomobject]@{ Verdict = 'wait'; Note = $null; Why = 'no answer given' } }
        if ($a.throw) { throw 'the check threw' }
        return [pscustomobject]@{ Verdict = [string]$a.verdict; Note = $(if ($null -eq $a.note) { $null } else { [string]$a.note }); Why = $(if ($null -eq $a.why) { $null } else { [string]$a.why }) }
    }
    try {
        $cfg = if ($null -ne $In.config) { $In.config } else { [pscustomobject]@{} }
        $st = New-ChatqPermitBridgeState -JobId 'job1' -RunId 'run1' -WaitSeconds ([int]$In.wait) -Cfg $cfg
        $out = [System.Collections.Generic.List[object]]::new()
        foreach ($s in @($In.steps)) {
            $script:pmSt = $st
            $script:pmNow = [string]$s.now
            $script:pmReply = $null
            $script:pmUpdates.Clear()
            $st.Sent.Clear()
            $before = @(Get-NvPmReqNames $st.Dir)
            if ([string]$s.kind -eq 'line') {
                $script:pmLine = Expand-NvPmText ([string]$s.line) $w.Paths $true
                Use-NvTimeZone 'UTC' {
                    Use-NvClock $script:pmNow { $script:pmReply = Invoke-ChatqMcpRequest $script:pmLine $script:pmSt }
                }
            }
            else {
                $null = New-Item -ItemType Directory -Path $st.Dir -Force
                if ($null -ne $s.PSObject.Properties['sent']) {
                    foreach ($p in @($s.sent.PSObject.Properties)) {
                        $f = Join-Path $st.Dir "$($p.Name).sent.json"
                        if ($null -eq $p.Value) { Remove-Item -LiteralPath $f -Force -EA SilentlyContinue }
                        else { [System.IO.File]::WriteAllText($f, [string]$p.Value, $script:NvUtf8) }
                    }
                }
                if ($null -ne $s.PSObject.Properties['ans']) {
                    foreach ($p in @($s.ans.PSObject.Properties)) {
                        $f = Join-Path $st.Dir "$($p.Name).ans.json"
                        [System.IO.File]::WriteAllText($f, [string]$p.Value.text, $script:NvUtf8)
                        [System.IO.File]::SetLastWriteTimeUtc($f, [datetime]::new(2026, 1, 1, 0, 0, 0, [System.DateTimeKind]::Utc).AddSeconds([int]$p.Value.stamp))
                    }
                }
                $script:pmAnswers = @{}
                if ($null -ne $s.PSObject.Properties['answers']) { foreach ($p in @($s.answers.PSObject.Properties)) { $script:pmAnswers[[string]$p.Name] = $p.Value } }
                Use-NvTimeZone 'UTC' {
                    Use-NvClock $script:pmNow { Update-ChatqPermitPending $script:pmSt }
                }
            }
            $wrote = @(foreach ($n in (Get-NvPmReqNames $st.Dir)) {
                    if ($before -notcontains $n) { [ordered]@{ rid = $n.Substring(0, $n.Length - '.req.json'.Length); text = [System.IO.File]::ReadAllText((Join-Path $st.Dir $n), $script:NvUtf8) } }
                })
            $out.Add([ordered]@{
                    reply = $(if ($null -eq $script:pmReply) { $null } else { [string]$script:pmReply })
                    sent = @($st.Sent)
                    wrote = $wrote
                    updates = @($script:pmUpdates)
                    pending = @($st.Pending.Keys | ForEach-Object { [string]$_ })
                    asked = [int]$st.Asked
                    missed = [bool]$st.Missed
                })
        }
        return [ordered]@{ steps = @($out) }
    }
    finally {
        $script:ChatVersion = $verWas
        Exit-NvPmWorld $w
    }
}

function Invoke-NvPmRule($In, [string]$Case) {
    $w = Enter-NvPmWorld $In $Case
    try {
        $st = New-ChatqPermitBridgeState -JobId 'rules' -RunId 'rulesrun' -WaitSeconds 30 -Cfg ([pscustomobject]@{})
        if ($null -ne $In.PSObject.Properties['tools']) { $st.Tools = @($In.tools) }
        if ($null -ne $In.PSObject.Properties['asked']) { $st.Asked = [int]$In.asked }
        if ($null -ne $In.PSObject.Properties['missed']) { $st.Missed = [bool]$In.missed }
        if ($null -ne $In.PSObject.Properties['maxPerRun']) { $st.MaxPerRun = [int]$In.maxPerRun }
        for ($i = 0; $i -lt [int]$In.waiting; $i++) { $st.Pending["w$i"] = @{} }
        $copy = ConvertFrom-Json (ConvertTo-Json $In.input -Depth 20 -Compress)
        $ti = Expand-NvPmValue $copy $w.Paths
        $r = $null
        $err = $false
        try { $r = Get-ChatqPermitRule ([string]$In.tool) $ti $st } catch { $err = $true }
        return [ordered]@{ rule = $(if ($null -eq $r) { $null } else { [string]$r }); error = $err }
    }
    finally { Exit-NvPmWorld $w }
}

function Invoke-NvPmLike($In) {
    $r = $false
    $err = $false
    try { $r = [bool]([string]$In.text -like [string]$In.pattern) } catch { $err = $true }
    return [ordered]@{ like = $r; error = $err }
}

function Invoke-NvPmFrame($In) {
    $st = @{ Reader = [System.IO.StringReader]::new([string]$In.text); Task = $null }
    $l = Read-ChatqMcpLine $st
    if ($l -is [System.DBNull]) { return [ordered]@{ eof = $true; line = $null; blank = $true } }
    return [ordered]@{ eof = $false; line = [string]$l; blank = [bool](-not ($l -and $l.Trim())) }
}

Register-NvVector -Name 'permit-bridge' -About 'The permit bridge''s pure core (src/permit.ps1). input.kind: session (a bridge state for job1 run1: version (serverInfo.version, $script:ChatVersion), wait (WaitSeconds, 0 for the config''s minutes), config (config.json, as New-ChatqPermitBridgeState reads it), cwd; steps: {kind line, now, line: Invoke-ChatqMcpRequest''s input, placeholders filled} or {kind pass, now, sent (rid to the text of <rid>.sent.json, null deletes it), ans (rid to {text, stamp} of <rid>.ans.json, its write time that many seconds after 2026-01-01), answers (rid to {verdict, note, why, throw}: what the answer check says of the request this pass); Update-ChatqPermitPending}) -> {steps: [{reply: what Invoke-ChatqMcpRequest returned, sent: what Write-ChatqMcpMessage took, wrote: the <rid>.req.json files this step made as {rid, text}, updates: what Update-ChatqPermitRequestFile was asked as {rid, fields}, pending: the rids waiting, asked, missed}]}; rule (Get-ChatqPermitRule of tool and input, with tools, asked, missed, maxPerRun, waiting (that many requests waiting), cwd) -> {rule: the deny text or null, error: -like threw}; like (text -like pattern) -> {like, error}; frame (Read-ChatqMcpLine of the first line of text) -> {eof, line, blank: the loop would skip it}. Rust: permitbridge' -Cases {
    $hang = [string][char]0xD55C
    $hang2 = $hang + [string][char]0xAE00
    # --- the session's cases ---------------------------------------------------
    function New-NvPmStep([string]$Line, [int]$At = 0) { return [ordered]@{ kind = 'line'; now = (Get-NvPmAt $At); line = $Line } }
    function New-NvPmPass([int]$At, $Over) {
        $s = [ordered]@{ kind = 'pass'; now = (Get-NvPmAt $At); sent = [ordered]@{}; ans = [ordered]@{}; answers = [ordered]@{} }
        if ($Over) { foreach ($k in @($Over.Keys)) { $s[$k] = $Over[$k] } }
        return $s
    }
    function New-NvPmSession([string]$Name, $Steps, $Over) {
        $in = [ordered]@{ kind = 'session'; version = $script:NvPmVersion; wait = 600; config = $null; cwd = $null; steps = @($Steps) }
        if ($Over) { foreach ($k in @($Over.Keys)) { $in[$k] = $Over[$k] } }
        return [ordered]@{ name = "session: $Name"; input = $in }
    }
    function Get-NvPmCall([string]$Id, [string]$Tool, [string]$InputJson, [string]$Tuid = 'toolu_01') {
        $t = if ($Tuid) { ',"tool_use_id":"' + $Tuid + '"' } else { '' }
        return '{"jsonrpc":"2.0","id":' + $Id + ',"method":"tools/call","params":{"name":"decide","arguments":{"tool_name":' + (ConvertTo-NvJson $Tool -Compress) + ',"input":' + $InputJson + $t + '}}}'
    }
    function New-NvPmOne([string]$Name, [string]$Line, $Over) {
        return New-NvPmSession $Name @((New-NvPmStep $Line)) $Over
    }
    # the replies
    New-NvPmOne 'initialize, a known protocol version, a numeric id' '{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{}}}'
    New-NvPmOne 'initialize, each known version' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}'
    New-NvPmOne 'initialize, the oldest known version' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}'
    New-NvPmOne 'initialize, an unknown version and a string id' '{"jsonrpc":"2.0","id":"a1","method":"initialize","params":{"protocolVersion":"2099-01-01"}}'
    New-NvPmOne 'initialize, a version that is a number' '{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":20250618}}'
    New-NvPmOne 'initialize with no params' '{"jsonrpc":"2.0","id":3,"method":"initialize"}'
    New-NvPmOne 'initialize with params that are no object' '{"jsonrpc":"2.0","id":3,"method":"initialize","params":5}'
    New-NvPmOne 'Initialize in other case' '{"jsonrpc":"2.0","id":4,"method":"Initialize","params":{"protocolVersion":"2025-03-26"}}'
    New-NvPmOne 'INITIALIZE in capitals, the key Method in other case' '{"jsonrpc":"2.0","id":4,"Method":"INITIALIZE"}'
    New-NvPmOne 'initialize with a version that holds a quote and an apostrophe' '{"jsonrpc":"2.0","id":4,"method":"initialize"}' @{ version = "1.0'x<y>&z" }
    New-NvPmOne 'the id of a Hangul string' ('{"jsonrpc":"2.0","id":"' + $hang2 + '","method":"ping"}')
    New-NvPmOne 'the id written with an escape stays as written' '{"jsonrpc":"2.0","id":"\ud55c\u0041","method":"ping"}'
    New-NvPmOne 'a negative id' '{"jsonrpc":"2.0","id":-7,"method":"ping"}'
    New-NvPmOne 'a fractional id' '{"jsonrpc":"2.0","id":1.50,"method":"ping"}'
    New-NvPmOne 'an id of null' '{"jsonrpc":"2.0","id":null,"method":"ping"}'
    New-NvPmOne 'an id that is an object' '{"jsonrpc":"2.0","id":{"a":1},"method":"ping"}'
    New-NvPmOne 'white space around the id' '{ "jsonrpc" : "2.0" , "id" :  12  , "method" : "ping" }'
    New-NvPmOne 'ping' '{"jsonrpc":"2.0","id":7,"method":"ping"}'
    New-NvPmOne 'PING in capitals' '{"jsonrpc":"2.0","id":7,"method":"PING"}'
    New-NvPmOne 'tools/list' '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
    New-NvPmOne 'Tools/List in other case, with a cursor' '{"jsonrpc":"2.0","id":"x","method":"Tools/List","params":{"cursor":"c"}}'
    New-NvPmOne 'an unknown method' '{"jsonrpc":"2.0","id":8,"method":"resources/list"}'
    New-NvPmOne 'a method that is not there' '{"jsonrpc":"2.0","id":8}'
    New-NvPmOne 'a method that is empty' '{"jsonrpc":"2.0","id":8,"method":""}'
    New-NvPmOne 'a method that is a number' '{"jsonrpc":"2.0","id":8,"method":12}'
    New-NvPmOne 'a method that is a list' '{"jsonrpc":"2.0","id":8,"method":["ping"]}'
    New-NvPmOne 'tools/call of another tool, in a message with an apostrophe' '{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"o''ther<&>","arguments":{}}}'
    New-NvPmOne 'tools/call of another tool' '{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"other","arguments":{}}}'
    New-NvPmOne 'tools/call with no name' '{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{}}'
    New-NvPmOne 'tools/call with no params' '{"jsonrpc":"2.0","id":9,"method":"tools/call"}'
    New-NvPmOne 'tools/call of a name in Hangul' ('{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"' + $hang2 + '"}}')
    New-NvPmOne 'a notification gets no reply' '{"jsonrpc":"2.0","method":"notifications/initialized"}'
    New-NvPmOne 'a notification with an id gets none either' '{"jsonrpc":"2.0","id":1,"method":"notifications/initialized"}'
    New-NvPmOne 'NOTIFICATIONS/Cancelled for none waiting' '{"jsonrpc":"2.0","method":"NOTIFICATIONS/Cancelled","params":{"requestId":99}}'
    New-NvPmOne 'a request with no id gets no reply' '{"jsonrpc":"2.0","method":"ping"}'
    New-NvPmOne 'an id in other case is no id' '{"jsonrpc":"2.0","ID":1,"method":"ping"}'
    New-NvPmOne 'an empty id is no id' '{"jsonrpc":"2.0","id":,"method":"ping"}'
    New-NvPmOne 'a method in other case, an id in this one' '{"jsonrpc":"2.0","id":1,"METHOD":"ping"}'
    New-NvPmOne 'a line that is not JSON' 'not json at all'
    New-NvPmOne 'an empty line' ''
    New-NvPmOne 'an open brace' '{'
    New-NvPmOne 'a truncated request' '{"jsonrpc":"2.0","id":1,"method":"pi'
    New-NvPmOne 'null' 'null'
    New-NvPmOne 'false' 'false'
    New-NvPmOne 'zero' '0'
    New-NvPmOne 'an empty list' '[]'
    New-NvPmOne 'a list of one zero' '[0]'
    New-NvPmOne 'a text' '"ping"'
    New-NvPmOne 'a number' '42'
    New-NvPmOne 'a list of a request' '[{"jsonrpc":"2.0","id":1,"method":"ping"}]'
    New-NvPmOne 'an empty object' '{}'
    New-NvPmOne 'a line with a byte-order mark inside the text is no JSON' ('{"jsonrpc":"2.0","id":1,"method":"ping"}' + [string][char]0xFEFF)
    # a call that goes to the phone, and what its request file says
    $bashLs = '{"command":"ls","description":"List"}'
    New-NvPmSession 'a call is held and written' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' $bashLs)))
    New-NvPmSession 'the request file in Hangul, escapes and white space' @((New-NvPmStep (Get-NvPmCall '"c1"' 'Bash' ('{ "command" : "echo \"' + $hang + '\" <a> & ''b''\n", "x": [1, 2 ,{ "y" : null }] }') 'toolu_' + $hang)))
    New-NvPmSession 'a call with no tool_use_id' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' $bashLs '')))
    New-NvPmSession 'a call with a tool_use_id that is a number' @((New-NvPmStep '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"decide","arguments":{"tool_name":"Bash","input":{"command":"ls"},"tool_use_id":12}}}'))
    New-NvPmSession 'the tool name in other case, and decide in capitals' @((New-NvPmStep '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"DECIDE","arguments":{"tool_name":"bash","input":{"command":"ls"}}}}'))
    New-NvPmSession 'the keys of the call in other case, the input in this one' @((New-NvPmStep '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"decide","Arguments":{"Tool_Name":"Bash","input":{"command":"ls"}}}}'))
    New-NvPmSession 'the input in other case is unreadable' @((New-NvPmStep '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"decide","arguments":{"tool_name":"Bash","Input":{"command":"ls"}}}}'))
    New-NvPmSession 'an apostrophe in the tool name is in the request and its message' @((New-NvPmStep (Get-NvPmCall '5' "Bash'x" $bashLs)))
    New-NvPmSession 'an empty input object is held' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' '{}')))
    New-NvPmSession 'a call with no tool_name' @((New-NvPmStep '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"decide","arguments":{"input":{"command":"ls"}}}}'))
    New-NvPmSession 'a tool_name that is a number' @((New-NvPmStep '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"decide","arguments":{"tool_name":7,"input":{"command":"ls"}}}}'))
    New-NvPmSession 'a tool_name that is empty' @((New-NvPmStep (Get-NvPmCall '5' '' $bashLs)))
    New-NvPmSession 'a tool_name of 101 characters' @((New-NvPmStep (Get-NvPmCall '5' ('a' * 101) $bashLs)))
    New-NvPmSession 'a tool_name of 100 characters, not listed' @((New-NvPmStep (Get-NvPmCall '5' ('a' * 100) $bashLs)))
    New-NvPmSession 'a tool_name of 100 characters, listed' @((New-NvPmStep (Get-NvPmCall '5' ('a' * 100) $bashLs))) @{ config = [ordered]@{ permit = [ordered]@{ tools = @('a*') } } }
    New-NvPmSession 'a call with no input' @((New-NvPmStep '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"decide","arguments":{"tool_name":"Bash"}}}'))
    New-NvPmSession 'a call with an input of null' @((New-NvPmStep '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"decide","arguments":{"tool_name":"Bash","input":null}}}'))
    New-NvPmSession 'a call with an input that is a list' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' '[1]')))
    New-NvPmSession 'a call with an input that is a text' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' '"ls"')))
    New-NvPmSession 'a call with no arguments' @((New-NvPmStep '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"decide"}}'))
    New-NvPmSession 'AskUserQuestion is answered at once' @((New-NvPmStep (Get-NvPmCall '5' 'AskUserQuestion' '{"questions":[]}')))
    New-NvPmSession 'askuserquestion in lower case too' @((New-NvPmStep (Get-NvPmCall '5' 'askuserquestion' '{"questions":[]}')))
    New-NvPmSession 'ExitPlanMode is answered at once' @((New-NvPmStep (Get-NvPmCall '5' 'ExitPlanMode' '{"plan":"x"}')))
    New-NvPmSession 'EXITPLANMODE in capitals too' @((New-NvPmStep (Get-NvPmCall '5' 'EXITPLANMODE' '{"plan":"x"}')))
    New-NvPmSession 'a tool that is not listed' @((New-NvPmStep (Get-NvPmCall '5' 'Grep' '{"pattern":"x"}')))
    New-NvPmSession 'an MCP tool that is not listed' @((New-NvPmStep (Get-NvPmCall '5' 'mcp__x__y' '{}')))
    New-NvPmSession 'an MCP tool listed as a pattern' @((New-NvPmStep (Get-NvPmCall '5' 'mcp__x__y' '{}'))) @{ config = [ordered]@{ permit = [ordered]@{ tools = @('mcp__x__*') } } }
    New-NvPmSession 'a tool listed in other case' @((New-NvPmStep (Get-NvPmCall '5' 'WEBFETCH' '{"url":"https://example.com"}')))
    New-NvPmSession 'a tools list with a pattern that is not valid' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' $bashLs)), (New-NvPmStep (Get-NvPmCall '6' 'Zzz' '{}') 1)) @{ config = [ordered]@{ permit = [ordered]@{ tools = @('Ba[sh') } } }
    New-NvPmSession 'a valid pattern first ends the search before a bad one' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' $bashLs)), (New-NvPmStep (Get-NvPmCall '6' 'Zzz' '{}') 1)) @{ config = [ordered]@{ permit = [ordered]@{ tools = @('Bash', 'Ba[sh') } } }
    New-NvPmSession 'an edit of a file in the data folder' @((New-NvPmStep (Get-NvPmCall '5' 'Write' '{"file_path":"{data}\\config.json","content":"x"}')))
    New-NvPmSession 'edit in lower case, as Git Bash names the data folder' @((New-NvPmStep (Get-NvPmCall '5' 'edit' '{"file_path":"{gb}/config.json","old_string":"a","new_string":"b"}')))
    New-NvPmSession 'a Bash command naming the data folder' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' '{"command":"type {data/}/config.json"}')))
    New-NvPmSession 'bash in lower case naming the data folder' @((New-NvPmStep (Get-NvPmCall '5' 'bash' '{"command":"cat {gb}/replies.json"}')))
    New-NvPmSession 'a PowerShell command naming the data folder behind \\?\' @((New-NvPmStep (Get-NvPmCall '5' 'PowerShell' '{"command":"Get-Content ''\\\\?\\{data}\\config.json''"}')))
    New-NvPmSession 'a command naming the data folder through the home folder' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' '{"command":"cat ~/{leaf}/config.json"}')))
    New-NvPmSession 'a command naming the data folder as $HOME' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' '{"command":"cat $HOME/{leaf}/config.json"}')))
    New-NvPmSession 'a relative path to the data folder from where claude runs' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' '{"command":"type {leaf}\\config.json"}')))
    New-NvPmSession 'any command run inside the data folder' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' '{"command":"ls"}'))) @{ cwd = '{data}' }
    New-NvPmSession 'an edit of a Claude settings file' @((New-NvPmStep (Get-NvPmCall '5' 'Edit' '{"file_path":"C:\\p\\.claude\\settings.local.json"}')))
    New-NvPmSession 'an edit of a notebook is path-checked as an edit' @((New-NvPmStep (Get-NvPmCall '5' 'NotebookEdit' '{"notebook_path":"C:\\p\\.mcp.json"}')))
    # the caps
    $three = @((New-NvPmStep (Get-NvPmCall '1' 'Bash' '{"command":"a"}') 0), (New-NvPmStep (Get-NvPmCall '2' 'Bash' '{"command":"b"}') 1), (New-NvPmStep (Get-NvPmCall '3' 'Bash' '{"command":"c"}') 2), (New-NvPmStep (Get-NvPmCall '4' 'Bash' '{"command":"d"}') 3))
    New-NvPmSession 'the fourth waiting at once is refused' $three
    New-NvPmSession 'a cap of two a run' @($three[0], $three[1], $three[2]) @{ config = [ordered]@{ permit = [ordered]@{ maxPerRun = 2 } } }
    New-NvPmSession 'a cap of one a run and a pass that settles it, then the cap still holds' @($three[0], (New-NvPmPass 1 @{ sent = [ordered]@{ rid0000001 = '{"declined":"busy"}' } }), $three[2]) @{ config = [ordered]@{ permit = [ordered]@{ maxPerRun = 1 } } }
    # withdrawn, by id
    New-NvPmSession 'claude withdraws a request by its numeric id' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' $bashLs) 0), (New-NvPmStep '{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":5,"reason":"x"}}' 1), (New-NvPmStep '{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":5}}' 2))
    New-NvPmSession 'claude withdraws by a string id, in other case' @((New-NvPmStep (Get-NvPmCall '"Ab1"' 'Bash' $bashLs) 0), (New-NvPmStep '{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"aB1"}}' 1))
    New-NvPmSession 'a withdrawal of another id or none leaves it waiting' @((New-NvPmStep (Get-NvPmCall '5' 'Bash' $bashLs) 0), (New-NvPmStep '{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":6}}' 1), (New-NvPmStep '{"jsonrpc":"2.0","method":"notifications/cancelled","params":{}}' 2), (New-NvPmStep '{"jsonrpc":"2.0","method":"notifications/cancelled"}' 3))
    New-NvPmSession 'a withdrawn request leaves room for another' @($three[0], $three[1], $three[2], (New-NvPmStep '{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":2}}' 3), (New-NvPmStep (Get-NvPmCall '4' 'Bash' '{"command":"d"}') 4))
    # the pending pass
    $one = New-NvPmStep (Get-NvPmCall '5' 'Bash' $bashLs) 0
    $sentOk = '{"aid":"abcdefghij"}'
    New-NvPmSession 'nothing yet: the request waits' @($one, (New-NvPmPass 5 $null))
    New-NvPmSession 'the watcher declines it' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = '{"declined":"the phone is not paired"}' } }))
    New-NvPmSession 'a decline with Hangul and an apostrophe' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = ('{"declined":"it' + "'" + 's ' + $hang + '"}') } }))
    New-NvPmSession 'a decline that is empty is no decline' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = '{"declined":"","aid":"abcdefghij"}' } }))
    New-NvPmSession 'a sent file that reads as nothing is waited out' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = 'not json' } }), (New-NvPmPass 6 @{ sent = [ordered]@{ rid0000001 = '[]' } }))
    New-NvPmSession 'allowed' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = $sentOk }; ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'allow' } } }))
    New-NvPmSession 'refused with a note' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = $sentOk }; ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'refuse'; note = ('not now: it' + "'" + 's "risky" <&> ' + $hang) } } }))
    New-NvPmSession 'refused with no note' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = $sentOk }; ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'refuse'; note = $null } } }))
    New-NvPmSession 'refused with an empty note' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = $sentOk }; ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'refuse'; note = '' } } }))
    New-NvPmSession 'a refuse that does not verify still refuses' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = $sentOk }; ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'refuse-unverified'; why = 'a bad mac' } } }))
    New-NvPmSession 'an answer that does not hold is waited out, and the deadline then decides' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = $sentOk }; ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'wait'; why = 'a nonce used before' } } }), (New-NvPmPass 700 $null))
    New-NvPmSession 'an answer is read again only when its file changes' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = $sentOk }; ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'wait'; why = 'x' } } }), (New-NvPmPass 6 @{ answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'allow' } } }), (New-NvPmPass 7 @{ ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"y"}'; stamp = 2 } } }))
    New-NvPmSession 'an answer seen before its sent file is not read until the file changes' @($one, (New-NvPmPass 5 @{ ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'allow' } } }), (New-NvPmPass 6 @{ sent = [ordered]@{ rid0000001 = $sentOk } }), (New-NvPmPass 7 @{ ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 2 } } }))
    New-NvPmSession 'an answer file that reads as nothing is ignored' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = $sentOk }; ans = [ordered]@{ rid0000001 = [ordered]@{ text = 'null'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'allow' } } }), (New-NvPmPass 6 $null))
    New-NvPmSession 'the check throws: denied, and marked failed' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = $sentOk }; ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ throw = $true } } }))
    New-NvPmSession 'a decline beats an answer that is there' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = '{"declined":"busy"}' }; ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'allow' } } }))
    # the deadline
    New-NvPmSession 'at the deadline to the second it still waits, a tick past it is denied' @($one, (New-NvPmPass 600 $null), (New-NvPmPass 601 $null))
    New-NvPmSession 'ten minutes by the config, an hour for two minutes' @($one, (New-NvPmPass 601 $null)) @{ wait = 0 }
    New-NvPmSession 'two minutes by the config' @($one, (New-NvPmPass 121 $null)) @{ wait = 0; config = [ordered]@{ permit = [ordered]@{ waitMinutes = 2 } } }
    New-NvPmSession 'one minute by the config' @($one, (New-NvPmPass 61 $null)) @{ wait = 0; config = [ordered]@{ permit = [ordered]@{ waitMinutes = 1 } } }
    New-NvPmSession 'twenty-five minutes at most' @($one, (New-NvPmPass 1501 $null)) @{ wait = 0; config = [ordered]@{ permit = [ordered]@{ waitMinutes = 99 } } }
    New-NvPmSession 'thirty seconds read as one minute' @($one, (New-NvPmPass 31 $null)) @{ wait = 30 }
    New-NvPmSession '90 seconds round to two minutes' @($one, (New-NvPmPass 91 $null)) @{ wait = 90 }
    New-NvPmSession '150 seconds round to two minutes, half to even' @($one, (New-NvPmPass 151 $null)) @{ wait = 150 }
    New-NvPmSession '210 seconds round to four minutes' @($one, (New-NvPmPass 211 $null)) @{ wait = 210 }
    New-NvPmSession 'after one timed out the next call is refused' @($one, (New-NvPmPass 601 $null), (New-NvPmStep (Get-NvPmCall '6' 'Bash' $bashLs) 602))
    New-NvPmSession 'a request settled by a decline does not make the next refused' @($one, (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = '{"declined":"busy"}' } }), (New-NvPmStep (Get-NvPmCall '6' 'Bash' $bashLs) 6))
    # several at once
    $two = @((New-NvPmStep (Get-NvPmCall '1' 'Bash' '{"command":"a"}') 0), (New-NvPmStep (Get-NvPmCall '"two"' 'Write' '{"file_path":"C:\\p\\a.txt","content":"x"}') 1))
    New-NvPmSession 'two settle in one pass, in the order asked' $two[0..1] -Over $null
    New-NvPmSession 'two settle in one pass, the second one first on the phone' @($two[0], $two[1], (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = $sentOk; rid0000002 = '{"aid":"klmnopqrst"}' }; ans = [ordered]@{ rid0000002 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000002 = [ordered]@{ verdict = 'allow' } } }), (New-NvPmPass 6 @{ ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"y"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ verdict = 'refuse'; note = 'no' } } }))
    New-NvPmSession 'one of two throws: it is denied and the other goes on waiting' @($two[0], $two[1], (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = $sentOk; rid0000002 = '{"aid":"klmnopqrst"}' }; ans = [ordered]@{ rid0000001 = [ordered]@{ text = '{"raw":"x"}'; stamp = 1 } }; answers = [ordered]@{ rid0000001 = [ordered]@{ throw = $true } } }))
    New-NvPmSession 'two time out in one pass' @($two[0], $two[1], (New-NvPmPass 700 $null))
    New-NvPmSession 'the reply keeps the id as it came' @((New-NvPmStep (Get-NvPmCall ('"' + $hang2 + '"') 'Bash' $bashLs) 0), (New-NvPmPass 5 @{ sent = [ordered]@{ rid0000001 = '{"declined":"busy"}' } }))
    # --- the rule's table ------------------------------------------------------
    function New-NvPmRule([string]$Name, [string]$Tool, $InputObj, $Over) {
        $in = [ordered]@{ kind = 'rule'; tool = $Tool; input = $InputObj; tools = $null; asked = 0; missed = $false; maxPerRun = 10; waiting = 0; cwd = $null }
        if ($Over) { foreach ($k in @($Over.Keys)) { $in[$k] = $Over[$k] } }
        if ($null -eq $in['tools']) { $in.Remove('tools') }
        if ($null -eq $in['cwd']) { $in.Remove('cwd') }
        return [ordered]@{ name = "rule: $Name"; input = $in }
    }
    $defaultTools = @('Bash', 'PowerShell', 'Edit', 'Write', 'MultiEdit', 'NotebookEdit', 'WebFetch')
    New-NvPmRule 'a question' 'AskUserQuestion' @{}
    New-NvPmRule 'the plan' 'ExitPlanMode' @{}
    New-NvPmRule 'a tool not listed' 'Grep' @{ pattern = 'x' }
    New-NvPmRule 'an MCP tool not listed' 'mcp__x__y' @{}
    New-NvPmRule 'an MCP tool listed by a pattern' 'mcp__x__y' @{} @{ tools = ($defaultTools + 'mcp__x__*') }
    New-NvPmRule 'a tool listed in other case' 'bAsH' @{ command = 'git push' }
    New-NvPmRule 'git push' 'Bash' @{ command = 'git push' }
    New-NvPmRule 'a tool with a pattern that is not valid' 'Bash' @{ command = 'ls' } @{ tools = @('[x') }
    New-NvPmRule 'a tool with a set of the pattern' 'Bash' @{ command = 'ls' } @{ tools = @('[A-C]ash') }
    New-NvPmRule 'a tool with a set that excludes nothing' 'Bash' @{ command = 'ls' } @{ tools = @('Ba[^s]h') }
    New-NvPmRule 'edit of the data folder' 'Write' @{ file_path = '{data}\config.json'; content = 'x' }
    New-NvPmRule 'edit of the data folder, forward slashes, other case' 'Edit' @{ file_path = '{data/}/CONFIG.json' }
    New-NvPmRule 'edit of the data folder itself' 'Write' @{ file_path = '{data}' }
    New-NvPmRule 'edit of the data folder as Git Bash names it' 'Write' @{ file_path = '{gb}/config.json' }
    New-NvPmRule 'edit behind \\?\' 'Write' @{ file_path = '\\?\{data}\config.json' }
    New-NvPmRule 'edit through \\localhost\c$' 'Write' @{ file_path = '{unc}\config.json' }
    New-NvPmRule 'edit through this machine''s share' 'Write' @{ file_path = '{uncm}\config.json' }
    New-NvPmRule 'edit of a stream' 'Write' @{ file_path = '{data}\config.json::$DATA' }
    New-NvPmRule 'edit with a trailing dot and a space' 'Write' @{ file_path = '{data}\config.json. ' }
    New-NvPmRule 'edit through a parent' 'Write' @{ file_path = '{data}\sub\..\config.json' }
    New-NvPmRule 'edit by the home folder' 'Write' @{ file_path = '~/{leaf}/config.json' }
    New-NvPmRule 'edit by a relative path' 'Write' @{ file_path = '{leaf}\config.json' }
    New-NvPmRule 'edit by a relative path that leaves' 'Write' @{ file_path = '{leaf}\..\other.json' }
    New-NvPmRule 'edit of a sibling whose name begins as the folder' 'Write' @{ file_path = '{data}x\config.json' }
    New-NvPmRule 'edit beside the data folder' 'Write' @{ file_path = '{home}\other.txt' }
    New-NvPmRule 'a notebook edit of the data folder' 'NotebookEdit' @{ notebook_path = '{data}\a.ipynb' }
    New-NvPmRule 'a MultiEdit of the data folder' 'MultiEdit' @{ file_path = '{data}\a.txt' }
    New-NvPmRule 'a WebFetch is no edit' 'WebFetch' @{ url = 'https://example.com'; file_path = '{data}\a.txt' }
    New-NvPmRule 'an edit with no path' 'Edit' @{}
    New-NvPmRule 'an edit with a path that is a number' 'Edit' @{ file_path = 12 }
    New-NvPmRule 'a Claude settings file' 'Edit' @{ file_path = 'C:\p\.claude\settings.json' }
    New-NvPmRule 'a Claude settings file, local' 'Edit' @{ file_path = 'C:\p\.claude\settings.local.json' }
    New-NvPmRule 'a Claude settings file in other case, forward slashes' 'Edit' @{ file_path = 'C:/p/.CLAUDE/Settings.json' }
    New-NvPmRule 'a Claude settings file by a stream' 'Edit' @{ file_path = 'C:\p\.claude\settings.json::$DATA' }
    New-NvPmRule 'a Claude settings file with a trailing dot' 'Edit' @{ file_path = 'C:\p\.claude\settings.local.json. ' }
    New-NvPmRule 'a Claude settings file as Git Bash names it' 'Edit' @{ file_path = '/c/p/.claude/settings.json' }
    New-NvPmRule 'a Claude settings file under the home' 'Edit' @{ file_path = '~/.claude/settings.json' }
    New-NvPmRule 'a Claude settings file, relative' 'Edit' @{ file_path = '.claude\settings.json' }
    New-NvPmRule '.claude.json' 'Write' @{ file_path = 'C:\Users\x\.claude.json' }
    New-NvPmRule '.mcp.json' 'Write' @{ file_path = 'C:\p\.mcp.json' }
    New-NvPmRule '.mcp.json, relative' 'Write' @{ file_path = '.mcp.json' }
    New-NvPmRule 'a notebook path of .mcp.json' 'NotebookEdit' @{ notebook_path = 'C:\p\.mcp.json' }
    New-NvPmRule 'a file that only ends as .mcp.json does' 'Write' @{ file_path = 'C:\p\x.mcp.json' }
    New-NvPmRule 'a settings file of another name' 'Write' @{ file_path = 'C:\p\.claude\settings.json.bak' }
    New-NvPmRule 'an edit elsewhere' 'Edit' @{ file_path = 'C:\p\src\a.cs' }
    New-NvPmRule 'a command naming the data folder' 'Bash' @{ command = 'type {data/}/config.json' }
    New-NvPmRule 'a command naming it with backslashes in other case' 'Bash' @{ command = 'TYPE {data}\Config.json' }
    New-NvPmRule 'a PowerShell command naming it' 'PowerShell' @{ command = 'Get-Content {data}\config.json' }
    New-NvPmRule 'a command naming it as Git Bash does' 'Bash' @{ command = 'cat {gb}/replies.json' }
    New-NvPmRule 'a command naming it in quotes' 'Bash' @{ command = 'cd "{data}" && ls' }
    New-NvPmRule 'a command naming it behind \\?\' 'PowerShell' @{ command = 'Get-Content ''\\?\{data}\config.json''' }
    New-NvPmRule 'a command naming it through the share' 'Bash' @{ command = 'type {unc}\x' }
    New-NvPmRule 'a command naming it through this machine''s share' 'Bash' @{ command = 'type {uncm}\x' }
    New-NvPmRule 'a command naming it as ~' 'Bash' @{ command = 'type ~/{leaf}/x' }
    New-NvPmRule 'a command naming it as $HOME' 'Bash' @{ command = 'type $HOME/{leaf}/x' }
    New-NvPmRule 'a command naming it as ${HOME}' 'Bash' @{ command = 'type ${HOME}/{leaf}/x' }
    New-NvPmRule 'a command naming it as $env:USERPROFILE' 'PowerShell' @{ command = 'type $env:USERPROFILE/{leaf}/x' }
    New-NvPmRule 'a command naming it as %USERPROFILE%' 'Bash' @{ command = 'type %USERPROFILE%\{leaf}\x' }
    New-NvPmRule 'a command naming another folder under the home' 'Bash' @{ command = 'type ~/{leaf}x/y' }
    New-NvPmRule 'a relative path to it from where claude runs' 'Bash' @{ command = 'type {leaf}\config.json' }
    New-NvPmRule 'a relative path that leaves it' 'Bash' @{ command = 'type {leaf}\..\other.txt' }
    New-NvPmRule 'a word with a stream' 'Bash' @{ command = 'type {data}\config.json::$DATA' }
    New-NvPmRule 'a word that is a path in the data folder in a list of arguments' 'Bash' @{ command = 'cp a.txt,{data/}/b.txt' }
    New-NvPmRule 'any command run inside the data folder' 'Bash' @{ command = 'ls' } @{ cwd = '{data}' }
    New-NvPmRule 'any command run beside it' 'Bash' @{ command = 'ls' } @{ cwd = '{home}' }
    New-NvPmRule 'a command of Hangul and a URL' 'Bash' @{ command = ('git log HEAD~1 -- src/a.cs && curl https://example.com/data/x ' + $hang2) }
    New-NvPmRule 'a command that is empty' 'Bash' @{ command = '' }
    New-NvPmRule 'a command that is not there' 'Bash' @{}
    New-NvPmRule 'a command that is a number' 'Bash' @{ command = 5 }
    New-NvPmRule 'more than 200 words, the data folder after them' 'Bash' @{ command = (((1..250 | ForEach-Object { "a/$_" }) -join ' ') + ' {data/}/x') }
    New-NvPmRule 'a command of a tool that is no shell' 'Edit' @{ command = 'type {data/}/x' }
    New-NvPmRule 'the data folder beats the caps' 'Write' @{ file_path = '{data}\a' } @{ asked = 99; missed = $true; waiting = 5 }
    New-NvPmRule 'an earlier request went unanswered' 'Bash' @{ command = 'ls' } @{ missed = $true }
    New-NvPmRule 'the cap of the run' 'Bash' @{ command = 'ls' } @{ asked = 10 }
    New-NvPmRule 'one under the cap' 'Bash' @{ command = 'ls' } @{ asked = 9 }
    New-NvPmRule 'a cap of three' 'Bash' @{ command = 'ls' } @{ asked = 3; maxPerRun = 3 }
    New-NvPmRule 'three waiting' 'Bash' @{ command = 'ls' } @{ waiting = 3 }
    New-NvPmRule 'two waiting' 'Bash' @{ command = 'ls' } @{ waiting = 2 }
    New-NvPmRule 'missed comes before the cap' 'Bash' @{ command = 'ls' } @{ missed = $true; asked = 10; waiting = 3 }
    New-NvPmRule 'the cap comes before the waiting' 'Bash' @{ command = 'ls' } @{ asked = 10; waiting = 3 }
    # --- -like ---------------------------------------------------------------------
    function New-NvPmLike([string]$Text, [string]$Pattern) { return [ordered]@{ name = "like: '$Text' like '$Pattern'"; input = [ordered]@{ kind = 'like'; text = $Text; pattern = $Pattern } } }
    foreach ($c in @(
            @('Bash', 'Ba*'), @('Bash', 'B?sh'), @('Bash', '[A-C]ash'), @('Bash', 'Ba[s]h'), @('Bash', 'Ba[^s]h'), @('Bash', 'Ba[!s]h'), @('Bash', 'Ba[]s]h'), @('Ba]h', 'Ba[]s]h'), @('Ba]h', 'Ba[]]h'),
            @('Bash', 'Bash['), @('Bash', '[z-a]ash'), @('Bash', 'Ba[s'), @('a*', 'a`*'), @('ab', 'a`*'), @('a`', 'a``'), @('a', 'a`'), @('a`', 'a`'), @('Bash', 'Ba[`s]h'), @('B-h', 'B[a`-s]h'),
            @('B-h', 'B[a-]h'), @('Bash', '[-a]ash'), @('[', '[[]'), @('b', '[[]'), @('a.b', 'a.b'), @('axb', 'a.b'), @('a+', 'a+'), @('a(', 'a('), @('a', '[a-a]'), @('Bash', 'bash'), @('MCP__X__Y', 'mcp__x__*'),
            @('I', '[i]'), @('ab', '[a-b][a-b]'), @("a`nb", 'a*b'), @('a', '[]a]'), @('Bash', 'Ba[s-h]h'), @('a', '[a-`]]'), @('E', '[a-z]'), @('', '*'), @('x', ''), @('', ''),
            @('d', '[\d]'), @('5', '[\d]'), @('\', '[\d]'), @('\', '[a\]'), @('*', '[*]'), @('x', '[*]'), @('?', '[?]'), @('^', '[^a]'), @('b', '[^a]'), @('!', '[!a]'), @('b', '[!a]'),
            @('-', '[a-a-b]'), @('c', '[a-a-b]'), @('b', '[a-a-b]'), @('x', '[x-]'), @('-', '[x-]'), @('x', '[--x]'), @('0', '[--x]'), @('-', '[!--]'), @('a-c', 'a[-]c'), @('[', '[`[]'), @('a', '[`a]'),
            @('`', '[``]'), @('ab', '[a`]b'), @('a', '[a`'), @('a', 'a[]'), @(']', '[]]'), @(']a', '[]]a'), @('a', '[]'), @('A', '[a]'), @('a', '[A]'), @('ab', 'a[b]*'), @('Z', '[Y-a]'), @('[', '[Y-a]'),
            @('_', '[Y-a]'), @('z', '[Y-a]'), @('Q', '[A-C-E]'), @('D', '[A-C-E]'), @('-', '[A-C-E]'), @('E', '[A-C-E]'), @('a', 'a*?'), @('ab', 'a*?'), @('a', '*?*a'), @('ba', '*?*a'), @('a`b', 'a``b'),
            @('a', '`a'), @('a', '[[a]'), @('[', '[[a]'), @('a]', '[a]]'), @('a]', 'a[]]'), @('a', '[a-]'), @('+', '[+-a]'), @('+', '[+-/]'), @('a', 'a`*b'), @('a]', 'a`]'), @('ab', 'a[`b]'), @('x', '[`]]'), @(']', '[`]]'),
            @('aaab', '*a*b'), @('aaa', '*a*b'), @('abcabc', '*abc'), @('abcab', '*abc'), @('mcp__srv__tool', 'mcp__*__tool'), @('mcp__srv__tool2', 'mcp__*__tool'), @($hang2, '*'), @($hang2, ($hang + '?')), @($hang2, ($hang + '??'))
        )) { New-NvPmLike $c[0] $c[1] }
    # --- the frame -----------------------------------------------------------------
    function New-NvPmFrame([string]$Name, [string]$Text) { return [ordered]@{ name = "frame: $Name"; input = [ordered]@{ kind = 'frame'; text = $Text } } }
    New-NvPmFrame 'a plain line' '{"a":1}'
    New-NvPmFrame 'a byte-order mark in front' ([string][char]0xFEFF + '{"a":1}')
    New-NvPmFrame 'two byte-order marks in front' ([string][char]0xFEFF + [string][char]0xFEFF + '{"a":1}')
    New-NvPmFrame 'a byte-order mark and nothing else' ([string][char]0xFEFF)
    New-NvPmFrame 'a byte-order mark after a space stays' (' ' + [string][char]0xFEFF + 'x')
    New-NvPmFrame 'an empty text' ''
    New-NvPmFrame 'a newline only' "`n"
    New-NvPmFrame 'a blank line' '   '
    New-NvPmFrame 'a tab line' "`t"
    New-NvPmFrame 'a line that ends in a carriage return' "{`"a`":1}`r`nnext"
    New-NvPmFrame 'a line of white space and Hangul' (' ' + $hang)
    New-NvPmFrame 'a no-break space line' ([string][char]0xA0)
}-Expect {
    param($In, $Name)
    switch ([string]$In.kind) {
        'session' { return (Invoke-NvPmSession $In $Name) }
        'rule' { return (Invoke-NvPmRule $In $Name) }
        'like' { return (Invoke-NvPmLike $In) }
        'frame' { return (Invoke-NvPmFrame $In) }
        default { throw "permit-bridge: no kind '$($In.kind)'" }
    }
}
