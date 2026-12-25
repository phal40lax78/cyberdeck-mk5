# tests/vectors/overlay-consolejob-runas.ps1:
# native/vectors/overlay-consolejob-runas.json, the run-as chips of the Slint
# console's details pane, mode and model, answered by the console itself
# (native/overlay/collect/src/consolejob.rs): the `console-job` step's
# Invoke-ChatOverlayConsoleJob (src/overlay-host.ps1) for the acts mode and
# model - its words ("#4 runs in plan", "on the model its chat has", a Codex
# job's sandbox and the " - and the chat keeps it for later jobs" of
# Get-ChatqCodexStickSay), its tone (a refusal is warn), whether the act
# happened, and its request {job, seq, wake} - and the files each leaves. The
# job file write itself is the vector jobs-runas; this one pins the words. The
# runner is native/overlay/collect/tests/consolejob_runas.rs.
#
# An input is one call: the data/ it starts with - files {path, text | hex}, a
# path under data/ with "/" between its names, its content as UTF-8 text or as
# bytes in hex - and args {id, act, value, text}, as the console sends them.
# The clock is input.now, which Get-ChatqStamp and the jobs.log lines read.
# viaStep: the call is one the console leaves to the step - an act that is no
# button. The answer is the step's; the Rust side answers
# none and writes nothing, which its runner asserts, and compares nothing else.
#
# The answer is {answer, files, log}. answer is {text, tone, done, request}
# as New-ChatOverlayConsoleAnswer makes it. files is every file of data/
# afterwards but logs/jobs.log and the lock files: a .json read back as JSON
# (all text in a viaStep case), any other as text; by path, sorted ordinally.
# log is jobs.log's lines with the stamp cut off.

$script:NvConsoleRunAsNow = '2026-10-19T20:30:15.2500001Z'
$script:NvConsoleRunAsId = '20261019-203015-0c0c'

function New-NvConsoleRunAsData {
    # a Codex job holds the sandbox its chat last ran in; -NoSandbox: it holds none
    param([string]$Id = $script:NvConsoleRunAsId, [string]$State = 'queued', $Seq = 4, [string]$Title = 'Fix the build', [string]$Provider = 'claude', $Sandbox = 'workspace-write', [switch]$NoSandbox, $Mode = $null, $RunModel = $null)
    $at = '2026-10-19T11:00:00.1234567Z'
    $j = [ordered]@{
        v = 1; id = $Id; seq = $Seq; provider = $Provider; sessionId = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b0b'
        title = $Title; group = 'proj'; path = $null; cwd = 'proj'; home = $null; kind = 'prompt'; promptFile = '#4 Fix the build.md'
        mode = $Mode; modeAtQueue = 'default'; model = $null; runModel = $RunModel; first = $null; state = $State
        attempts = 0; retryAs = 'full'; autoContinue = $false; createdAt = $at; startedAt = $null; endedAt = $null
        runnerPid = $null; result = $null; sendNow = $false
        history = @([ordered]@{ at = $at; state = 'queued'; why = 'added' })
    }
    if ($Provider -ieq 'codex') {
        if (-not $NoSandbox) { $j['sandbox'] = $Sandbox }
        $j['network'] = $false
    }
    if ($State -eq 'running') {
        $j['startedAt'] = '2026-10-19T12:00:00.7654321Z'
        $j['runnerPid'] = 4242
        $j['attempts'] = 1
        $j['history'] = @($j['history'][0], [ordered]@{ at = '2026-10-19T12:00:00.7654321Z'; state = 'running'; why = 'started' })
    }
    return $j
}

function New-NvConsoleRunAsFile([string]$Path, [string]$Text) {
    return [ordered]@{ path = $Path; text = $Text }
}

function Get-NvConsoleRunAsStock {
    # a job's files: its job file and its prompt
    param($Job = (New-NvConsoleRunAsData))
    return @((New-NvConsoleRunAsFile "queue/$($Job['id']).json" (ConvertTo-NvJson $Job -Compress)), (New-NvConsoleRunAsFile 'queue/#4 Fix the build.md' "<!-- chatq: prompt for 'Fix the build'. -->`n`nFix it."))
}

