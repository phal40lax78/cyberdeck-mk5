# tests/vectors/jobs-runas.ps1: native/vectors/jobs-runas.json - a waiting
# job's permission mode or model changed before it sends, as the console's
# run-as chips do it: Set-ChatqJobRunAs (src/commands.ps1) with
# Get-ChatqModelRefusal, Get-ChatqModeRefusal (their exact words, a Codex
# job's sandbox words among them), Get-ChatqJobsById, Save-ChatqJob -Existing
# and Write-ChatqJobLog. Rust: chatq-core's jobedit::set_run_as, read by
# native/crates/chatq-core/tests/jobs_runas_vectors.rs.
#
# An input is a call: the data/ it starts with - files {path, text | hex}, a
# path under data/ with "/" between its names (the folders on the way are
# made), its content as UTF-8 text or as bytes in hex - then id, what (mode or
# model) and value. The caller's copy of the job is what Find-ChatqJob -Exact
# finds in that data/, as the console finds it; then, before the call and
# after that find, later (files written, as a copy of the job's file made by
# hand) and removeLater (paths removed, as a job removed by another shell is).
# The clock is input.now, which Get-ChatqStamp and the jobs.log lines read.
#
# The answer is {result, files, log}. result is what Set-ChatqJobRunAs
# returns: why it could not, or null. files is every file of data/ afterwards
# but logs/jobs.log and the lock files: a .json read back as JSON (its text
# where it does not read), any other as text; by
# path, sorted ordinally. log is jobs.log's lines with the stamp (a time and
# two spaces) cut off.
#
# What the vector leaves out: a number JSON cannot hold (`NaN`), which 5.1
# writes back bare and Rust as text (native/SPEC.md 8; a unit test of
# chatq-core's jobs holds it);
# and a job file removed between Get-ChatqJobsById and
# Save-ChatqJob, which no case can time; Rust says it is gone then, as for a
# job no file holds (a test of native/crates/chatq-core/tests/jobs_runas_vectors.rs
# says so).

$script:NvJobsRunAsNow = '2026-10-19T20:30:15.2500001Z'
$script:NvJobsRunAsId = '20261019-203015-0c0c'

function New-NvJobsRunAsJob {
    # a job as a PowerShell watcher leaves it in its file
    param([string]$Id = $script:NvJobsRunAsId, [string]$State = 'queued', $Seq = 4, [string]$Title = 'Fix the build', [string]$Provider = 'claude', $Mode = $null, $RunModel = $null)
    $at = '2026-10-19T11:00:00.1234567Z'
    $j = [ordered]@{
        v = 1; id = $Id; seq = $Seq; provider = $Provider; sessionId = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b0b'
        title = $Title; group = 'proj'; path = $null; cwd = 'proj'; home = $null; kind = 'prompt'; promptFile = '#4 Fix the build.md'
        mode = $Mode; modeAtQueue = 'default'; model = $null; runModel = $RunModel; first = $null; state = $State
        attempts = 0; retryAs = 'full'; autoContinue = $false; createdAt = $at; startedAt = $null; endedAt = $null
        runnerPid = $null; result = $null; sendNow = $false
        history = @([ordered]@{ at = $at; state = 'queued'; why = 'added' })
    }
    if ($Provider -ieq 'codex') { $j['sandbox'] = 'workspace-write'; $j['network'] = $false }
    if ($State -eq 'running') {
        $j['startedAt'] = '2026-10-19T12:00:00.7654321Z'
        $j['runnerPid'] = 4242
        $j['attempts'] = 1
        $j['history'] = @($j['history'][0], [ordered]@{ at = '2026-10-19T12:00:00.7654321Z'; state = 'running'; why = 'started' })
    }
    return $j
}

function New-NvJobsRunAsFile([string]$Path, [string]$Text) {
    return [ordered]@{ path = $Path; text = $Text }
}

function New-NvJobsRunAsJobFile([string]$Name, $Data) {
    return (New-NvJobsRunAsFile "queue/$Name" (ConvertTo-NvJson $Data -Compress))
}

