# tests/vectors/permit-run.ps1: native/vectors/permit-run.json.
# The permit run of src/permit.ps1 as a
# run's start and end use it: Get-ChatqPermitConfig, Test-ChatqPermitReady,
# Get-ChatqPermitDataRule, Get-ChatqPermitLaunch, New-ChatqPermitRun (its
# folder, mcp.json and settings.json byte for byte) and Close-ChatqPermitRun
# (its answer, replies.json and replies.log). Read by
# native/crates/chatq-core/tests/permit_run_vectors.rs, which gives
# chatq_core::permitrun the same inputs.
#
# Run for real, over a sandbox data/ and config.json: all of it. Stubbed
# (answers scripted, calls recorded): Find-ChatqExe and Get-ChatqCliVersion
# (the case's exe and version), New-ChatqRandomName (the run id the case
# names) and Save-ChatqJob (the job write New-ChatqPermitRun makes, whose
# fields are recorded).
#
# Three places are the machine's, and are masked out of every answer: the
# case's data folder (%D%), the Documents folder the bridge's module path is
# built from (%DOCS%, and in a file its JSON-escaped form: the Rust runner
# reads the same known folder), and the encoded command of the bridge's
# launch (%ENC%; the answer gives the decoded command, masked, and whether
# the base64 decodes to it). The data folder's permission rule is %RULE%.
# The generator refuses a checkout whose data folder holds a single quote,
# which would double inside the command.

function Enter-NvPermitEnv($Env) {
    # the environment names Get-ChatqPermitLaunch reads, as the case says
    # (null for unset), put aside; what Exit-NvPermitEnv puts back
    $aside = @{}
    foreach ($n in 'SystemRoot', 'USERPROFILE', 'APPDATA', 'LOCALAPPDATA', 'ProgramFiles') {
        $aside[$n] = [Environment]::GetEnvironmentVariable($n)
        $v = if ($null -ne $Env -and $null -ne $Env.PSObject.Properties[$n]) { $Env.$n } else { $aside[$n] }
        [Environment]::SetEnvironmentVariable($n, $(if ($null -eq $v) { $null } else { [string]$v }))
    }
    return $aside
}

function Exit-NvPermitEnv($Aside) {
    foreach ($n in @($Aside.Keys)) { [Environment]::SetEnvironmentVariable($n, $(if ($null -eq $Aside[$n]) { $null } else { [string]$Aside[$n] })) }
}

function Hide-NvPermit([string]$Text, [string]$Data, [string]$Docs, [string]$Root) {
    # the machine's places out of a text; each folder as written raw and as a
    # JSON string holds it. $Root (a native launch's --root, the folder above
    # the data folder) is %R%, after the data folder
    if ($null -eq $Text) { return $null }
    $esc = { param($s) $j = (ConvertTo-Json -InputObject $s); $j.Substring(1, $j.Length - 2) }
    $t = $Text.Replace((& $esc $Data), '%D%').Replace($Data, '%D%')
    if ($Docs) { $t = $t.Replace((& $esc $Docs), '%DOCS%').Replace($Docs, '%DOCS%') }
    if ($Root) { $t = $t.Replace((& $esc $Root), '%R%').Replace($Root, '%R%') }
    return $t
}

function Get-NvPermitCfg {
    # a config.json that is ready to ask the phone: permit on, a paired
    # phone with a topic, and Join
    return [ordered]@{
        permit = [ordered]@{ on = $true }
        reply = [ordered]@{
            on = $true
            topic = [ordered]@{ value = 'topic-one'; protected = $false }
            key = [ordered]@{ value = 'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8'; protected = $false }
        }
        join = [ordered]@{ apiKey = 'k1'; device = 'd1' }
    }
}

function Get-NvPermitJob($More) {
    $j = [ordered]@{ provider = 'claude'; mode = 'default'; modeAtQueue = $null; permitOff = $null }
    if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
    return $j
}

function Write-NvPermitConfig($In) {
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $script:ChatqConfigPath) -Force
    $text = if ($null -ne $In.PSObject.Properties['configText']) { [string]$In.configText } else { ConvertTo-NvJson $In.config }
    [System.IO.File]::WriteAllText($script:ChatqConfigPath, $text, $script:NvUtf8)
}

