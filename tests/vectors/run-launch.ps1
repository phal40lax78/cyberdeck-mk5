# tests/vectors/run-launch.ps1: native/vectors/run-launch.json.
# New-ChatqRunLaunch (src/queue.ps1), run
# for real with Get-ChatqCodexRunSandbox and the jobs.log line of a sandbox
# word codex does not take: everything a run's CLI is started with, for a
# job, a prompt, its files, the run's permit and its carry. Read by
# native/crates/chatq-core/tests/run_launch_vectors.rs, which gives
# runlaunch::launch the same inputs.
#
# The stubs are Find-ChatqExe and Get-ChatqCliVersion (the case's
# exe and version) and Close-ChatqPermitRun (a call is
# recorded; permit-run.json pins what it does). Everything else is the
# tool's: Test-ChatqFreshChat reads a file the case makes, the settings
# file Ultracode asks for is written to this case's data/, and so is the
# permit's own when Ultracode is added to it.
#
# %D% in an input is this case's data folder, and in an answer its place:
# the sandbox's own path is no part of the vector. The attachment footer
# holds the files' full names, so a case names them outside data/; what
# does hold the data folder is the log's path, --add-dir and --settings,
# whose quoting depends on the characters of that path: the generator
# refuses a checkout whose sandbox path holds white space or one of
# " % & | < > ^ ( ). The run's parent environment is the four names of
# $script:ChatqRunEnv, set or not for the call and put back after. The hub
# and the bridge (Get-ChatAgyHub, Get-ChatqAgyHubBridge) are stubs: a case
# that names a hub has one, and the bridge is the exe and script it names.

function Get-NvRunLaunchBase([string]$Provider) {
    # a case's input before its own changes: a Claude chat queued fresh, or
    # a Codex or an Antigravity one resumed, with a prompt and nothing else
    $codex = $Provider -eq 'codex'
    $agy = $Provider -eq 'antigravity'
    if ($Provider -eq 'copilotcli') {
        $job = [ordered]@{
            provider = $Provider; kind = 'resume'; id = 'j1'; seq = 7; title = 'A new chat'; sessionId = '11111111-1111-4111-8111-111111111111'
            mode = 'default'; modeAtQueue = $null; runModel = $null; home = 'C:\homes\copilot'
            cwd = 'C:\work\proj'; network = $false; sandbox = $null; sandboxUnknown = $null; path = '%D%\chats\chat.jsonl'
        }
        return [ordered]@{
            exe = 'C:\tools\copilot.exe'; version = $null; job = $job; chatExists = $true; prompt = 'Fix the build.'; promptUnits = $null
            files = @(); permit = $null; carry = [ordered]@{ ultracode = $false; effort = $null }; parent = [ordered]@{}
        }
    }
    $job = [ordered]@{
        provider = $Provider; kind = $(if ($codex -or $agy) { 'resume' } else { 'new' }); id = 'j1'; seq = 7
        title = 'A new chat'; sessionId = '11111111-1111-4111-8111-111111111111'; mode = 'default'; modeAtQueue = $null
        runModel = $null; home = $(if ($codex) { 'C:\homes\codex' } elseif ($agy) { $null } else { 'C:\homes\main\.claude' })
        cwd = 'C:\work\proj'; network = $false; sandbox = $null; sandboxUnknown = $null; path = '%D%\chats\chat.jsonl'
    }
    return [ordered]@{
        exe = $(if ($codex) { 'C:\tools\codex.exe' } elseif ($agy) { 'C:\tools\agy.exe' } else { 'C:\tools\claude.exe' })
        version = $(if ($codex -or $agy) { $null } else { '2.1.283' })
        job = $job; chatExists = $false; prompt = 'Fix the build.'; promptUnits = $null; files = @(); permit = $null
        carry = [ordered]@{ ultracode = $false; effort = $null }; parent = [ordered]@{}
    }
}

function New-NvRunLaunchCase([string]$Name, [string]$Provider, $Over) {
    # the base with $Over's keys put in: job, carry and parent by their own
    # keys, the rest whole
    $in = Get-NvRunLaunchBase $Provider
    # a key the base has not (hub, bridge) is put in after it, in the same order under each PowerShell
    $top = [string[]]@($Over.Keys)
    [Array]::Sort($top, [StringComparer]::Ordinal)
    foreach ($k in $top) {
        if ($k -in 'job', 'carry', 'parent') {
            # a hashtable's keys come in another order under each PowerShell: sorted, the input is one
            $ks = [string[]]@($Over[$k].Keys)
            [Array]::Sort($ks, [StringComparer]::Ordinal)
            foreach ($j in $ks) { $in[$k][$j] = $Over[$k][$j] }
        }
        else { $in[$k] = $Over[$k] }
    }
    return [ordered]@{ name = $Name; input = $in }
}

function Hide-NvRunLaunchData($Text, [string]$Data) {
    if ($null -eq $Text) { return $null }
    return ([string]$Text).Replace($Data, '%D%')
}

function Enter-NvRunLaunchEnv($Parent) {
    # the four variables a run's environment is judged by, put aside and the
    # case's own set; what Exit-NvRunLaunchEnv puts back
    $aside = @{}
    foreach ($n in @($script:ChatqRunEnv.Keys)) {
        $aside[$n] = [Environment]::GetEnvironmentVariable($n)
        [Environment]::SetEnvironmentVariable($n, [NullString]::Value)
    }
    foreach ($p in $Parent.PSObject.Properties) { [Environment]::SetEnvironmentVariable($p.Name, [string]$p.Value) }
    return $aside
}