function Get-NvJobsRunAsStock {
    # the job's file and its prompt
    param($Job = (New-NvJobsRunAsJob))
    return @((New-NvJobsRunAsJobFile "$($Job['id']).json" $Job), (New-NvJobsRunAsFile 'queue/#4 Fix the build.md' "<!-- chatq: prompt for 'Fix the build'. -->`n`nFix it."))
}

function New-NvJobsRunAsCase {
    param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$What, [string]$Value = '', $Files = @(), [string]$Id = $script:NvJobsRunAsId,
        $Later, [string[]]$RemoveLater)
    $in = [ordered]@{ now = $script:NvJobsRunAsNow; id = $Id; what = $What; value = $Value; files = @($Files) }
    if ($Later) { $in['later'] = @($Later) }
    if ($RemoveLater) { $in['removeLater'] = @($RemoveLater) }
    return [ordered]@{ name = $Name; input = $in }
}

function Write-NvJobsRunAsFiles([string]$Data, $Files) {
    $sep = [IO.Path]::DirectorySeparatorChar
    foreach ($f in @($Files)) {
        if (-not $f) { continue }
        $fp = Join-Path $Data ([string]$f.path).Replace('/', $sep)
        $null = New-Item -ItemType Directory -Path (Split-Path $fp -Parent) -Force
        if (Get-NvHas $f 'hex') { [byte[]]$bytes = ConvertFrom-NvHex ([string]$f.hex) } else { [byte[]]$bytes = $script:NvUtf8.GetBytes([string]$f.text) }
        [IO.File]::WriteAllBytes($fp, $bytes)
    }
}