function Read-NvPermitLines([string]$Name) {
    $p = Join-Path $script:ChatqLogDir $Name
    if (-not (Test-Path -LiteralPath $p)) { return @() }
    return @([IO.File]::ReadAllLines($p, $script:NvUtf8) | ForEach-Object { $_ -replace '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '' })
}

function Test-NvPermitData([string]$Data) {
    if ($Data -match "['\u2018\u2019\u201a\u201b]") { throw "the permit-run vector needs a data folder with no single quote: $Data" }
}

function Enter-NvPermitEngine($In) {
    # the hooks' engine for a case (native/SPEC.md 5.5.4): PowerShell, unless
    # the case says native - then a file at <data>\chatqd-under-test.exe is
    # the binary, CHATQ_CHATQD names it and ChatRoot is the folder above the
    # data folder, which the answer masks as %R%. Put back by Exit-NvPermitEngine.
    $aside = @{ Hooks = $env:CHATQ_ENGINE_HOOKS; Chatqd = $env:CHATQ_CHATQD; Root = $script:ChatRoot }
    if ($In.native) {
        $exe = Join-Path $script:ChatqData 'chatqd-under-test.exe'
        $null = New-Item -ItemType Directory -Path $script:ChatqData -Force
        [IO.File]::WriteAllText($exe, 'not a real binary', $script:NvUtf8)
        $env:CHATQ_ENGINE_HOOKS = 'native'
        $env:CHATQ_CHATQD = $exe
        $script:ChatRoot = Split-Path $script:ChatqData -Parent
    }
    else {
        $env:CHATQ_ENGINE_HOOKS = 'ps'
        Remove-Item env:CHATQ_CHATQD -EA SilentlyContinue
    }
    return $aside
}

function Exit-NvPermitEngine($Aside) {
    foreach ($p in @(@('CHATQ_ENGINE_HOOKS', 'Hooks'), @('CHATQ_CHATQD', 'Chatqd'))) { [Environment]::SetEnvironmentVariable($p[0], $Aside[$p[1]]) }
    $script:ChatRoot = $Aside.Root
}

function Get-NvPermitLaunchView($L, [string]$Data, [string]$Docs) {
    # a launch as the answer holds it: the encoded command checked and left
    # out, every path of the machine masked. A native launch has none: its
    # arguments all show, with the folder above the data folder as %R%
    $argv = @($L.Args)
    $envs = [ordered]@{}
    foreach ($k in @($L.Env.Keys)) { $envs[[string]$k] = Hide-NvPermit ([string]$L.Env[$k]) $Data $Docs }
    if (-not $L.Command) {
        $root = Split-Path $Data -Parent
        return [ordered]@{
            exe = (Hide-NvPermit ([string]$L.Exe) $Data $Docs $root)
            args = @(foreach ($a in $argv) { Hide-NvPermit ([string]$a) $Data $Docs $root })
            encodedOk = $true
            env = $envs
            command = ''
        }
    }
    $enc = [string]$argv[-1]
    $decoded = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($enc))
    $shown = @(for ($i = 0; $i -lt $argv.Count - 1; $i++) { Hide-NvPermit ([string]$argv[$i]) $Data $Docs })
    $shown += '%ENC%'
    return [ordered]@{
        exe = (Hide-NvPermit ([string]$L.Exe) $Data $Docs)
        args = $shown
        encodedOk = ($decoded -ceq [string]$L.Command)
        env = $envs
        command = (Hide-NvPermit ([string]$L.Command) $Data $Docs)
    }
}

function Invoke-NvPermitConfig($In, [string]$Case) {
    $null = Enter-NvData $Case
    Write-NvPermitConfig $In
    $pc = Get-ChatqPermitConfig
    return [ordered]@{
        on = [bool]$pc.On; waitMinutes = [int]$pc.WaitMinutes
        tools = @($pc.Tools | ForEach-Object { [string]$_ }); maxPerRun = [int]$pc.MaxPerRun
    }
}

function Invoke-NvPermitReady($In, [string]$Case) {
    $prCalls = [System.Collections.Generic.List[string]]::new()
    function Find-ChatqExe { param([string]$Provider) $prCalls.Add("exe $Provider"); $In.exe }
    function Get-ChatqCliVersion { param([string]$Exe, [switch]$Fresh) $prCalls.Add('version'); $In.version }
    $null = Enter-NvData $Case
    Write-NvPermitConfig $In
    $job = [pscustomobject]$In.job
    $r = Test-ChatqPermitReady $null $job
    return [ordered]@{ ok = [bool]$r.Ok; why = $(if ($null -eq $r.Why) { $null } else { [string]$r.Why }); calls = @($prCalls) }
}

function Invoke-NvPermitRule($In) {
    return [ordered]@{ rule = (Get-ChatqPermitDataRule ([string]$In.path)) }
}

function Invoke-NvPermitLaunch($In, [string]$Case) {
    $null = Enter-NvData $Case
    $prData = $script:ChatqData
    Test-NvPermitData $prData
    $prDocs = [Environment]::GetFolderPath('MyDocuments')
    $wasSeam = $script:ChatqPermitExeSeam
    $script:ChatqPermitExeSeam = $(if ($null -eq $In.exeSeam) { $null } else { [string]$In.exeSeam })
    $aside = Enter-NvPermitEnv $In.env
    $engine = Enter-NvPermitEngine $In
    function Invoke-ChatqNativePreflight { param($Exe, $Version) $null }
    try { $l = Get-ChatqPermitLaunch -JobId ([string]$In.jobId) -RunId ([string]$In.runId) -Path ([string]$In.script) -WaitSeconds ([int]$In.waitSeconds) }
    finally { Exit-NvPermitEngine $engine; Exit-NvPermitEnv $aside; $script:ChatqPermitExeSeam = $wasSeam }
    return (Get-NvPermitLaunchView $l $prData $prDocs)
}

function Invoke-NvPermitNewRun($In, [string]$Case) {
    $prSaved = [System.Collections.Generic.List[object]]::new()
    function New-ChatqRandomName { param([int]$Length) [string]$In.runId }
    function Save-ChatqJob { param($Job, [switch]$Existing) $prSaved.Add([ordered]@{ runId = $Job.runId; permitWaiting = $Job.permitWaiting }) }
    $null = Enter-NvData $Case
    $prData = $script:ChatqData
    Test-NvPermitData $prData
    $prDocs = [Environment]::GetFolderPath('MyDocuments')
    Write-NvPermitConfig $In
    $job = [pscustomobject]@{ id = [string]$In.job.id; seq = $In.job.seq; runId = $null; permitWaiting = 'a request, waiting' }
    $prDir = Join-Path (Join-Path $script:ChatqData 'permit') ([string]$In.job.id)
    if ($In.leftover) {
        $null = New-Item -ItemType Directory -Path $prDir -Force
        [IO.File]::WriteAllText((Join-Path $prDir 'old.req.json'), '{}', $script:NvUtf8)
        [IO.File]::WriteAllText((Join-Path $prDir 'mcp.json'), 'old', $script:NvUtf8)
    }
    $wasSeam = @($script:ChatqScriptPath, $script:ChatqPermitWaitSeconds, $script:ChatqPermitExeSeam)
    $script:ChatqScriptPath = [string]$In.script
    $script:ChatqPermitWaitSeconds = $(if ($In.waitSeconds) { [int]$In.waitSeconds } else { $null })
    $script:ChatqPermitExeSeam = $null
    $aside = Enter-NvPermitEnv $In.env
    $engine = Enter-NvPermitEngine $In
    function Invoke-ChatqNativePreflight { param($Exe, $Version) $null }
    try { $run = New-ChatqPermitRun $job }
    finally { Exit-NvPermitEngine $engine; Exit-NvPermitEnv $aside; $script:ChatqScriptPath = $wasSeam[0]; $script:ChatqPermitWaitSeconds = $wasSeam[1]; $script:ChatqPermitExeSeam = $wasSeam[2] }
    $rule = Get-ChatqPermitDataRule
    $prRoot = if ($In.native) { Split-Path $prData -Parent } else { '' }
    $mask = { param($t) (Hide-NvPermit ([string]$t) $prData $prDocs $prRoot).Replace($rule, '%RULE%') }
    $mcpText = [IO.File]::ReadAllText($run.McpPath, $script:NvUtf8)
    # a native launch has no encoded command, and no argument of it is one
    $enc = if ($run.Launch.Command) { [string]@($run.Launch.Args)[-1] } else { $null }
    $setText = [IO.File]::ReadAllText($run.SettingsPath, $script:NvUtf8)
    $mcpBytes = [IO.File]::ReadAllBytes($run.McpPath)
    $run.Settings['ultracode'] = $true
    $ultracode = $run.Settings | ConvertTo-Json -Depth 8
    $view = Get-NvPermitLaunchView $run.Launch $prData $prDocs
    return [ordered]@{
        run = [ordered]@{
            jobId = [string]$run.JobId; runId = [string]$run.RunId; dir = (& $mask $run.Dir); mcpPath = (& $mask $run.McpPath)
            settingsPath = (& $mask $run.SettingsPath); waitMinutes = [int]$run.WaitMinutes; timeoutMs = [int]$run.TimeoutMs
            deny = @($run.Settings['permissions']['deny'] | ForEach-Object { & $mask $_ })
        }
        launch = $view
        mcpText = (& $mask $(if ($enc) { $mcpText.Replace($enc, '%ENC%') } else { $mcpText }))
        mcpBom = ($mcpBytes.Length -ge 3 -and $mcpBytes[0] -eq 0xEF -and $mcpBytes[1] -eq 0xBB -and $mcpBytes[2] -eq 0xBF)
        settingsText = (& $mask $setText)
        settingsUltracodeText = (& $mask $ultracode)
        files = @(Get-ChildItem -LiteralPath $prDir -Force | ForEach-Object { $_.Name } | Sort-Object { $_ })
        jobSaved = @($prSaved)
        watcherLog = @(Read-NvPermitLines 'watcher.log')
    }
}

function New-NvPermitEntry([string]$Run, [string]$Rid, $Until, [string]$State, [string]$ToolUseId) {
    return [ordered]@{
        run = $Run; rid = $Rid; digest = 'dg-' + $Rid; until = $Until; state = $State; tool = 'Bash'
        toolUseId = $(if ($ToolUseId) { $ToolUseId } else { $null }); asked = '2026-10-15T11:50:00.0000000Z'; answeredAt = $null
    }
}

function New-NvPermitAlert([string]$At, $Permit) {
    $a = [ordered]@{ at = $At; expires = '2026-10-15T20:00:00.0000000Z'; event = 'permission'; jobId = 'j1'; seq = 7; sessionId = $null; provider = 'claude'; title = 'T'; uses = 0; path = $null; cwd = $null }
    if ($null -ne $Permit) { $a['permit'] = $Permit }
    return $a
}

function Invoke-NvPermitClose($In, [string]$Case) {
    $null = Enter-NvData $Case
    $prData = $script:ChatqData
    $null = New-Item -ItemType Directory -Path $script:ChatqData -Force
    if ($null -ne $In.replies) {
        $text = if ($In.replies -is [string]) { [string]$In.replies } else { ConvertTo-NvJson $In.replies }
        [IO.File]::WriteAllText($script:ChatqReplyPath, $text, $script:NvUtf8)
    }
    $dir = Join-Path (Join-Path $script:ChatqData 'permit') 'j1'
    $null = New-Item -ItemType Directory -Path $dir -Force
    [IO.File]::WriteAllText((Join-Path $dir 'r1.req.json'), '{}', $script:NvUtf8)
    if ($In.PSObject.Properties['requests']) {
        foreach ($q in @($In.requests)) { [IO.File]::WriteAllText((Join-Path $dir "$($q.rid).req.json"), (ConvertTo-NvJson $q), $script:NvUtf8) }
    }
    $job = [pscustomobject]@{ id = 'j1'; seq = 7; permitWaiting = $In.permitWaiting }
    $run = [pscustomobject]@{ RunId = [string]$In.runId; Dir = $dir }
    $r = $null
    Use-NvTimeZone 'UTC' {
        Use-NvClock ([string]$In.now) { $script:prClose = Close-ChatqPermitRun $job $run }
    }
    $r = $script:prClose
    $sort = { param($x) $a = [string[]]@($x); [Array]::Sort($a, [StringComparer]::Ordinal); , $a }
    $after = $null
    if (Test-Path -LiteralPath $script:ChatqReplyPath) {
        $after = try { Read-NvJson ([IO.File]::ReadAllText($script:ChatqReplyPath, $script:NvUtf8)) } catch { 'unreadable' }
    }
    $lines = @(Read-NvPermitLines 'replies.log' | Where-Object { $_ -like 'permit *' })
    $wlog = @(Read-NvPermitLines 'watcher.log' | Where-Object { $_ -like '#*' } | ForEach-Object { $_ -replace '^(#\d+ permit: ).*$', '$1*' })
    return [ordered]@{
        refused = (& $sort $r.Refused); noAnswer = (& $sort $r.NoAnswer)
        permitWaiting = $job.permitWaiting
        dirGone = (-not (Test-Path -LiteralPath $dir))
        repliesAfter = $after
        repliesLog = (& $sort $lines)
        watcherLog = $wlog
    }
}

Register-NvVector -Name 'permit-run' -About 'The permit run (src/permit.ps1) as a run''s start and end use it. input.kind: config (Get-ChatqPermitConfig of config.json: config, or configText) -> {on, waitMinutes, tools, maxPerRun}; ready (Test-ChatqPermitReady: config, job {provider, mode, modeAtQueue, permitOff}, exe and version, the CLI found) -> {ok, why, calls: the stubs asked}; rule (Get-ChatqPermitDataRule of path) -> {rule}; launch (Get-ChatqPermitLaunch: jobId, runId, script, waitSeconds, exeSeam, env {SystemRoot, USERPROFILE, APPDATA, LOCALAPPDATA, ProgramFiles; null unsets}, native: true when the hooks'' decision names a chatqd at <data>\chatqd-under-test.exe, with the folder above the data folder as ChatRoot (%R%): the launch is then chatqd permit, with no encoded command (encodedOk true, command empty) unless exeSeam names an exe) -> {exe, args, encodedOk, env, command}; new-run (New-ChatqPermitRun over config, job {id, seq}, runId, script, waitSeconds, leftover, env, native) -> {run, launch, mcpText, mcpBom, settingsText, settingsUltracodeText, files, jobSaved, watcherLog}; close (Close-ChatqPermitRun over replies (an object, or a text), runId, now, permitWaiting) -> {refused, noAnswer (sorted), permitWaiting (the job field after: null, which natively is one field of the post-run job write), dirGone, repliesAfter, repliesLog (sorted), watcherLog}. The data folder is %D%, the Documents folder %DOCS%, the launch''s encoded command %ENC% (encodedOk says it decodes to command) and the data folder''s permission rule %RULE%. Rust: permitrun' -Cases {
    # --- Get-ChatqPermitConfig -------------------------------------------------
    function New-NvPermitConfigCase([string]$Name, $Permit, [string]$Text) {
        $in = [ordered]@{ kind = 'config' }
        if ($Text) { $in['configText'] = $Text } else { $in['config'] = [ordered]@{ permit = $Permit } }
        return [ordered]@{ name = "config: $Name"; input = $in }
    }
    New-NvPermitConfigCase 'no permit block' $null '{}'
    New-NvPermitConfigCase 'a null block' $null
    New-NvPermitConfigCase 'a false block' $false
    New-NvPermitConfigCase 'a text block' 'x'
    New-NvPermitConfigCase 'an empty block' ([ordered]@{})
    New-NvPermitConfigCase 'on' ([ordered]@{ on = $true })
    New-NvPermitConfigCase 'off' ([ordered]@{ on = $false })
    New-NvPermitConfigCase 'on as text' ([ordered]@{ on = 'true' })
    New-NvPermitConfigCase 'on as TRUE' ([ordered]@{ on = 'TRUE' })
    New-NvPermitConfigCase 'on as yes' ([ordered]@{ on = 'yes' })
    New-NvPermitConfigCase 'on as one' ([ordered]@{ on = 1 })
    New-NvPermitConfigCase 'on as two' ([ordered]@{ on = 2 })
    New-NvPermitConfigCase 'on as null' ([ordered]@{ on = $null })
    New-NvPermitConfigCase 'on as a list' ([ordered]@{ on = @($true) })
    New-NvPermitConfigCase 'a block in capitals' '' '{"permit": {"ON": true, "WaitMinutes": 4, "MAXPERRUN": 3, "Tools": ["Bash"]}}'
    New-NvPermitConfigCase 'a block that is a list of one' '' '{"permit": [{"on": true, "waitMinutes": 3}]}'
    New-NvPermitConfigCase 'a block that is a list of two' '' '{"permit": [{"on": true}, {"on": true}]}'
    New-NvPermitConfigCase 'a block that is an empty list' '' '{"permit": []}'
    foreach ($w in 0, -5, 1, 10, 24, 25, 26, 100, 2147483647, 7.5, 2.5, 3.5, 0.4, '7', ' 8 ', '0x10', '1e1', 'x', '', $true, $false, $null, @(3), @(3, 4), [ordered]@{}) {
        New-NvPermitConfigCase ('waitMinutes ' + $(if ($null -eq $w) { 'null' } elseif ($w -is [array]) { 'list ' + ($w -join ',') } elseif ($w -is [System.Collections.IDictionary]) { 'object' } else { "$($w.GetType().Name) $w" })) ([ordered]@{ waitMinutes = $w })
    }
    foreach ($m in 0, 1, 3, 10, 99, -1, 2.5, '4', 'x', $true, $null, @(2)) {
        New-NvPermitConfigCase ('maxPerRun ' + $(if ($null -eq $m) { 'null' } elseif ($m -is [array]) { 'list' } else { "$($m.GetType().Name) $m" })) ([ordered]@{ maxPerRun = $m })
    }
    New-NvPermitConfigCase 'tools: one' ([ordered]@{ tools = @('Bash') })
    New-NvPermitConfigCase 'tools: several, with MCP patterns' ([ordered]@{ tools = @('Bash', 'mcp__x__*', 'Edit') })
    New-NvPermitConfigCase 'tools: an empty list' ([ordered]@{ tools = @() })
    New-NvPermitConfigCase 'tools: only empty text' ([ordered]@{ tools = @('') })
    New-NvPermitConfigCase 'tools: empty entries dropped' ([ordered]@{ tools = @('A', '', 'B') })
    New-NvPermitConfigCase 'tools: a text' ([ordered]@{ tools = 'Bash' })
    New-NvPermitConfigCase 'tools: an empty text' ([ordered]@{ tools = '' })
    New-NvPermitConfigCase 'tools: a number' ([ordered]@{ tools = 5 })
    New-NvPermitConfigCase 'tools: a boolean' ([ordered]@{ tools = $true })
    New-NvPermitConfigCase 'tools: mixed' ([ordered]@{ tools = @(1, 'x', $true, 2.5) })
    New-NvPermitConfigCase 'tools: null' ([ordered]@{ tools = $null })
    New-NvPermitConfigCase 'tools: a nested list' ([ordered]@{ tools = @('a', @('b', 'c')) })
    New-NvPermitConfigCase 'tools: an object' ([ordered]@{ tools = [ordered]@{ a = 1 } })
    New-NvPermitConfigCase 'all of it' ([ordered]@{ on = $true; waitMinutes = 5; maxPerRun = 2; tools = @('Bash', 'Edit') })
    # --- Get-ChatqPermitDataRule -------------------------------------------------
    foreach ($p in 'C:\Users\a\chatq\data', 'c:/x/data', 'D:\', 'D:', 'D:\\', 'C:\a\b\', 'C:\a b\data', '\\server\share\data', 'data', 'data\sub', '/home/a/data', 'C', 'Z:\Mixed\Case\Data', (U 'C:\\\uc0ac\uc6a9\uc790\\data'), '1:\x', 'C:x', 'C:\a\*') {
        [ordered]@{ name = "rule: $p"; input = [ordered]@{ kind = 'rule'; path = $p } }
    }
    # --- Test-ChatqPermitReady -------------------------------------------------
    function New-NvPermitReadyCase([string]$Name, $Cfg, $Job, $Exe = 'C:\tools\claude.exe', $Version = '2.1.283') {
        return [ordered]@{ name = "ready: $Name"; input = [ordered]@{ kind = 'ready'; config = $Cfg; job = $Job; exe = $Exe; version = $Version } }
    }
    New-NvPermitReadyCase 'all of it' (Get-NvPermitCfg) (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.permit.on = $false
    New-NvPermitReadyCase 'permit off' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('permit')
    New-NvPermitReadyCase 'no permit block' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.reply.on = $false
    New-NvPermitReadyCase 'replies off' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('reply')
    New-NvPermitReadyCase 'no reply block' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.reply.key = $null
    New-NvPermitReadyCase 'no phone key' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.reply.key.value = 'AAECAwQ'
    New-NvPermitReadyCase 'a phone key of the wrong length' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.reply.topic = $null
    New-NvPermitReadyCase 'no topic' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('join')
    New-NvPermitReadyCase 'no phone channel' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.join.device = ''
    New-NvPermitReadyCase 'Join without a device' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.join.apiKey = $null
    New-NvPermitReadyCase 'Join without a key' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('join'); $c['ntfy'] = [ordered]@{ topic = 'tt' }
    New-NvPermitReadyCase 'ntfy on its default server' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('join'); $c['ntfy'] = [ordered]@{ topic = 'tt'; server = 'https://ntfy.example.org' }
    New-NvPermitReadyCase 'ntfy over https' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('join'); $c['ntfy'] = [ordered]@{ topic = 'tt'; server = 'HTTPS://ntfy.example.org' }
    New-NvPermitReadyCase 'ntfy over HTTPS' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('join'); $c['ntfy'] = [ordered]@{ topic = 'tt'; server = 'http://ntfy.example.org' }
    New-NvPermitReadyCase 'ntfy over http' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('join'); $c['ntfy'] = [ordered]@{ topic = 'tt'; server = 'https:/' }
    New-NvPermitReadyCase 'ntfy on a server that is not one' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('join'); $c['ntfy'] = [ordered]@{ server = 'https://ntfy.example.org' }
    New-NvPermitReadyCase 'ntfy with no topic' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('join'); $c['command'] = 'notify.cmd'; $c['commandLinks'] = $true
    New-NvPermitReadyCase 'a command given the link' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('join'); $c['command'] = 'notify.cmd'
    New-NvPermitReadyCase 'a command without the link' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('join'); $c['command'] = ''; $c['commandLinks'] = $true
    New-NvPermitReadyCase 'the link for no command' $c (Get-NvPermitJob)
    $c = Get-NvPermitCfg; $c.Remove('join'); $c['command'] = 'notify.cmd'; $c['commandLinks'] = 'true'
    New-NvPermitReadyCase 'a command, links as text' $c (Get-NvPermitJob)
    New-NvPermitReadyCase 'a Codex job' (Get-NvPermitCfg) (Get-NvPermitJob @{ provider = 'codex' })
    New-NvPermitReadyCase 'Claude in capitals' (Get-NvPermitCfg) (Get-NvPermitJob @{ provider = 'Claude' })
    New-NvPermitReadyCase 'no provider' (Get-NvPermitCfg) (Get-NvPermitJob @{ provider = $null })
    New-NvPermitReadyCase 'a bridge that failed before' (Get-NvPermitCfg) (Get-NvPermitJob @{ permitOff = $true })
    New-NvPermitReadyCase 'permitOff as text' (Get-NvPermitCfg) (Get-NvPermitJob @{ permitOff = 'yes' })
    New-NvPermitReadyCase 'permitOff false' (Get-NvPermitCfg) (Get-NvPermitJob @{ permitOff = $false })
    foreach ($m in 'default', 'manual', 'acceptEdits', 'auto', 'ACCEPTEDITS', 'plan', 'dontAsk', 'bypassPermissions', 'weird') {
        New-NvPermitReadyCase "mode $m" (Get-NvPermitCfg) (Get-NvPermitJob @{ mode = $m })
    }
    New-NvPermitReadyCase 'the mode it was queued with' (Get-NvPermitCfg) (Get-NvPermitJob @{ mode = $null; modeAtQueue = 'plan' })
    New-NvPermitReadyCase 'the queued mode asks' (Get-NvPermitCfg) (Get-NvPermitJob @{ mode = ''; modeAtQueue = 'acceptEdits' })
    New-NvPermitReadyCase 'no mode at all' (Get-NvPermitCfg) (Get-NvPermitJob @{ mode = $null; modeAtQueue = $null })
    New-NvPermitReadyCase 'the job''s mode over the queued one' (Get-NvPermitCfg) (Get-NvPermitJob @{ mode = 'plan'; modeAtQueue = 'default' })
    New-NvPermitReadyCase 'no CLI' (Get-NvPermitCfg) (Get-NvPermitJob) $null $null
    New-NvPermitReadyCase 'a CLI with no version' (Get-NvPermitCfg) (Get-NvPermitJob) 'C:\tools\claude.exe' $null
    New-NvPermitReadyCase 'an empty version' (Get-NvPermitCfg) (Get-NvPermitJob) 'C:\tools\claude.exe' ''
    New-NvPermitReadyCase 'exactly the floor' (Get-NvPermitCfg) (Get-NvPermitJob) 'C:\tools\claude.exe' '2.1.259'
    New-NvPermitReadyCase 'one below' (Get-NvPermitCfg) (Get-NvPermitJob) 'C:\tools\claude.exe' '2.1.258'
    New-NvPermitReadyCase 'a major below' (Get-NvPermitCfg) (Get-NvPermitJob) 'C:\tools\claude.exe' '1.9.999'
    New-NvPermitReadyCase 'newer with a part more' (Get-NvPermitCfg) (Get-NvPermitJob) 'C:\tools\claude.exe' '2.1.283.4'
    New-NvPermitReadyCase 'two parts' (Get-NvPermitCfg) (Get-NvPermitJob) 'C:\tools\claude.exe' '2.2'
    New-NvPermitReadyCase 'a version that will not parse' (Get-NvPermitCfg) (Get-NvPermitJob) 'C:\tools\claude.exe' 'weird'
    New-NvPermitReadyCase 'a version with a suffix' (Get-NvPermitCfg) (Get-NvPermitJob) 'C:\tools\claude.exe' '2.1.283-beta'
    # --- Get-ChatqPermitLaunch -------------------------------------------------
    $script = 'C:\tools\chatq\Chat-Session-Agent-Mk5.ps1'
    $envOf = { param($More) $e = [ordered]@{ SystemRoot = 'C:\Windows'; USERPROFILE = 'C:\Users\a'; APPDATA = 'C:\Users\a\AppData\Roaming'; LOCALAPPDATA = 'C:\Users\a\AppData\Local'; ProgramFiles = 'C:\Program Files' }; if ($More) { foreach ($k in @($More.Keys)) { $e[$k] = $More[$k] } }; $e }
    function New-NvPermitLaunchCase([string]$Name, $Over, $Env) {
        $in = [ordered]@{ kind = 'launch'; jobId = 'j1'; runId = 'abcdefghij'; script = 'C:\tools\chatq\Chat-Session-Agent-Mk5.ps1'; waitSeconds = 0; exeSeam = $null; env = $Env }
        if ($Over) { foreach ($k in @($Over.Keys)) { $in[$k] = $Over[$k] } }
        return [ordered]@{ name = "launch: $Name"; input = $in }
    }
    New-NvPermitLaunchCase 'plain' @{} (& $envOf)
    New-NvPermitLaunchCase 'a wait' @{ waitSeconds = 5 } (& $envOf)
    New-NvPermitLaunchCase 'a negative wait' @{ waitSeconds = -3 } (& $envOf)
    New-NvPermitLaunchCase 'an exe of the test seam' @{ exeSeam = 'C:\fake\bridge.cmd' } (& $envOf)
    New-NvPermitLaunchCase 'an empty seam' @{ exeSeam = '' } (& $envOf)
    New-NvPermitLaunchCase 'ids with quotes' @{ jobId = "j'1"; runId = "r'x" } (& $envOf)
    New-NvPermitLaunchCase 'ids with curly quotes' @{ jobId = (U 'j\u20181\u2019'); runId = (U 'r\u201a\u201b') } (& $envOf)
    New-NvPermitLaunchCase 'a script path with quotes' @{ script = "C:\it's\chat.ps1" } (& $envOf)
    New-NvPermitLaunchCase 'a script path with spaces and dollars' @{ script = 'C:\my tools\$env:x\chat q.ps1' } (& $envOf)
    New-NvPermitLaunchCase 'a script path with Hangul' @{ script = (U 'C:\\\uc0ac\uc6a9\uc790\\chat.ps1') } (& $envOf)
    New-NvPermitLaunchCase 'a script path with forward slashes' @{ script = 'C:/tools/chatq/chat.ps1' } (& $envOf)
    New-NvPermitLaunchCase 'no SystemRoot' @{} (& $envOf @{ SystemRoot = $null })
    New-NvPermitLaunchCase 'a SystemRoot with a trailing backslash' @{} (& $envOf @{ SystemRoot = 'C:\Win\' })
    New-NvPermitLaunchCase 'a SystemRoot with forward slashes' @{} (& $envOf @{ SystemRoot = 'C:/Win' })
    New-NvPermitLaunchCase 'a SystemRoot with a space' @{} (& $envOf @{ SystemRoot = 'C:\My Windows' })
    New-NvPermitLaunchCase 'no USERPROFILE' @{} (& $envOf @{ USERPROFILE = $null })
    New-NvPermitLaunchCase 'no APPDATA' @{} (& $envOf @{ APPDATA = $null })
    New-NvPermitLaunchCase 'no LOCALAPPDATA' @{} (& $envOf @{ LOCALAPPDATA = $null })
    New-NvPermitLaunchCase 'none of the profile' @{} (& $envOf @{ USERPROFILE = $null; APPDATA = $null; LOCALAPPDATA = $null })
    New-NvPermitLaunchCase 'no ProgramFiles' @{} (& $envOf @{ ProgramFiles = $null })
    New-NvPermitLaunchCase 'a ProgramFiles with a trailing slash' @{} (& $envOf @{ ProgramFiles = 'C:\Programs\' })
    New-NvPermitLaunchCase 'a profile with quotes, angle brackets and ampersands' @{} (& $envOf @{ USERPROFILE = "C:\Users\O'Brien & <Co>"; APPDATA = "C:\Users\O'Brien & <Co>\AppData\Roaming" })
    New-NvPermitLaunchCase 'a profile with Hangul' @{} (& $envOf @{ USERPROFILE = (U 'C:\\Users\\\ud55c\uae00'); LOCALAPPDATA = (U 'C:\\Users\\\ud55c\uae00\\AppData\\Local') })
    New-NvPermitLaunchCase 'a profile with a double quote and a tab' @{} (& $envOf @{ USERPROFILE = "C:\U\a`"b`tc" })
    New-NvPermitLaunchCase 'a profile with U+2028 and U+0085' @{} (& $envOf @{ USERPROFILE = (U 'C:\\U\\a\u2028b\u0085c') })
    # the native form (native/SPEC.md 5.5.3): the hooks' decision says native and names a chatqd
    New-NvPermitLaunchCase 'native' @{ native = $true } (& $envOf)
    New-NvPermitLaunchCase 'native, a wait' @{ native = $true; waitSeconds = 5 } (& $envOf)
    New-NvPermitLaunchCase 'native, a negative wait' @{ native = $true; waitSeconds = -3 } (& $envOf)
    New-NvPermitLaunchCase 'native, ids with quotes' @{ native = $true; jobId = "j'1"; runId = "r'x" } (& $envOf)
    New-NvPermitLaunchCase 'native, the test seam still names the exe, and the PowerShell form stays' @{ native = $true; exeSeam = 'C:\fake\bridge.cmd' } (& $envOf)
    New-NvPermitLaunchCase 'native, an empty seam is none' @{ native = $true; exeSeam = '' } (& $envOf)
    New-NvPermitLaunchCase 'native, no SystemRoot' @{ native = $true } (& $envOf @{ SystemRoot = $null })
    New-NvPermitLaunchCase 'native, a SystemRoot with a trailing backslash' @{ native = $true } (& $envOf @{ SystemRoot = 'C:\Win\' })
    New-NvPermitLaunchCase 'native, none of the profile' @{ native = $true } (& $envOf @{ USERPROFILE = $null; APPDATA = $null; LOCALAPPDATA = $null })
    New-NvPermitLaunchCase 'native, no ProgramFiles and no Documents are asked' @{ native = $true } (& $envOf @{ ProgramFiles = $null })
    New-NvPermitLaunchCase 'native, a profile with quotes, angle brackets and ampersands' @{ native = $true } (& $envOf @{ USERPROFILE = "C:\Users\O'Brien & <Co>" })
    # --- New-ChatqPermitRun -------------------------------------------------
    function New-NvPermitRunCase([string]$Name, $Over, $Cfg, $Env) {
        $in = [ordered]@{ kind = 'new-run'; config = $Cfg; job = [ordered]@{ id = 'j1'; seq = 7 }; runId = 'abcdefghij'; script = 'C:\tools\chatq\Chat-Session-Agent-Mk5.ps1'; waitSeconds = 0; leftover = $false; env = $Env }
        if ($Over) { foreach ($k in @($Over.Keys)) { $in[$k] = $Over[$k] } }
        return [ordered]@{ name = "new run: $Name"; input = $in }
    }
    New-NvPermitRunCase 'plain' @{} (Get-NvPermitCfg) (& $envOf)
    New-NvPermitRunCase 'a leftover folder' @{ leftover = $true } (Get-NvPermitCfg) (& $envOf)
    New-NvPermitRunCase 'a longer wait' @{} ([ordered]@{ permit = [ordered]@{ on = $true; waitMinutes = 25 } }) (& $envOf)
    New-NvPermitRunCase 'a wait of one minute' @{ job = [ordered]@{ id = 'j2'; seq = 12 } } ([ordered]@{ permit = [ordered]@{ on = $true; waitMinutes = 1 } }) (& $envOf)
    New-NvPermitRunCase 'a wait out of range' @{} ([ordered]@{ permit = [ordered]@{ on = $true; waitMinutes = 99 } }) (& $envOf)
    New-NvPermitRunCase 'the bridge''s own wait' @{ waitSeconds = 4 } (Get-NvPermitCfg) (& $envOf)
    New-NvPermitRunCase 'a job id with a quote' @{ job = [ordered]@{ id = 'j-1'; seq = 3 }; runId = 'zzzzzzzzzz' } (Get-NvPermitCfg) (& $envOf)
    New-NvPermitRunCase 'a profile with quotes and ampersands' @{} (Get-NvPermitCfg) (& $envOf @{ USERPROFILE = "C:\Users\O'Brien & <Co>"; LOCALAPPDATA = (U 'C:\\Users\\\ud55c\uae00\\Local') })
    New-NvPermitRunCase 'no profile at all' @{} (Get-NvPermitCfg) (& $envOf @{ SystemRoot = $null; USERPROFILE = $null; APPDATA = $null; LOCALAPPDATA = $null; ProgramFiles = $null })
    New-NvPermitRunCase 'a script path with Hangul and a quote' @{ script = (U "C:\\it's\\\ud55c\\chat.ps1") } (Get-NvPermitCfg) (& $envOf)
    New-NvPermitRunCase 'native' @{ native = $true } (Get-NvPermitCfg) (& $envOf)
    New-NvPermitRunCase 'native, the bridge''s own wait' @{ native = $true; waitSeconds = 4 } (Get-NvPermitCfg) (& $envOf)
    New-NvPermitRunCase 'native, no profile at all' @{ native = $true } (Get-NvPermitCfg) (& $envOf @{ SystemRoot = $null; USERPROFILE = $null; APPDATA = $null; LOCALAPPDATA = $null; ProgramFiles = $null })
    # --- Close-ChatqPermitRun -------------------------------------------------
    $now = '2026-10-15T12:00:00Z'
    function New-NvPermitCloseCase([string]$Name, $Alerts, [string]$RunId = 'run1', $Text, $Waiting = 'a request, waiting') {
        $in = [ordered]@{ kind = 'close'; runId = $RunId; now = '2026-10-15T12:00:00Z'; permitWaiting = $Waiting; replies = $null }
        if ($Text) { $in['replies'] = $Text }
        elseif ($null -ne $Alerts) { $in['replies'] = [ordered]@{ openUntil = $null; since = $null; lastId = $null; lastPolledAt = $null; lastReplyAt = $null; alerts = $Alerts; seen = [ordered]@{}; refused = [ordered]@{}; pairCandidates = @() } }
        return [ordered]@{ name = "close: $Name"; input = $in }
    }
    $future = '2026-10-15T12:10:00.0000000Z'
    $past = '2026-10-15T11:55:00.0000000Z'
    New-NvPermitCloseCase 'no replies.json' $null
    New-NvPermitCloseCase 'no request was waiting' $null 'run1' $null $null
    New-NvPermitCloseCase 'a request that was waiting, as text' $null 'run1' $null 'x'
    New-NvPermitCloseCase 'no alerts' ([ordered]@{})
    New-NvPermitCloseCase 'an alert with no permit' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' $null) })
    New-NvPermitCloseCase 'an open entry in its window' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $future 'open' 'tu1')) })
    New-NvPermitCloseCase 'an open entry past its window' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $past 'open' 'tu1')) })
    New-NvPermitCloseCase 'an open entry past its window, no tool use' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $past 'open' '')) })
    New-NvPermitCloseCase 'an open entry whose window ends now' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' '2026-10-15T12:00:00.0000000Z' 'open' 'tu1')) })
    New-NvPermitCloseCase 'an open entry with no window' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $null 'open' 'tu1')) })
    New-NvPermitCloseCase 'a refused entry' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $future 'refused' 'tu1')) })
    New-NvPermitCloseCase 'a refused entry with no tool use' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $future 'refused' '')) })
    New-NvPermitCloseCase 'an entry that timed out already' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $past 'timeout' 'tu1')) })
    New-NvPermitCloseCase 'an answered entry' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $future 'allowed' 'tu1')) })
    New-NvPermitCloseCase 'an entry already gone' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $future 'gone' 'tu1')) })
    New-NvPermitCloseCase 'an open entry of another run' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run2' 'rid1' $past 'open' 'tu1')) })
    New-NvPermitCloseCase 'a run id in another case' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'RUN1' 'rid1' $past 'open' 'tu1')) })
    New-NvPermitCloseCase 'a state in capitals' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $past 'OPEN' 'tu1')); a2 = (New-NvPermitAlert '2026-10-15T11:01:00.0000000Z' (New-NvPermitEntry 'run1' 'rid2' $future 'Refused' 'tu2')) })
    New-NvPermitCloseCase 'a mix of one run and another' ([ordered]@{
            a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $future 'open' 'tu1'))
            a2 = (New-NvPermitAlert '2026-10-15T11:01:00.0000000Z' (New-NvPermitEntry 'run1' 'rid2' $past 'open' 'tu2'))
            a3 = (New-NvPermitAlert '2026-10-15T11:02:00.0000000Z' (New-NvPermitEntry 'run1' 'rid3' $future 'refused' 'tu3'))
            a4 = (New-NvPermitAlert '2026-10-15T11:03:00.0000000Z' (New-NvPermitEntry 'run2' 'rid4' $past 'open' 'tu4'))
            a5 = (New-NvPermitAlert '2026-10-15T11:04:00.0000000Z' $null)
            a6 = (New-NvPermitAlert '2026-10-15T11:05:00.0000000Z' (New-NvPermitEntry 'run1' 'rid6' $past 'timeout' 'tu6'))
            a7 = (New-NvPermitAlert '2026-10-15T11:06:00.0000000Z' (New-NvPermitEntry 'run1' 'rid7' $future 'refused' 'tu7'))
        })
    New-NvPermitCloseCase 'a run with no id' ([ordered]@{ a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $future 'open' 'tu1')) }) ''
    New-NvPermitCloseCase 'an alert past its expiry is pruned' ([ordered]@{ a1 = [ordered]@{ at = '2026-10-15T10:00:00.0000000Z'; expires = '2026-10-15T11:00:00.0000000Z'; event = 'permission'; jobId = 'j1'; seq = 7; uses = 0; permit = (New-NvPermitEntry 'run1' 'rid1' $past 'open' 'tu1') } })
    New-NvPermitCloseCase 'a replies.json that cannot be read' $null 'run1' '{ not json'
    # what the bridge settled that no tick has said yet: the request file's answer
    $c = New-NvPermitCloseCase 'open entries the bridge settled' ([ordered]@{
            a1 = (New-NvPermitAlert '2026-10-15T11:00:00.0000000Z' (New-NvPermitEntry 'run1' 'rid1' $future 'open' 'tu1'))
            a2 = (New-NvPermitAlert '2026-10-15T11:01:00.0000000Z' (New-NvPermitEntry 'run1' 'rid2' $past 'open' 'tu2'))
            a3 = (New-NvPermitAlert '2026-10-15T11:02:00.0000000Z' (New-NvPermitEntry 'run1' 'rid3' $future 'open' 'tu3'))
            a4 = (New-NvPermitAlert '2026-10-15T11:03:00.0000000Z' (New-NvPermitEntry 'run1' 'rid4' $past 'open' 'tu4'))
            a5 = (New-NvPermitAlert '2026-10-15T11:04:00.0000000Z' (New-NvPermitEntry 'run1' 'rid5' $future 'gone' 'tu5'))
            a6 = (New-NvPermitAlert '2026-10-15T11:05:00.0000000Z' (New-NvPermitEntry 'run2' 'rid6' $future 'open' 'tu6'))
        })
    $c.input['requests'] = @(
        [ordered]@{ rid = 'rid1'; answer = 'refused' }, [ordered]@{ rid = 'rid2'; answer = 'allowed' }, [ordered]@{ rid = 'rid3' },
        [ordered]@{ rid = 'rid4'; answer = 'timeout' }, [ordered]@{ rid = 'rid5'; answer = 'refused' }, [ordered]@{ rid = 'rid6'; answer = 'refused' })
    $c
}-Expect {
    param($In, $Name)
    switch ([string]$In.kind) {
        'config' { return (Invoke-NvPermitConfig $In $Name) }
        'ready' { return (Invoke-NvPermitReady $In $Name) }
        'rule' { return (Invoke-NvPermitRule $In) }
        'launch' { return (Invoke-NvPermitLaunch $In $Name) }
        'new-run' { return (Invoke-NvPermitNewRun $In $Name) }
        'close' { return (Invoke-NvPermitClose $In $Name) }
        default { throw "permit-run: no kind '$($In.kind)'" }
    }
}