function Exit-NvRunLaunchEnv($Aside, $Parent) {
    foreach ($p in $Parent.PSObject.Properties) { [Environment]::SetEnvironmentVariable($p.Name, [NullString]::Value) }
    foreach ($n in @($Aside.Keys)) { if ($null -ne $Aside[$n]) { [Environment]::SetEnvironmentVariable($n, [string]$Aside[$n]) } }
}

function Invoke-NvRunLaunch($In, [string]$Case) {
    $rlCaught = @{ Closed = $false }
    function Find-ChatqExe { param([string]$Provider) $In.exe }
    function Get-ChatqCliVersion { param([string]$Exe, [switch]$Fresh) $In.version }
    function Close-ChatqPermitRun { param($Job, $Run) $rlCaught['Closed'] = $true; [pscustomobject]@{ Refused = @(); NoAnswer = @() } }
    # the sidebar's hub: a case with a hub has one on this port, and the bridge is its exe and script
    function Get-ChatAgyHub { param([string]$AgyHome) if ($In.PSObject.Properties['hub'] -and $null -ne $In.hub) { [pscustomobject]@{ Port = [int]$In.hub.port; Pid = 1; File = 'hub.json' } } }
    function Get-ChatqAgyHubBridge { [pscustomobject]@{ Exe = [string]$In.bridge.exe; Script = [string]$In.bridge.script } }
    # the Codex sidebar: whether the thread is the sidebar's is the case's, and the bridge is its exe and script
    function Test-ChatCodexSidebar { param([string]$Rollout) [bool]($In.PSObject.Properties['codexSidebar'] -and $In.codexSidebar) }
    function Get-ChatqCodexSidebarBridge { [pscustomobject]@{ Exe = [string]$In.codexBridge.exe; Script = [string]$In.codexBridge.script } }
    $null = Enter-NvData $Case
    $rlData = $script:ChatqData
    if ($rlData -match '[\s"%&|<>^()]') { throw "the run-launch vector needs a data folder whose path has no white space or one of `" % & | < > ^ ( ): $rlData" }
    $rlJs = $In.job
    $rlPath = if ($null -ne $rlJs.path) { ([string]$rlJs.path).Replace('%D%', $rlData) } else { $null }
    $rlJob = [pscustomobject]@{
        id = [string]$rlJs.id; seq = $rlJs.seq; provider = [string]$rlJs.provider; kind = [string]$rlJs.kind; path = $rlPath
        sessionId = [string]$rlJs.sessionId; title = [string]$rlJs.title; mode = $rlJs.mode; modeAtQueue = $rlJs.modeAtQueue
        runModel = $rlJs.runModel; home = $rlJs.home; cwd = $rlJs.cwd; network = [bool]$rlJs.network
        sandbox = $rlJs.sandbox; sandboxUnknown = $rlJs.sandboxUnknown
    }
    # an Antigravity job's own effort: a key of the cases that have one
    if ($rlJs.PSObject.Properties['effort']) { $rlJob | Add-Member -NotePropertyName effort -NotePropertyValue $rlJs.effort }
    # a job's tries so far, which a Codex sidebar run's queue id carries
    if ($rlJs.PSObject.Properties['attempts']) { $rlJob | Add-Member -NotePropertyName attempts -NotePropertyValue $rlJs.attempts }
    if ($In.chatExists) { $null = New-Item -ItemType File -Path $rlPath -Force }
    $rlFiles = @(foreach ($f in @($In.files)) {
            [pscustomobject]@{ FullName = [string]$f; Extension = [IO.Path]::GetExtension((([string]$f) -replace '["<>|]', '_')) }
        })
    $rlPermit = $null
    if ($null -ne $In.permit) {
        $rlMcp = ([string]$In.permit.mcpPath).Replace('%D%', $rlData)
        $rlSet = ([string]$In.permit.settingsPath).Replace('%D%', $rlData)
        if ($In.carry.ultracode -and -not ([string]$In.permit.settingsPath).StartsWith('%D%')) { throw 'Ultracode saves the permit''s settings: a case''s path for them is under %D%' }
        $rlPermit = [pscustomobject]@{
            McpPath = $rlMcp; SettingsPath = $rlSet; TimeoutMs = [int]$In.permit.timeoutMs; St = $null
            Settings = [ordered]@{ permissions = [ordered]@{ deny = @('AskUserQuestion') } }; Dir = (Split-Path $rlSet -Parent); RunId = 'r1'
        }
    }
    $rlCarry = [pscustomobject]@{ Ultracode = [bool]$In.carry.ultracode; Effort = $In.carry.effort }
    $rlPrompt = if ($null -ne $In.promptUnits) { ConvertFrom-NvUnits $In.promptUnits } else { [string]$In.prompt }
    $rlAside = Enter-NvRunLaunchEnv $In.parent
    try { $rlL = New-ChatqRunLaunch $rlJob $rlPrompt $rlFiles $rlPermit $rlCarry }
    finally { Exit-NvRunLaunchEnv $rlAside $In.parent }
    $rlLines = @()
    $rlLog = Join-Path $script:ChatqLogDir 'jobs.log'
    if (Test-Path -LiteralPath $rlLog) {
        $rlLines = @([IO.File]::ReadAllLines($rlLog, $script:NvUtf8) | ForEach-Object { $_ -replace '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '' })
    }
    $rlOwn = Join-Path $script:ChatqRunSettingsDir "$($rlJob.id).json"
    $rlOwnText = if (Test-Path -LiteralPath $rlOwn) { $script:NvUtf8.GetString([IO.File]::ReadAllBytes($rlOwn)) } else { $null }
    $rlEnv = [ordered]@{}
    foreach ($k in @($rlL.SetEnv.Keys)) { $rlEnv[[string]$k] = if ($null -eq $rlL.SetEnv[$k]) { $null } else { [string]$rlL.SetEnv[$k] } }
    $rlStdin = $null
    if ($null -ne $rlL.StdIn) {
        $rlBytes = $script:NvUtf8.GetBytes([string]$rlL.StdIn)
        $rlSha = [Security.Cryptography.SHA256]::Create()
        $rlStdin = [ordered]@{ length = $rlBytes.Length; sha256 = (ConvertTo-NvHex $rlSha.ComputeHash($rlBytes)) }
    }
    $rlOut = $null
    if ($rlL.Out) { $rlOut = [ordered]@{ kind = [string]$rlL.Out.kind; reason = (Hide-NvRunLaunchData $rlL.Out.reason $rlData) } }
    $rlPermitSaw = $null
    if ($rlPermit) {
        $rlSaved = (Test-Path -LiteralPath $rlPermit.SettingsPath) -and ([IO.File]::ReadAllText($rlPermit.SettingsPath) -match '"ultracode"\s*:\s*true')
        $rlPermitSaw = [ordered]@{ closed = [bool]$rlCaught['Closed']; ultracodeSaved = [bool]$rlSaved }
    }
    return [ordered]@{
        out = $rlOut
        exe = $rlL.Exe
        args = @($rlL.Args | ForEach-Object { Hide-NvRunLaunchData $_ $rlData })
        argLine = (Hide-NvRunLaunchData $rlL.ArgLine $rlData)
        cmdLine = (Hide-NvRunLaunchData $rlL.CmdLine $rlData)
        setEnv = $rlEnv
        cwd = $(if ($null -ne $rlL.StdIn) { [string]$rlJob.cwd } else { $null })
        mode = $(if ($null -eq $rlL.Mode) { $null } else { [string]$rlL.Mode })
        stdin = $rlStdin
        logPath = (Hide-NvRunLaunchData $rlL.LogPath $rlData)
        ownSet = (Hide-NvRunLaunchData $rlL.OwnSet $rlData)
        ownSetText = $rlOwnText
        runAt = ($null -ne $rlL.RunAt)
        timeoutSec = [int]$script:ChatqRunTimeoutSec
        jobsLog = @($rlLines)
        permit = $rlPermitSaw
    }
}

Register-NvVector -Name 'run-launch' -About 'New-ChatqRunLaunch (src/queue.ps1) with Get-ChatqCodexRunSandbox, over a job, a prompt, its files, the permit and the carry. input: exe and version (the CLI found, null for none), job {provider, kind, id, seq, title, sessionId, mode, modeAtQueue, runModel, home, cwd, network, sandbox, sandboxUnknown, path}, hub {port} or absent (a live hub of the sidebar''s store), bridge {exe, script} (what a run through the hub is started with), codexSidebar (the thread is the Codex sidebar''s: the stub of Test-ChatCodexSidebar) and codexBridge {exe, script} (the stub of Get-ChatqCodexSidebarBridge) of a codex case, job.attempts when it has any, chatExists (a file at path), prompt or promptUnits (UTF-16 code units), files (full names), permit {mcpPath, settingsPath, timeoutMs} or null, carry {ultracode, effort}, parent (the run environment names set in the parent, any case); %D% is the case''s data folder. expect: {out: {kind, reason} or null, exe, args, argLine, cmdLine, setEnv (name: value, null removing, in insertion order), cwd, mode, stdin: {length, sha256 of the UTF-8 bytes} or null, logPath, ownSet (the path a run without a permit writes Ultracode to) and ownSetText (that file as the case left it, null when none), runAt (whether it was taken), timeoutSec, jobsLog (the lines of jobs.log without their stamp), permit: {closed: Close-ChatqPermitRun was called, ultracodeSaved: the permit''s settings file holds ultracode} or null}. A refused launch keeps what was known: exe, logPath, mode, stdin, and setEnv where it was made. Rust: runlaunch::launch' -Cases {
    $exeCmd = 'C:\Users\a\AppData\Roaming\npm\claude.cmd'
    $codexCmd = 'C:\Users\a\AppData\Roaming\npm\codex.cmd'
    $permit = [ordered]@{ mcpPath = '%D%\permit\j1\mcp.json'; settingsPath = '%D%\permit\j1\settings.json'; timeoutMs = 780000 }
    $spaced = [ordered]@{ mcpPath = 'C:\Program Data\chatq\permit\j1\mcp.json'; settingsPath = 'C:\Program Data\chatq\permit\j1\settings.json'; timeoutMs = 240000 }
    $title = 'Say "hi" 50%! a&b|c<d>e^f (x)'
    $hangul = U '\ud55c\uad6d\uc5b4 \uc81c\ubaa9'
    $files2 = @('C:\nvq\j1\report.pdf', 'C:\nvq\j1\shot one.png')
    # claude: the argv
    New-NvRunLaunchCase 'claude: a fresh chat' 'claude' @{}
    New-NvRunLaunchCase 'claude: resume' 'claude' @{ chatExists = $true; job = @{ kind = 'resume' } }
    New-NvRunLaunchCase 'claude: a new chat whose transcript exists resumes' 'claude' @{ chatExists = $true }
    New-NvRunLaunchCase 'claude: a new chat with no path' 'claude' @{ job = @{ path = $null } }
    New-NvRunLaunchCase 'claude: a title with quotes and a percent, an exe' 'claude' @{ job = @{ title = $title } }
    New-NvRunLaunchCase 'claude: the same title, a claude.cmd' 'claude' @{ exe = $exeCmd; job = @{ title = $title } }
    New-NvRunLaunchCase 'claude: a claude.bat in capitals' 'claude' @{ exe = 'C:\x\CLAUDE.BAT'; job = @{ title = 'a  (b)  c' } }
    New-NvRunLaunchCase 'claude: a title that is only what a cmd scrub takes, a cmd' 'claude' @{ exe = $exeCmd; job = @{ title = '"%!&' } }
    New-NvRunLaunchCase 'claude: a title with Hangul' 'claude' @{ job = @{ title = $hangul }; prompt = (U '\ud55c\uad6d\uc5b4 \ud504\ub86c\ud504\ud2b8\r\n\ub450 \uc904') }
    New-NvRunLaunchCase 'claude: a title with a trailing backslash' 'claude' @{ job = @{ title = 'dir\' } }
    New-NvRunLaunchCase 'claude: a mode of the job' 'claude' @{ job = @{ mode = 'plan' } }
    New-NvRunLaunchCase 'claude: the mode it was queued with' 'claude' @{ job = @{ mode = $null; modeAtQueue = 'acceptEdits' } }
    New-NvRunLaunchCase 'claude: no mode at all' 'claude' @{ job = @{ mode = ''; modeAtQueue = '' } }
    New-NvRunLaunchCase 'claude: a model' 'claude' @{ job = @{ runModel = 'claude-opus-4-7' } }
    New-NvRunLaunchCase 'claude: an empty model' 'claude' @{ job = @{ runModel = '' } }
    New-NvRunLaunchCase 'claude: an effort' 'claude' @{ carry = @{ effort = 'high' } }
    New-NvRunLaunchCase 'claude: an empty effort' 'claude' @{ carry = @{ effort = '' } }
    New-NvRunLaunchCase 'claude: a permit run' 'claude' @{ permit = $permit }
    New-NvRunLaunchCase 'claude: a permit run, paths with spaces' 'claude' @{ permit = $spaced; exe = 'C:\Program Files\claude\claude.exe' }
    New-NvRunLaunchCase 'claude: a permit run, a claude.cmd' 'claude' @{ permit = $spaced; exe = $exeCmd }
    # claude: Ultracode, the settings it is carried in
    New-NvRunLaunchCase 'claude: Ultracode, no permit' 'claude' @{ carry = @{ ultracode = $true } }
    New-NvRunLaunchCase 'claude: Ultracode and an effort, no permit' 'claude' @{ carry = @{ ultracode = $true; effort = 'xhigh' }; job = @{ runModel = 'm1' } }
    New-NvRunLaunchCase 'claude: Ultracode with a permit' 'claude' @{ carry = @{ ultracode = $true }; permit = $permit }
    New-NvRunLaunchCase 'claude: Ultracode, an effort, a model, a permit, files' 'claude' @{ carry = @{ ultracode = $true; effort = 'max' }; permit = $permit; job = @{ runModel = 'm2' }; files = $files2 }
    New-NvRunLaunchCase 'claude: Ultracode, a cmd, no permit' 'claude' @{ carry = @{ ultracode = $true }; exe = $exeCmd }
    # claude: attachments and the prompt
    New-NvRunLaunchCase 'claude: attachments' 'claude' @{ files = $files2 }
    New-NvRunLaunchCase 'claude: an empty prompt with an attachment' 'claude' @{ prompt = ''; files = @('C:\nvq\j1\a.txt') }
    New-NvRunLaunchCase 'claude: an empty prompt' 'claude' @{ prompt = '' }
    New-NvRunLaunchCase 'claude: a prompt with a lone surrogate' 'claude' @{ prompt = $null; promptUnits = @(72, 105, 55357, 33) }
    New-NvRunLaunchCase 'claude: a prompt with an astral character' 'claude' @{ prompt = $null; promptUnits = @(72, 105, 55357, 56832, 33) }
    New-NvRunLaunchCase 'claude: attachments, a cmd' 'claude' @{ files = $files2; exe = $exeCmd }
    # claude: the environment
    New-NvRunLaunchCase 'claude: no home' 'claude' @{ job = @{ home = $null } }
    New-NvRunLaunchCase 'claude: an empty home' 'claude' @{ job = @{ home = '' } }
    New-NvRunLaunchCase 'claude: a home with Hangul' 'claude' @{ job = @{ home = (U 'C:\\\uc0ac\uc6a9\uc790\\.claude') } }
    New-NvRunLaunchCase 'claude: the user''s own run settings stand' 'claude' @{ parent = @{ BASH_MAX_TIMEOUT_MS = '60'; bash_default_timeout_ms = '7' } }
    New-NvRunLaunchCase 'claude: every run setting the user''s' 'claude' @{ parent = @{ CLAUDE_CODE_DISABLE_BACKGROUND_TASKS = '0'; BASH_MAX_TIMEOUT_MS = '1'; BASH_DEFAULT_TIMEOUT_MS = '2'; CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS = '3' } }
    New-NvRunLaunchCase 'claude: a permit and the user''s settings' 'claude' @{ permit = $permit; parent = @{ Claude_Code_Print_Bg_Wait_Ceiling_Ms = '5' } }
    New-NvRunLaunchCase 'claude: a cwd with Hangul' 'claude' @{ job = @{ cwd = (U 'C:\\\ud504\ub85c\uc81d\ud2b8') } }
    # claude: the refusals
    New-NvRunLaunchCase 'claude: no CLI' 'claude' @{ exe = $null }
    New-NvRunLaunchCase 'claude: an empty CLI path' 'claude' @{ exe = '' }
    New-NvRunLaunchCase 'claude: a provider no one runs' 'claude' @{ exe = $null; job = @{ provider = 'gemini' } }
    New-NvRunLaunchCase 'claude: too old' 'claude' @{ version = '2.1.258' }
    New-NvRunLaunchCase 'claude: too old, a permit' 'claude' @{ version = '1.0.0'; permit = $permit; carry = @{ ultracode = $true } }
    New-NvRunLaunchCase 'claude: exactly the floor' 'claude' @{ version = '2.1.259' }
    New-NvRunLaunchCase 'claude: a newer version with a part more' 'claude' @{ version = '2.1.283.4' }
    New-NvRunLaunchCase 'claude: no version' 'claude' @{ version = $null }
    New-NvRunLaunchCase 'claude: a version that will not parse' 'claude' @{ version = 'weird' }
    New-NvRunLaunchCase 'claude: a cmd and an argument with a quote, no permit' 'claude' @{ exe = $exeCmd; job = @{ runModel = 'a"b' }; carry = @{ ultracode = $true } }
    New-NvRunLaunchCase 'claude: a cmd and a quote, the settings file is gone after' 'claude' @{ exe = $exeCmd; job = @{ runModel = 'say "x"' }; carry = @{ ultracode = $true; effort = 'low' } }
    New-NvRunLaunchCase 'claude: a cmd and a %name% in the permit path, Ultracode' 'claude' @{ exe = $exeCmd; permit = [ordered]@{ mcpPath = 'C:\p\%x%\mcp.json'; settingsPath = '%D%\permit\j1\settings.json'; timeoutMs = 780000 }; carry = @{ ultracode = $true } }
    New-NvRunLaunchCase 'claude: a cmd and a %name% in the permit path' 'claude' @{ exe = $exeCmd; permit = [ordered]@{ mcpPath = 'C:\p\%x%\mcp.json'; settingsPath = 'C:\p\settings.json'; timeoutMs = 780000 } }
    New-NvRunLaunchCase 'claude: a cmd and a lone percent' 'claude' @{ exe = $exeCmd; permit = [ordered]@{ mcpPath = 'C:\p\100%\mcp.json'; settingsPath = 'C:\p\100%\settings.json'; timeoutMs = 780000 } }
    New-NvRunLaunchCase 'claude: a cmd and a line break in the session id' 'claude' @{ exe = $exeCmd; chatExists = $true; job = @{ sessionId = "a`r`nb" } }
    New-NvRunLaunchCase 'claude: a cmd and a long argument with a quote' 'claude' @{ exe = $exeCmd; job = @{ runModel = ('x' * 80) + '"' } }
    New-NvRunLaunchCase 'claude: an exe with the same quote is no refusal' 'claude' @{ job = @{ runModel = 'a"b' } }
    # codex
    New-NvRunLaunchCase 'codex: resume' 'codex' @{}
    New-NvRunLaunchCase 'codex: the provider in capitals' 'codex' @{ job = @{ provider = 'CODEX' } }
    New-NvRunLaunchCase 'codex: no CLI' 'codex' @{ exe = $null }
    New-NvRunLaunchCase 'codex: a model' 'codex' @{ job = @{ runModel = 'gpt-5.4' } }
    New-NvRunLaunchCase 'codex: the job''s own sandbox' 'codex' @{ job = @{ mode = 'read-only'; sandbox = 'dangerFullAccess' } }
    New-NvRunLaunchCase 'codex: danger-full-access picked' 'codex' @{ job = @{ mode = 'danger-full-access' } }
    New-NvRunLaunchCase 'codex: a Claude mode is no pick' 'codex' @{ job = @{ mode = 'bypassPermissions'; sandbox = 'readOnly' } }
    New-NvRunLaunchCase 'codex: a pick in capitals is no pick' 'codex' @{ job = @{ mode = 'Read-Only'; sandbox = 'danger-full-access' } }
    New-NvRunLaunchCase 'codex: the chat''s sandbox in camel case' 'codex' @{ job = @{ mode = $null; sandbox = 'dangerFullAccess' } }
    New-NvRunLaunchCase 'codex: the chat''s sandbox in capitals' 'codex' @{ job = @{ mode = $null; sandbox = ' READ-ONLY ' } }
    New-NvRunLaunchCase 'codex: a sandbox of managed' 'codex' @{ job = @{ mode = $null; sandbox = 'managed'; title = 'Port it' } }
    New-NvRunLaunchCase 'codex: a sandbox of another word, a model' 'codex' @{ job = @{ mode = ''; sandbox = 'externalSandbox'; runModel = 'm'; seq = 12 } }
    New-NvRunLaunchCase 'codex: an unknown word the job kept' 'codex' @{ job = @{ mode = $null; sandbox = 'workspace-write'; sandboxUnknown = 'managed' } }
    New-NvRunLaunchCase 'codex: no sandbox at all' 'codex' @{ job = @{ mode = $null; sandbox = $null } }
    New-NvRunLaunchCase 'codex: network, workspace-write' 'codex' @{ job = @{ network = $true; sandbox = 'workspaceWrite' } }
    New-NvRunLaunchCase 'codex: network, read-only' 'codex' @{ job = @{ network = $true; mode = 'read-only' } }
    New-NvRunLaunchCase 'codex: network, full access' 'codex' @{ job = @{ network = $true; mode = 'danger-full-access' } }
    New-NvRunLaunchCase 'codex: a file that is no image' 'codex' @{ files = @('C:\nvq\j1\notes.md') }
    New-NvRunLaunchCase 'codex: one image' 'codex' @{ files = @('C:\nvq\j1\shot.PNG') }
    New-NvRunLaunchCase 'codex: images and files' 'codex' @{ files = @('C:\nvq\j1\a.jpg', 'C:\nvq\j1\b.txt', 'C:\nvq\j1\c d.webp', 'C:\nvq\j1\e.gif', 'C:\nvq\j1\f.jpeg', 'C:\nvq\j1\g.bmp', 'C:\nvq\j1\.png') }
    New-NvRunLaunchCase 'codex: an image with no extension of its own' 'codex' @{ files = @('C:\nvq\j.png\plain', 'C:\nvq\j1\dot.') }
    New-NvRunLaunchCase 'codex: an empty prompt with an image' 'codex' @{ prompt = ''; files = @('C:\nvq\j1\a.png') }
    New-NvRunLaunchCase 'codex: a codex.cmd with images' 'codex' @{ exe = $codexCmd; files = @('C:\nvq\j1\a b.png', 'C:\nvq\j1\c&d.png') }
    New-NvRunLaunchCase 'codex: a codex.cmd and a quote in an image path' 'codex' @{ exe = $codexCmd; files = @('C:\nvq\j1\a"b.png') }
    New-NvRunLaunchCase 'codex: a codex.cmd and a %name% in an image path, an unknown sandbox' 'codex' @{ exe = $codexCmd; files = @('C:\nvq\%x%\a.png'); job = @{ mode = $null; sandbox = 'managed' } }
    New-NvRunLaunchCase 'codex: an exe takes the same quote' 'codex' @{ files = @('C:\nvq\j1\a"b.png') }
    New-NvRunLaunchCase 'codex: no home' 'codex' @{ job = @{ home = $null } }
    New-NvRunLaunchCase 'codex: an empty home' 'codex' @{ job = @{ home = '' } }
    New-NvRunLaunchCase 'codex: the run settings are Claude''s alone' 'codex' @{ parent = @{ BASH_MAX_TIMEOUT_MS = '60' } }
    # codex: a thread the VS Code sidebar has loaded goes through the bridge, which runs the headless line itself when the sidebar does not take the prompt
    $csBridge = [ordered]@{ exe = 'C:\Program Files\PowerShell\7\pwsh.exe'; script = 'C:\chatq\src\codex-sidebar-run.ps1' }
    New-NvRunLaunchCase 'codex: a sidebar thread runs through the bridge' 'codex' @{ codexSidebar = $true; codexBridge = $csBridge; job = @{ attempts = 1 } }
    New-NvRunLaunchCase 'codex: the bridge carries the try in the queue id' 'codex' @{ codexSidebar = $true; codexBridge = $csBridge; job = @{ attempts = 3 } }
    New-NvRunLaunchCase 'codex: a job with no tries so far' 'codex' @{ codexSidebar = $true; codexBridge = $csBridge }
    New-NvRunLaunchCase 'codex: a sidebar thread with a codex.cmd: the headless line is the cmd''s' 'codex' @{ codexSidebar = $true; codexBridge = $csBridge; exe = $codexCmd; job = @{ attempts = 1 } }
    New-NvRunLaunchCase 'codex: a sidebar thread, network on and a pick of the chat''s: the line keeps both' 'codex' @{ codexSidebar = $true; codexBridge = $csBridge; job = @{ attempts = 1; network = $true; sandbox = 'read-only' } }
    New-NvRunLaunchCase 'codex: a sidebar thread, a prompt with Hangul and a line break' 'codex' @{ codexSidebar = $true; codexBridge = $csBridge; job = @{ attempts = 1 }; prompt = (U '\ud55c\uad6d\uc5b4 \ud504\ub86c\ud504\ud2b8\r\n\ub450 \uc904') }
    New-NvRunLaunchCase 'codex: a sidebar thread with an image goes headless' 'codex' @{ codexSidebar = $true; codexBridge = $csBridge; job = @{ attempts = 1 }; files = @('C:\nvq\j1\a.png') }
    New-NvRunLaunchCase 'codex: a sidebar thread with a run model goes headless' 'codex' @{ codexSidebar = $true; codexBridge = $csBridge; job = @{ attempts = 1; runModel = 'gpt-5' } }
    New-NvRunLaunchCase 'codex: a sidebar thread with a sandbox pick goes headless' 'codex' @{ codexSidebar = $true; codexBridge = $csBridge; job = @{ attempts = 1; mode = 'read-only' } }
    New-NvRunLaunchCase 'codex: a sidebar thread, no CLI' 'codex' @{ codexSidebar = $true; codexBridge = $csBridge; exe = $null }
    New-NvRunLaunchCase 'codex: no sidebar, the bridge unused' 'codex' @{ codexSidebar = $false; codexBridge = $csBridge; job = @{ attempts = 1 } }
    # antigravity: the prompt rides in the arguments, stdin is empty
    $agyCmd = 'C:\Users\a\.gemini\bin\agy.cmd'
    New-NvRunLaunchCase 'antigravity: resume' 'antigravity' @{}
    New-NvRunLaunchCase 'antigravity: the provider in capitals' 'antigravity' @{ job = @{ provider = 'ANTIGRAVITY' } }
    New-NvRunLaunchCase 'antigravity: no CLI' 'antigravity' @{ exe = $null }
    # copilot: the prompt on stdin, a new chat by the id made at queue time
    New-NvRunLaunchCase 'copilotcli: resume' 'copilotcli' @{}
    New-NvRunLaunchCase 'copilotcli: a new chat' 'copilotcli' @{ chatExists = $false; job = @{ kind = 'new' } }
    New-NvRunLaunchCase 'copilotcli: a new chat through copilot.cmd, its title stripped' 'copilotcli' @{ chatExists = $false; exe = 'C:\Users\a\AppData\Roaming\npm\copilot.cmd'; job = @{ kind = 'new'; title = 'say "a & b"' } }
    New-NvRunLaunchCase 'copilotcli: plan, a model and an effort' 'copilotcli' @{ job = @{ mode = 'plan'; runModel = 'gpt-5'; effort = 'high' } }
    New-NvRunLaunchCase 'copilotcli: all tools allowed' 'copilotcli' @{ job = @{ mode = 'bypassPermissions' } }
    New-NvRunLaunchCase 'copilotcli: a mode it has not' 'copilotcli' @{ job = @{ mode = 'acceptEdits' } }
    New-NvRunLaunchCase 'copilotcli: no home, and Claude''s run settings are not its' 'copilotcli' @{ job = @{ home = $null }; parent = @{ BASH_MAX_TIMEOUT_MS = '60' } }
    New-NvRunLaunchCase 'copilotcli: no CLI' 'copilotcli' @{ exe = $null }
    New-NvRunLaunchCase 'copilotcli: a prompt with files names their folder' 'copilotcli' @{ files = $files2 }
    New-NvRunLaunchCase 'antigravity: plan mode' 'antigravity' @{ job = @{ mode = 'plan' } }
    New-NvRunLaunchCase 'antigravity: acceptEdits mode' 'antigravity' @{ job = @{ mode = 'acceptEdits' } }
    New-NvRunLaunchCase 'antigravity: the mode it was queued with' 'antigravity' @{ job = @{ mode = $null; modeAtQueue = 'plan' } }
    New-NvRunLaunchCase 'antigravity: no mode at all' 'antigravity' @{ job = @{ mode = ''; modeAtQueue = '' } }
    New-NvRunLaunchCase 'antigravity: a mode of default' 'antigravity' @{ job = @{ mode = 'default' } }
    New-NvRunLaunchCase 'antigravity: bypassPermissions is refused' 'antigravity' @{ job = @{ mode = 'bypassPermissions' } }
    New-NvRunLaunchCase 'antigravity: a codex sandbox word is refused' 'antigravity' @{ job = @{ mode = 'read-only' } }
    New-NvRunLaunchCase 'antigravity: a model' 'antigravity' @{ job = @{ runModel = 'gemini-3-pro' } }
    New-NvRunLaunchCase 'antigravity: an empty model' 'antigravity' @{ job = @{ runModel = '' } }
    New-NvRunLaunchCase 'antigravity: an effort' 'antigravity' @{ job = @{ effort = 'high' } }
    New-NvRunLaunchCase 'antigravity: a model, an effort and plan mode' 'antigravity' @{ job = @{ mode = 'plan'; runModel = 'm1'; effort = 'low' } }
    New-NvRunLaunchCase 'antigravity: an empty effort' 'antigravity' @{ job = @{ effort = '' } }
    New-NvRunLaunchCase 'antigravity: attachments go under the prompt' 'antigravity' @{ files = $files2 }
    New-NvRunLaunchCase 'antigravity: an empty prompt with an attachment' 'antigravity' @{ prompt = ''; files = @('C:\nvq\j1\a.txt') }
    New-NvRunLaunchCase 'antigravity: a prompt with Hangul and a line break' 'antigravity' @{ prompt = (U '\ud55c\uad6d\uc5b4 \ud504\ub86c\ud504\ud2b8\r\n\ub450 \uc904') }
    New-NvRunLaunchCase 'antigravity: a prompt with a quote, an exe' 'antigravity' @{ prompt = 'say "hi" 50% a&b' }
    New-NvRunLaunchCase 'antigravity: no run settings, no bridge, no version floor' 'antigravity' @{ version = '0.0.1'; permit = $permit; parent = @{ BASH_MAX_TIMEOUT_MS = '60' } }
    New-NvRunLaunchCase 'antigravity: a cwd with Hangul' 'antigravity' @{ job = @{ cwd = (U 'C:\\\ud504\ub85c\uc81d\ud2b8') } }
    New-NvRunLaunchCase 'antigravity: an agy.cmd with a plain prompt' 'antigravity' @{ exe = $agyCmd; prompt = 'fix it' }
    New-NvRunLaunchCase 'antigravity: an agy.cmd and a quote in the prompt' 'antigravity' @{ exe = $agyCmd; prompt = 'say "hi"' }
    New-NvRunLaunchCase 'antigravity: an agy.cmd and a %name% in the prompt' 'antigravity' @{ exe = $agyCmd; prompt = 'run %PATH% now' }
    New-NvRunLaunchCase 'antigravity: an agy.cmd and a line break in the prompt' 'antigravity' @{ exe = $agyCmd; prompt = "one`r`ntwo" }
    New-NvRunLaunchCase 'antigravity: a command line that fits' 'antigravity' @{ prompt = ('x' * 31800) }
    New-NvRunLaunchCase 'antigravity: a command line too long for Windows' 'antigravity' @{ prompt = ('x' * 32100) }
    # a new chat's first run has no id yet: no --conversation, everything else as a resume's
    New-NvRunLaunchCase 'antigravity: a new chat, no id: no --conversation' 'antigravity' @{ job = @{ kind = 'new'; sessionId = ''; path = $null } }
    New-NvRunLaunchCase 'antigravity: a new chat, a null id' 'antigravity' @{ job = @{ kind = 'new'; sessionId = $null; path = $null } }
    New-NvRunLaunchCase 'antigravity: a new chat, plan mode, a model and an effort' 'antigravity' @{ job = @{ kind = 'new'; sessionId = ''; path = $null; mode = 'plan'; runModel = 'm1'; effort = 'low' } }
    New-NvRunLaunchCase 'antigravity: a new chat, accept-edits and an attachment' 'antigravity' @{ job = @{ kind = 'new'; sessionId = ''; path = $null; mode = 'acceptEdits' }; files = $files2 }
    New-NvRunLaunchCase 'antigravity: a new chat run again once it has an id: --conversation' 'antigravity' @{ job = @{ kind = 'new' } }
    # the sidebar's store (<home>\antigravity): agy is told its folder, and while a hub runs the chat goes through the bridge
    $side = '%D%\gemini\antigravity\brain\22222222-2222-4222-8222-222222222222\.system_generated\logs\transcript.jsonl'
    $sideId = '22222222-2222-4222-8222-222222222222'
    $cliStore = '%D%\gemini\antigravity-cli\brain\22222222-2222-4222-8222-222222222222\.system_generated\logs\transcript.jsonl'
    $hub = [ordered]@{ port = 49152 }
    $bridge = [ordered]@{ exe = 'C:\Program Files\PowerShell\7\pwsh.exe'; script = 'C:\chatq\src\agy-hub-run.ps1' }
    New-NvRunLaunchCase 'antigravity: a sidebar chat, no hub: --app_data_dir after --conversation' 'antigravity' @{ job = @{ path = $side; sessionId = $sideId } }
    New-NvRunLaunchCase 'antigravity: a sidebar chat, no hub, plan mode, a model' 'antigravity' @{ job = @{ path = $side; sessionId = $sideId; mode = 'plan'; runModel = 'm1' } }
    New-NvRunLaunchCase 'antigravity: a sidebar chat, no hub, an agy.cmd' 'antigravity' @{ exe = $agyCmd; job = @{ path = $side; sessionId = $sideId } }
    New-NvRunLaunchCase 'antigravity: the CLI''s own store, no flag' 'antigravity' @{ job = @{ path = $cliStore; sessionId = $sideId } }
    New-NvRunLaunchCase 'antigravity: the CLI''s own store ignores a hub' 'antigravity' @{ hub = $hub; bridge = $bridge; job = @{ path = $cliStore; sessionId = $sideId } }
    New-NvRunLaunchCase 'antigravity: a sidebar chat with a hub runs through the bridge' 'antigravity' @{ hub = $hub; bridge = $bridge; job = @{ path = $side; sessionId = $sideId } }
    New-NvRunLaunchCase 'antigravity: a hub run, attachments and Hangul in the prompt' 'antigravity' @{ hub = $hub; bridge = $bridge; job = @{ path = $side; sessionId = $sideId }; files = $files2; prompt = (U '\ud55c\uad6d\uc5b4 \ud504\ub86c\ud504\ud2b8\r\n\ub450 \uc904') }
    New-NvRunLaunchCase 'antigravity: a hub run needs no CLI' 'antigravity' @{ hub = $hub; bridge = $bridge; exe = $null; job = @{ path = $side; sessionId = $sideId } }
    New-NvRunLaunchCase 'antigravity: a hub run of a chat on default mode and empty model' 'antigravity' @{ hub = $hub; bridge = $bridge; job = @{ path = $side; sessionId = $sideId; mode = ''; modeAtQueue = ''; runModel = ''; effort = '' } }
    New-NvRunLaunchCase 'antigravity: a hub run has no command line limit' 'antigravity' @{ hub = $hub; bridge = $bridge; job = @{ path = $side; sessionId = $sideId }; prompt = ('x' * 32100) }
    New-NvRunLaunchCase 'antigravity: a hub takes no plan mode' 'antigravity' @{ hub = $hub; bridge = $bridge; job = @{ path = $side; sessionId = $sideId; mode = 'plan' } }
    New-NvRunLaunchCase 'antigravity: a hub takes no accept-edits mode' 'antigravity' @{ hub = $hub; bridge = $bridge; job = @{ path = $side; sessionId = $sideId; modeAtQueue = 'acceptEdits'; mode = $null } }
    New-NvRunLaunchCase 'antigravity: a hub takes no model' 'antigravity' @{ hub = $hub; bridge = $bridge; job = @{ path = $side; sessionId = $sideId; runModel = 'gemini-3-pro' } }
    New-NvRunLaunchCase 'antigravity: a hub takes no effort' 'antigravity' @{ hub = $hub; bridge = $bridge; job = @{ path = $side; sessionId = $sideId; effort = 'high' } }
    # a provider chatq has no run for: never claude's
    New-NvRunLaunchCase 'gemini: a CLI exists, no run for it' 'claude' @{ job = @{ provider = 'gemini' } }
    New-NvRunLaunchCase 'gemini: in capitals, a CLI exists' 'codex' @{ job = @{ provider = 'GEMINI' } }
    New-NvRunLaunchCase 'an empty provider, a CLI exists' 'claude' @{ job = @{ provider = '' } }
} -Expect {
    param($In, $Name)
    return (Invoke-NvRunLaunch $In $Name)
}