Register-NvVector -Name 'jobs-runas' -About 'a waiting job''s permission mode or model changed before it sends, as the console''s run-as chips do it: Set-ChatqJobRunAs (src/commands.ps1) over the job found again by its id (Get-ChatqJobsById; the twin refusal, a job gone), only while queued, the value trimmed, '''' putting back the chat''s own (the property null), Get-ChatqModelRefusal and Get-ChatqModeRefusal in their exact words (Claude modes, a Codex job''s sandbox words), and its jobs.log line. input: now, files {path under data/, text | hex}, id, what mode|model, value, later (files written after the caller''s copy is found), removeLater (paths removed after). expect: {result: why it could not or null; files: every file of data/ but logs/jobs.log and the locks, a .json read back, by path; log: jobs.log''s lines, the stamp cut off}. Rust: jobedit::set_run_as' -Cases {
    $id = $script:NvJobsRunAsId
    $id2 = '20261019-203016-0c0d'
    $hangul = -join @([char]0xD55C, [char]0xAE00)
    $mk = { param($n, $what, $value, $files, $o) New-NvJobsRunAsCase -Name $n -What $what -Value $value -Files $files @o }
    $codex = { param($m, $r) Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Provider 'codex' -Mode $m -RunModel $r) }
    $agy = { param($m, $r) Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Provider 'antigravity' -Mode $m -RunModel $r) }
    $copy = New-NvJobsRunAsJobFile 'copy of the job.json' (New-NvJobsRunAsJob)

    # --- mode: a Claude job ---------------------------------------------------------
    foreach ($m in 'plan', 'acceptEdits', 'bypassPermissions', 'default', 'auto', 'manual') {
        & $mk "mode: Claude, $m" 'mode' $m (Get-NvJobsRunAsStock) @{}
    }
    & $mk 'mode: Claude, the value is trimmed' 'mode' "  plan `t" (Get-NvJobsRunAsStock) @{}
    & $mk 'mode: Claude, white space of Unicode is trimmed too' 'mode' "$([char]0x00A0)plan$([char]0x2028)" (Get-NvJobsRunAsStock) @{}
    & $mk 'mode: Claude, a mode the job had is replaced' 'mode' 'acceptEdits' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Mode 'plan')) @{}
    & $mk 'mode: Claude, an empty value puts back the chat''s own' 'mode' '' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Mode 'plan')) @{}
    & $mk 'mode: Claude, an empty value on a job with none' 'mode' '' (Get-NvJobsRunAsStock) @{}
    & $mk 'mode: Claude, a value of spaces puts back the chat''s own' 'mode' '   ' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Mode 'plan')) @{}
    & $mk 'mode: Claude, a mode that is no known mode is the user''s word' 'mode' 'Read-Only' (Get-NvJobsRunAsStock) @{}
    & $mk 'mode: Claude, a Korean word' 'mode' "$hangul" (Get-NvJobsRunAsStock) @{}
    & $mk 'mode: Claude, a job with no mode property gets it at the end' 'mode' 'plan' @((New-NvJobsRunAsJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; provider = 'claude'; state = 'queued'; title = 'T'; history = @() }))) @{}
    & $mk 'mode: Claude, the property in another case keeps its spelling' 'mode' 'plan' @((New-NvJobsRunAsJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; provider = 'claude'; state = 'queued'; title = 'T'; Mode = 'default' }))) @{}
    & $mk 'mode: Claude, a job with no provider is a Claude job' 'mode' 'plan' @((New-NvJobsRunAsJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'queued'; title = 'T' }))) @{}
    & $mk 'mode: Claude, the provider in another case' 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Provider 'Claude')) @{}
    & $mk 'mode: Claude, the title with a Korean word' 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Title "$hangul $([char]0xB7) job")) @{}
    & $mk 'mode: Claude, the seq a string' 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Seq '12')) @{}
    & $mk 'mode: Claude, the other jobs'' files are not touched' 'mode' 'plan' (@(Get-NvJobsRunAsStock) + @(Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Id $id2))) @{}
    & $mk 'mode: Claude, a job file named otherwise' 'mode' 'plan' @((New-NvJobsRunAsJobFile 'misnamed.json' (New-NvJobsRunAsJob))) @{}
    & $mk 'mode: Claude, the id''s own name holds another job' 'mode' 'plan' @((New-NvJobsRunAsJobFile "$id.json" (New-NvJobsRunAsJob -Id $id2 -Title 'the other')), (New-NvJobsRunAsJobFile 'mine.json' (New-NvJobsRunAsJob))) @{}
    & $mk 'mode: Claude, another job with a like id is no twin' 'mode' 'plan' (@(Get-NvJobsRunAsStock) + @(New-NvJobsRunAsJobFile "$id-2.json" (New-NvJobsRunAsJob -Id "$id-2"))) @{}
    & $mk 'mode: Claude, a file that is no job is let be' 'mode' 'plan' (@(Get-NvJobsRunAsStock) + @((New-NvJobsRunAsFile 'queue/broken.json' '{"id":"x"'), (New-NvJobsRunAsFile 'queue/note.txt' 'x'))) @{}

    # --- mode: its refusals --------------------------------------------------------------
    foreach ($m in 'read-only', 'workspace-write', 'danger-full-access') {
        & $mk "mode: Claude, $m is a Codex sandbox" 'mode' $m (Get-NvJobsRunAsStock) @{}
    }
    & $mk 'mode: Claude, a Codex sandbox with spaces round it' 'mode' ' read-only ' (Get-NvJobsRunAsStock) @{}
    & $mk 'mode: Claude, a job with no provider, a Codex sandbox' 'mode' 'read-only' @((New-NvJobsRunAsJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; state = 'queued'; title = 'T' }))) @{}

    # --- mode: a Codex job's sandbox ----------------------------------------------------
    foreach ($m in 'read-only', 'workspace-write', 'danger-full-access') {
        & $mk "mode: Codex, $m" 'mode' $m (& $codex $null $null) @{}
    }
    & $mk 'mode: Codex, the value is trimmed' 'mode' ' read-only ' (& $codex $null $null) @{}
    & $mk 'mode: Codex, a sandbox the job had is replaced' 'mode' 'danger-full-access' (& $codex 'read-only' $null) @{}
    & $mk 'mode: Codex, an empty value puts back the chat''s own' 'mode' '' (& $codex 'read-only' $null) @{}
    & $mk 'mode: Codex, the provider in another case' 'mode' 'read-only' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Provider 'Codex')) @{}
    foreach ($m in 'plan', 'acceptEdits', 'default', 'Read-Only', 'READ-ONLY', 'readOnly', 'workspace_write', 'managed') {
        & $mk "mode: Codex, $m is no sandbox" 'mode' $m (& $codex $null $null) @{}
    }
    & $mk 'mode: Codex, a Korean word is no sandbox' 'mode' "$hangul" (& $codex $null $null) @{}

    # --- mode: an Antigravity job's three ---------------------------------------------
    foreach ($m in 'default', 'plan', 'acceptEdits') {
        & $mk "mode: Antigravity, $m" 'mode' $m (& $agy $null $null) @{}
    }
    & $mk 'mode: Antigravity, the value is trimmed' 'mode' ' plan ' (& $agy $null $null) @{}
    & $mk 'mode: Antigravity, a mode the job had is replaced' 'mode' 'acceptEdits' (& $agy 'plan' $null) @{}
    & $mk 'mode: Antigravity, an empty value puts back the chat''s own' 'mode' '' (& $agy 'plan' $null) @{}
    & $mk 'mode: Antigravity, the provider in another case' 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Provider 'Antigravity')) @{}
    foreach ($m in 'bypassPermissions', 'auto', 'manual', 'Plan', 'ACCEPTEDITS', 'accept-edits', 'managed') {
        & $mk "mode: Antigravity, $m is none of its three" 'mode' $m (& $agy $null $null) @{}
    }
    foreach ($m in 'read-only', 'workspace-write', 'danger-full-access') {
        & $mk "mode: Antigravity, $m is a Codex sandbox" 'mode' $m (& $agy $null $null) @{}
    }
    & $mk 'mode: Antigravity, a Codex sandbox with spaces round it' 'mode' ' read-only ' (& $agy $null $null) @{}
    & $mk 'mode: Antigravity, a Korean word' 'mode' "$hangul" (& $agy $null $null) @{}
    & $mk 'mode: Antigravity, a running job is told its state first' 'mode' 'bypassPermissions' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -State 'running' -Provider 'antigravity')) @{}
    & $mk 'mode: Antigravity, twins are said before the word' 'mode' 'bypassPermissions' (& $agy $null $null) @{ Later = @(New-NvJobsRunAsJobFile 'copy.json' (New-NvJobsRunAsJob -Provider 'antigravity')) }
    & $mk 'mode: Antigravity, gone, a word refused is said gone' 'mode' 'bypassPermissions' (& $agy $null $null) @{ RemoveLater = @("queue/$id.json") }

    # --- model --------------------------------------------------------------------------
    foreach ($m in 'opus', 'sonnet', 'claude-opus-4-1', 'opus[1m]', 'haiku', 'gpt-5-codex') {
        & $mk "model: $m" 'model' $m (Get-NvJobsRunAsStock) @{}
    }
    & $mk 'model: the value is trimmed' 'model' "  opus `t" (Get-NvJobsRunAsStock) @{}
    & $mk 'model: white space of Unicode is trimmed too' 'model' "$([char]0x00A0)opus$([char]0x3000)" (Get-NvJobsRunAsStock) @{}
    & $mk 'model: a model the job had is replaced' 'model' 'sonnet' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -RunModel 'opus')) @{}
    & $mk 'model: an empty value puts back the chat''s own' 'model' '' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -RunModel 'opus')) @{}
    & $mk 'model: an empty value on a job with none' 'model' '' (Get-NvJobsRunAsStock) @{}
    & $mk 'model: a value of spaces puts back the chat''s own' 'model' '  ' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -RunModel 'opus')) @{}
    & $mk 'model: the job''s own model is not touched' 'model' 'opus' (Get-NvJobsRunAsStock) @{}
    & $mk 'model: a zero-width space is no space' 'model' "a$([char]0x200B)b" (Get-NvJobsRunAsStock) @{}
    & $mk 'model: a job with no runModel property gets it at the end' 'model' 'opus' @((New-NvJobsRunAsJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; provider = 'claude'; state = 'queued'; title = 'T'; history = @() }))) @{}
    & $mk 'model: the property in another case keeps its spelling' 'model' 'opus' @((New-NvJobsRunAsJobFile "$id.json" ([ordered]@{ id = $id; seq = 4; provider = 'claude'; state = 'queued'; title = 'T'; RunModel = 'x' }))) @{}
    & $mk 'model: a Codex job''s model goes out as -m' 'model' 'gpt-5' (& $codex $null $null) @{}
    & $mk 'model: Codex, an empty value' 'model' '' (& $codex $null 'gpt-5') @{}
    & $mk 'model: the title with a Korean word' 'model' 'opus' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Title "$hangul $([char]0xB7) job")) @{}
    & $mk 'model: an Antigravity job''s model goes out as --model' 'model' 'gemini-3-pro' (& $agy $null $null) @{}
    & $mk 'model: Antigravity, an empty value' 'model' '' (& $agy $null 'gemini-3-pro') @{}
    & $mk 'model: Antigravity, a space inside' 'model' 'gemini 3' (& $agy $null $null) @{}

    # --- model: its refusals ------------------------------------------------------------
    & $mk 'model: a space inside' 'model' 'my model' (Get-NvJobsRunAsStock) @{}
    & $mk 'model: a quote inside' 'model' 'a"b' (Get-NvJobsRunAsStock) @{}
    & $mk 'model: a percent sign inside' 'model' '50%' (Get-NvJobsRunAsStock) @{}
    & $mk 'model: a tab inside' 'model' "a`tb" (Get-NvJobsRunAsStock) @{}
    & $mk 'model: a line break inside' 'model' "a`r`nb" (Get-NvJobsRunAsStock) @{}
    & $mk 'model: a no-break space inside' 'model' "a$([char]0x00A0)b" (Get-NvJobsRunAsStock) @{}
    & $mk 'model: the refused name is said trimmed' 'model' "  my model  " (Get-NvJobsRunAsStock) @{}
    & $mk 'model: a Codex job, a space inside' 'model' 'gpt 5' (& $codex $null $null) @{}
    & $mk 'model: a single quote is no matter' 'model' "it's" (Get-NvJobsRunAsStock) @{}

    # --- only while it waits -------------------------------------------------------------
    foreach ($s in 'running', 'done', 'failed', 'needs-input', 'skipped', 'cancelling') {
        & $mk "state: a $s job, mode" 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -State $s)) @{}
        & $mk "state: a $s job, model" 'model' 'opus' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -State $s)) @{}
    }
    & $mk 'state: a running job is told its state before the value is looked at' 'model' 'a b' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -State 'running')) @{}
    & $mk 'state: a running Codex job, a Claude mode' 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -State 'running' -Provider 'codex')) @{}
    & $mk 'state: the state in another case is queued' 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -State 'Queued')) @{}
    & $mk 'state: the state in capitals is queued' 'model' 'opus' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -State 'QUEUED')) @{}
    & $mk 'state: a running job with a seq a string' 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -State 'running' -Seq '12')) @{}
    & $mk 'state: a job that has the watcher''s start in its file' 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -State 'running' -Mode 'default')) @{}

    # --- the refusals, said for the chat's own provider -----------------------------------
    & $mk 'refused: a Claude mode for a Codex job names the Codex chat' 'mode' 'plan' (& $codex $null $null) @{}
    & $mk 'refused: a Codex sandbox for a Claude job names the Claude chat' 'mode' 'read-only' (Get-NvJobsRunAsStock) @{}
    & $mk 'refused: the file is as it was' 'mode' 'plan' (& $codex 'read-only' 'gpt-5') @{}
    & $mk 'refused: a Codex sandbox for an Antigravity job names the Antigravity chat' 'mode' 'read-only' (& $agy 'plan' 'gemini-3-pro') @{}
    & $mk 'refused: a Claude mode for an Antigravity job, the file is as it was' 'mode' 'bypassPermissions' (& $agy 'plan' 'gemini-3-pro') @{}

    # --- twins: an id two job files hold is no one job ----------------------------------------
    & $mk 'twin: two job files hold the id' 'mode' 'plan' (Get-NvJobsRunAsStock) @{ Later = @($copy) }
    & $mk 'twin: two job files hold the id, model' 'model' 'opus' (Get-NvJobsRunAsStock) @{ Later = @($copy) }
    & $mk 'twin: three job files hold the id' 'mode' 'plan' (Get-NvJobsRunAsStock) @{ Later = @($copy, (New-NvJobsRunAsJobFile 'another copy.json' (New-NvJobsRunAsJob))) }
    & $mk 'twin: the id in two cases' 'mode' 'plan' (Get-NvJobsRunAsStock) @{ Later = @(New-NvJobsRunAsJobFile 'upper.json' (New-NvJobsRunAsJob -Id $id.ToUpperInvariant())) }
    & $mk 'twin: the other one is running, the state is not asked' 'mode' 'plan' (Get-NvJobsRunAsStock) @{ Later = @(New-NvJobsRunAsJobFile 'copy.json' (New-NvJobsRunAsJob -State 'running')) }
    & $mk 'twin: a value that would be refused, the twin is said first' 'mode' 'read-only' (Get-NvJobsRunAsStock) @{ Later = @($copy) }
    & $mk 'twin: the seq of the caller''s copy is said' 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Seq '12')) @{ Later = @($copy) }

    # --- gone ---------------------------------------------------------------------------------
    $own = "queue/$id.json"
    & $mk 'gone: the job file is removed after it is found' 'mode' 'plan' (Get-NvJobsRunAsStock) @{ RemoveLater = @($own) }
    & $mk 'gone: the model chip' 'model' 'opus' (Get-NvJobsRunAsStock) @{ RemoveLater = @($own) }
    & $mk 'gone: an empty value' 'mode' '' (Get-NvJobsRunAsStock) @{ RemoveLater = @($own) }
    & $mk 'gone: a job file named otherwise' 'mode' 'plan' @((New-NvJobsRunAsJobFile 'misnamed.json' (New-NvJobsRunAsJob))) @{ RemoveLater = @('queue/misnamed.json') }
    & $mk 'gone: the caller''s copy is not queued, said so' 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -State 'running')) @{ RemoveLater = @($own) }
    & $mk 'gone: a model that would be refused, said so' 'model' 'a b' (Get-NvJobsRunAsStock) @{ RemoveLater = @($own) }
    & $mk 'gone: a Codex sandbox for a Claude job, said so' 'mode' 'read-only' (Get-NvJobsRunAsStock) @{ RemoveLater = @($own) }
    & $mk 'gone: a Claude mode for a Codex job, said so' 'mode' 'plan' (& $codex $null $null) @{ RemoveLater = @($own) }
    & $mk 'gone: the other jobs'' files are not touched' 'mode' 'plan' (@(Get-NvJobsRunAsStock) + @(Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Id $id2))) @{ RemoveLater = @($own) }
    & $mk 'gone: the seq of the caller''s copy is said' 'mode' 'plan' (Get-NvJobsRunAsStock (New-NvJobsRunAsJob -Seq '12')) @{ RemoveLater = @($own) }
    & $mk 'gone: another job''s file takes its place' 'mode' 'plan' (Get-NvJobsRunAsStock) @{ RemoveLater = @($own); Later = @(New-NvJobsRunAsJobFile 'other.json' (New-NvJobsRunAsJob -Id $id2)) }

    # --- the files read as they are ----------------------------------------------------------
    $bom = 'efbbbf' + (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes((ConvertTo-NvJson (New-NvJobsRunAsJob) -Compress))))
    & $mk 'file: a job file with a BOM is written without it' 'mode' 'plan' @([ordered]@{ path = "queue/$id.json"; hex = $bom }) @{}
    & $mk 'file: a job file with a BOM, a refusal' 'mode' 'read-only' @([ordered]@{ path = "queue/$id.json"; hex = $bom }) @{}
    & $mk 'file: a job file that is pretty printed' 'mode' 'plan' @((New-NvJobsRunAsFile "queue/$id.json" (ConvertTo-NvJson (New-NvJobsRunAsJob)))) @{}
    & $mk 'file: a job file with a lone surrogate escape' 'mode' 'plan' @((New-NvJobsRunAsFile "queue/$id.json" ('{"id":"' + $id + '","seq":4,"provider":"claude","state":"queued","title":"a \ud800 b","history":[]}'))) @{}
    & $mk 'file: a job file with a lone surrogate escape, model' 'model' 'opus' @((New-NvJobsRunAsFile "queue/$id.json" ('{"id":"' + $id + '","seq":4,"provider":"claude","state":"queued","title":"a \ud800 b","history":[]}'))) @{}
    $badHex = (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes(('{"id":"' + $id + '","seq":4,"provider":"claude","state":"queued","title":"a')))) + 'ff' + (ConvertTo-NvHex ([Text.Encoding]::UTF8.GetBytes('b","history":[]}')))
    & $mk 'file: a job file with a byte that is no UTF-8' 'mode' 'plan' @([ordered]@{ path = "queue/$id.json"; hex = $badHex }) @{}
    & $mk 'file: a job file that is a list of one job' 'mode' 'plan' @((New-NvJobsRunAsFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvJobsRunAsJob) -Compress) + ']'))) @{}
    & $mk 'file: a job file that is a list of one job, model' 'model' 'opus' @((New-NvJobsRunAsFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvJobsRunAsJob) -Compress) + ']'))) @{}
    & $mk 'file: a job file that is a list of one job, a refusal is said here' 'model' 'a b' @((New-NvJobsRunAsFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvJobsRunAsJob) -Compress) + ']'))) @{}
    & $mk 'file: a job file that is a list of one job, running' 'mode' 'plan' @((New-NvJobsRunAsFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvJobsRunAsJob -State 'running') -Compress) + ']'))) @{}
} -Expect {
    param($In, $Name)
    $d = Enter-NvData $Name
    $sep = [IO.Path]::DirectorySeparatorChar
    Write-NvJobsRunAsFiles $d $In.files
    $r = Use-NvClock ([string]$In.now) {
        $j = Find-ChatqJob ([string]$In.id) -Exact
        if (-not $j) { throw "no job $($In.id) to start from" }
        Write-NvJobsRunAsFiles $d $In.later
        foreach ($p in @($In.removeLater)) { if ($p) { Remove-Item -LiteralPath (Join-Path $d ([string]$p).Replace('/', $sep)) -Force } }
        $no = Set-ChatqJobRunAs $j ([string]$In.what) ([string]$In.value)
        if ($null -eq $no) { $null } else { [string]$no }
    }

    $rels = [string[]]@(Get-ChildItem -LiteralPath $d -Recurse -Force -File -EA SilentlyContinue | ForEach-Object {
            $rel = $_.FullName.Substring($d.Length + 1).Replace($sep, '/')
            if ($rel -ne 'logs/jobs.log' -and -not $rel.EndsWith('.lock', [StringComparison]::Ordinal)) { $rel }
        })
    [Array]::Sort($rels, [StringComparer]::Ordinal)
    $files = [ordered]@{}
    foreach ($rel in $rels) {
        $text = $script:NvUtf8.GetString([IO.File]::ReadAllBytes((Join-Path $d $rel.Replace('/', $sep))))
        $v = $text
        if ($rel.EndsWith('.json', [StringComparison]::Ordinal)) { try { $v = Read-NvJson $text } catch { $v = $text } }
        $files[$rel] = $v
    }
    $res = [ordered]@{ result = $r; files = $files; log = @() }
    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
    if (Test-Path -LiteralPath $lp) {
        $parts = [IO.File]::ReadAllText($lp, $script:NvUtf8).Split("`n")
        if ($parts[$parts.Count - 1] -eq '') { $parts = $parts[0..($parts.Count - 2)] }
        $res.log = @(foreach ($line in $parts) { [regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') })
    }
    return $res
}