function New-NvConsoleRunAsCase {
    param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Act, $Files = @(), [string]$Id = $script:NvConsoleRunAsId,
        [string]$Value = '', [switch]$ViaStep)
    $in = [ordered]@{ now = $script:NvConsoleRunAsNow; files = @($Files) }
    $in['args'] = [ordered]@{ id = $Id; act = $Act; value = $Value; text = '' }
    if ($ViaStep) { $in['viaStep'] = $true }
    return [ordered]@{ name = $Name; input = $in }
}

Register-NvVector -Name 'overlay-consolejob-runas' -About 'the run-as chips of the Slint console''s details pane, mode and model, answered by the console itself (native/overlay/collect/src/consolejob.rs): Invoke-ChatOverlayConsoleJob (src/overlay-host.ps1) for the acts mode and model - its words (runs in or on the value, the mode, model or sandbox its chat has, a Codex sandbox that sticks with the chat), its tone (a refusal is warn), done and request {job, seq, wake} - over a data/ folder, and the files and jobs.log lines each leaves. input: now, files {path under data/, text | hex}, args {id, act, value, text}, viaStep (an act that is no button: the Rust side answers none and writes nothing). expect: {answer: {text, tone, done, request}; files: every file of data/ but logs/jobs.log and the locks, a .json read back, by path; log: jobs.log''s lines, the stamp cut off}' -Cases {
    $id = $script:NvConsoleRunAsId
    $id2 = '20261019-203016-0c0d'
    $hangul = -join @([char]0xD55C, [char]0xAE00)
    $mk = { param($n, $act, $value, $files, $o, [switch]$ViaStep) New-NvConsoleRunAsCase -Name $n -Act $act -Value $value -Files $files -ViaStep:$ViaStep @o }
    $codex = { param($sandbox) Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Provider 'codex' -Sandbox $sandbox) }
    $copy = New-NvConsoleRunAsFile 'queue/copy of the job.json' (ConvertTo-NvJson (New-NvConsoleRunAsData) -Compress)

    # --- the job is gone -------------------------------------------------------------------
    foreach ($a in 'mode', 'model') {
        & $mk "$a`: no job file" $a 'plan' @() @{}
        & $mk "$a`: another job's file only" $a 'plan' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Id $id2)) @{}
        & $mk "$a`: an id in two job files is no job" $a 'plan' (@(Get-NvConsoleRunAsStock) + @($copy)) @{}
    }

    # --- mode: a Claude job ---------------------------------------------------------------
    foreach ($m in 'plan', 'acceptEdits', 'bypassPermissions', 'default') {
        & $mk "mode: Claude, $m" 'mode' $m (Get-NvConsoleRunAsStock) @{}
    }
    & $mk 'mode: Claude, the chat''s own' 'mode' '' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Mode 'plan')) @{}
    & $mk 'mode: Claude, the value is said as it came' 'mode' ' plan ' (Get-NvConsoleRunAsStock) @{}
    & $mk 'mode: Claude, a value of spaces is said as it came, and puts back the chat''s own' 'mode' '   ' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Mode 'plan')) @{}
    & $mk 'mode: Claude, the seq a string' 'mode' 'plan' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Seq '12')) @{}
    & $mk 'mode: Claude, a Korean title' 'mode' 'plan' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Title "$hangul $([char]0xB7) job")) @{}
    & $mk 'mode: Claude, the provider in another case' 'mode' 'plan' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Provider 'Claude')) @{}
    & $mk 'mode: Claude, found by its id with a # before it' 'mode' 'plan' (Get-NvConsoleRunAsStock) @{ Id = "#$id" }
    & $mk 'mode: Claude, found by its id in upper case, the job''s own id said' 'mode' 'plan' (Get-NvConsoleRunAsStock) @{ Id = $id.ToUpperInvariant() }
    & $mk 'mode: Claude, the other jobs'' files are not touched' 'mode' 'plan' (@(Get-NvConsoleRunAsStock) + @(Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Id $id2))) @{}
    foreach ($m in 'read-only', 'workspace-write', 'danger-full-access', ' read-only ') {
        & $mk "mode: Claude, '$m' is a Codex sandbox, refused" 'mode' $m (Get-NvConsoleRunAsStock) @{}
    }

    # --- mode: a Codex job's sandbox -------------------------------------------------------
    foreach ($m in 'read-only', 'workspace-write', 'danger-full-access') {
        & $mk "mode: Codex, $m, the chat in workspace-write" 'mode' $m (& $codex 'workspace-write') @{}
    }
    & $mk 'mode: Codex, the chat''s own' 'mode' '' (& $codex 'workspace-write') @{}
    & $mk 'mode: Codex, a value of spaces says nothing sticks' 'mode' '  ' (& $codex 'workspace-write') @{}
    & $mk 'mode: Codex, the provider in another case' 'mode' 'read-only' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Provider 'Codex')) @{}
    foreach ($m in 'plan', 'Read-Only', 'readOnly', 'managed') {
        & $mk "mode: Codex, $m is no sandbox, refused" 'mode' $m (& $codex 'workspace-write') @{}
    }

    # --- what sticks: the pick against the sandbox the chat's job holds ------------------------
    $stick = @(
        @('read-only', 'read-only'), @('read-only', 'workspace-write'), @('read-only', 'danger-full-access'),
        @('workspace-write', 'read-only'), @('workspace-write', 'workspace-write'), @('workspace-write', 'danger-full-access'),
        @('danger-full-access', 'read-only'), @('danger-full-access', 'workspace-write'), @('danger-full-access', 'danger-full-access'),
        @('readOnly', 'read-only'), @('readOnly', 'workspace-write'), @('workspaceWrite', 'workspace-write'), @('workspaceWrite', 'read-only'),
        @('dangerFullAccess', 'danger-full-access'), @('dangerFullAccess', 'read-only'), @('DangerFullAccess', 'danger-full-access'),
        @('READ-ONLY', 'read-only'), @('READ-ONLY', 'workspace-write'), @('Read-Only', 'read-only'), @(' read-only ', 'read-only'), @(' read-only ', 'workspace-write'),
        @('managed', 'workspace-write'), @('managed', 'read-only'), @('externalSandbox', 'danger-full-access'), @('workspace_write', 'workspace-write'), @('workspace_write', 'read-only'),
        @('', 'read-only'), @('', 'workspace-write')
    )
    foreach ($s in $stick) {
        & $mk "stick: the chat's sandbox '$($s[0])', picked $($s[1])" 'mode' $s[1] (& $codex $s[0]) @{}
    }
    & $mk 'stick: the picked sandbox with spaces round it says nothing' 'mode' ' read-only ' (& $codex 'workspace-write') @{}
    & $mk 'stick: a job that holds no sandbox' 'mode' 'read-only' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Provider 'codex' -NoSandbox)) @{}
    & $mk 'stick: a job that holds no sandbox, workspace-write picked' 'mode' 'workspace-write' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Provider 'codex' -NoSandbox)) @{}
    & $mk 'stick: a job that holds a null sandbox' 'mode' 'read-only' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Provider 'codex' -Sandbox $null)) @{}
    & $mk 'stick: a Claude job never says it' 'mode' 'plan' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Sandbox 'read-only')) @{}
    & $mk 'stick: a model never says it' 'model' 'opus' (& $codex 'read-only') @{}

    # --- model --------------------------------------------------------------------------------
    foreach ($m in 'opus', 'sonnet', 'claude-opus-4-1') {
        & $mk "model: Claude, $m" 'model' $m (Get-NvConsoleRunAsStock) @{}
    }
    & $mk 'model: Claude, the chat''s own' 'model' '' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -RunModel 'opus')) @{}
    & $mk 'model: Claude, the value is said as it came' 'model' ' opus ' (Get-NvConsoleRunAsStock) @{}
    & $mk 'model: Claude, a value of spaces' 'model' '  ' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -RunModel 'opus')) @{}
    & $mk 'model: Claude, the seq a string' 'model' 'opus' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -Seq '12')) @{}
    & $mk 'model: Codex, goes out as -m' 'model' 'gpt-5' (& $codex 'workspace-write') @{}
    & $mk 'model: Codex, the chat''s own' 'model' '' (& $codex 'workspace-write') @{}
    foreach ($m in 'my model', 'a"b', '50%', ' a b ') {
        & $mk "model: '$m' is refused" 'model' $m (Get-NvConsoleRunAsStock) @{}
    }
    & $mk 'model: Codex, a name with a space is refused' 'model' 'gpt 5' (& $codex 'workspace-write') @{}

    # --- only while it waits --------------------------------------------------------------------
    foreach ($s in 'running', 'done', 'failed', 'needs-input', 'skipped', 'cancelling') {
        & $mk "state: a $s job, mode" 'mode' 'plan' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -State $s)) @{}
        & $mk "state: a $s job, model" 'model' 'opus' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -State $s)) @{}
    }
    & $mk 'state: a running Codex job, a sandbox' 'mode' 'read-only' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -State 'running' -Provider 'codex')) @{}
    & $mk 'state: the state in another case is queued' 'mode' 'plan' (Get-NvConsoleRunAsStock (New-NvConsoleRunAsData -State 'Queued')) @{}

    # --- the files as they read (SPEC 2.2), and acts that are no button -----------------------------------------
    $lone = '{"id":"' + $id + '","seq":4,"provider":"claude","state":"queued","title":"a \ud800 b","history":[]}'
    $loneCodex = '{"id":"' + $id + '","seq":4,"provider":"codex","sandbox":"workspace-write","state":"queued","title":"a \ud800 b","history":[]}'
    & $mk 'file: mode, a job file with a lone surrogate escape' 'mode' 'plan' @((New-NvConsoleRunAsFile "queue/$id.json" $lone)) @{}
    & $mk 'file: model, a job file with a lone surrogate escape' 'model' 'opus' @((New-NvConsoleRunAsFile "queue/$id.json" $lone)) @{}
    & $mk 'file: a Codex sandbox, a job file with a lone surrogate escape' 'mode' 'read-only' @((New-NvConsoleRunAsFile "queue/$id.json" $loneCodex)) @{}
    & $mk 'file: mode, a job file that is a list of one job' 'mode' 'plan' @((New-NvConsoleRunAsFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvConsoleRunAsData) -Compress) + ']'))) @{}
    & $mk 'step: an act in another case is no button' 'Mode' 'plan' (Get-NvConsoleRunAsStock) @{} -ViaStep
    & $mk 'step: an act in another case is no button, model' 'MODEL' 'opus' (Get-NvConsoleRunAsStock) @{} -ViaStep
} -Expect {
    param($In, $Name)
    $d = Enter-NvData $Name
    $sep = [IO.Path]::DirectorySeparatorChar
    foreach ($f in @($In.files)) {
        $fp = Join-Path $d ([string]$f.path).Replace('/', $sep)
        $null = New-Item -ItemType Directory -Path (Split-Path $fp -Parent) -Force
        if (Get-NvHas $f 'hex') { [byte[]]$bytes = ConvertFrom-NvHex ([string]$f.hex) } else { [byte[]]$bytes = $script:NvUtf8.GetBytes([string]$f.text) }
        [IO.File]::WriteAllBytes($fp, $bytes)
    }
    $r = Use-NvClock ([string]$In.now) { Invoke-ChatOverlayConsoleJob $In.args }

    $rels = [string[]]@(Get-ChildItem -LiteralPath $d -Recurse -Force -File -EA SilentlyContinue | ForEach-Object {
            $rel = $_.FullName.Substring($d.Length + 1).Replace($sep, '/')
            if ($rel -ne 'logs/jobs.log' -and -not $rel.EndsWith('.lock', [StringComparison]::Ordinal)) { $rel }
        })
    [Array]::Sort($rels, [StringComparer]::Ordinal)
    $files = [ordered]@{}
    foreach ($rel in $rels) {
        $text = $script:NvUtf8.GetString([IO.File]::ReadAllBytes((Join-Path $d $rel.Replace('/', $sep))))
        $v = $text
        if (-not (Get-NvHas $In 'viaStep') -and $rel.EndsWith('.json', [StringComparison]::Ordinal)) { try { $v = Read-NvJson $text } catch { $v = $text } }
        $files[$rel] = $v
    }
    $res = [ordered]@{ answer = [ordered]@{ text = [string]$r.Text; tone = [string]$r.Tone; done = [bool]$r.Done; request = $r.Request }; files = $files; log = @() }
    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
    if (Test-Path -LiteralPath $lp) {
        $parts = [IO.File]::ReadAllText($lp, $script:NvUtf8).Split("`n")
        if ($parts[$parts.Count - 1] -eq '') { $parts = $parts[0..($parts.Count - 2)] }
        $res.log = @(foreach ($line in $parts) { [regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') })
    }
    return $res
}
