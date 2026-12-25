# tests/vectors/overlay-consolejob.ps1: native/vectors/overlay-consolejob.json,
# a job button of the Slint console's details pane, answered by the console
# itself (native/overlay/collect/src/consolejob.rs): the `console-job` step's
# Invoke-ChatOverlayConsoleJob (src/overlay-host.ps1) for the acts now, first,
# turn, cancel and save - its words, its tone, whether the act happened, and
# its request {job, seq, wake} - and the files each leaves. The runner is
# native/overlay/collect/tests/consolejob.rs. mode and model are pinned by
# overlay-consolejob-runas, requeue by overlay-consolejob-requeue.
#
# An input is one call: the data/ it starts with - files {path, text | hex}, a
# path under data/ with "/" between its names, its content as UTF-8 text or as
# bytes in hex; hold, paths of files the call finds open in another process
# with no sharing, for the whole call (data/watcher.lock held is a watcher
# alive, Test-ChatqWatcherAlive) - and args {id, act, value, text}, as the
# console sends them. The clock is input.now, which Get-ChatqStamp and the
# jobs.log lines read.
# viaStep: the call is one the console leaves to the step - an act that is no
# button. The answer is the step's; the Rust side answers none and writes
# nothing, which its runner asserts, and compares nothing else.
#
# The answer is {answer, files, log}. answer is {text, tone, done, request}
# as New-ChatOverlayConsoleAnswer makes it. files is every file of data/
# afterwards but logs/jobs.log and the lock files: a .json read back as JSON
# (all text in a viaStep case), any other as text; by path, sorted ordinally.
# log is jobs.log's lines with the stamp cut off.

$script:NvConsoleJobNow = '2026-10-19T20:30:15.2500001Z'
$script:NvConsoleJobId = '20261019-203015-0c0c'

function New-NvConsoleJobData {
    param([string]$Id = $script:NvConsoleJobId, [string]$State = 'queued', $Seq = 4, [string]$Title = 'Fix the build', [string]$PromptFile = '#4 Fix the build.md')
    $at = '2026-10-19T11:00:00.1234567Z'
    $j = [ordered]@{
        v = 1; id = $Id; seq = $Seq; provider = 'claude'; sessionId = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b0b'
        title = $Title; group = 'proj'; path = $null; cwd = 'proj'; home = $null; kind = 'prompt'; promptFile = $PromptFile
        mode = $null; modeAtQueue = 'default'; model = $null; runModel = $null; first = $null; state = $State
        attempts = 0; retryAs = 'full'; autoContinue = $false; createdAt = $at; startedAt = $null; endedAt = $null
        runnerPid = $null; result = $null; sendNow = $false
        history = @([ordered]@{ at = $at; state = 'queued'; why = 'added' })
    }
    if ($State -eq 'running') {
        $j['startedAt'] = '2026-10-19T12:00:00.7654321Z'
        $j['runnerPid'] = 4242
        $j['attempts'] = 1
        $j['history'] = @($j['history'][0], [ordered]@{ at = '2026-10-19T12:00:00.7654321Z'; state = 'running'; why = 'started' })
    }
    return $j
}

function New-NvConsoleJobFile([string]$Path, [string]$Text) {
    return [ordered]@{ path = $Path; text = $Text }
}

function Get-NvConsoleJobStock {
    # a job's files: its job file and its prompt, with the head the queue writes
    param([string]$State = 'queued', [string]$Id = $script:NvConsoleJobId, $Seq = 4, [string]$Prompt = "<!-- chatq: prompt for 'Fix the build'. -->`n`nFix it.")
    return @((New-NvConsoleJobFile "queue/$Id.json" (ConvertTo-NvJson (New-NvConsoleJobData -Id $Id -State $State -Seq $Seq) -Compress)), (New-NvConsoleJobFile 'queue/#4 Fix the build.md' $Prompt))
}

function Get-NvConsoleJobWith {
    # a job file with fields set over the stock's, in the order given
    param($Set, [string]$State = 'queued')
    $j = New-NvConsoleJobData -State $State
    foreach ($k in $Set.Keys) { $j[$k] = $Set[$k] }
    return @((New-NvConsoleJobFile "queue/$script:NvConsoleJobId.json" (ConvertTo-NvJson $j -Compress)))
}

function New-NvConsoleJobCase {
    param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Act, $Files = @(), [string]$Id = $script:NvConsoleJobId,
        [string]$Value = '', [string]$Text = '', [string[]]$Hold, [switch]$ViaStep)
    $in = [ordered]@{ now = $script:NvConsoleJobNow; files = @($Files) }
    if ($Hold) { $in['hold'] = @($Hold) }
    $in['args'] = [ordered]@{ id = $Id; act = $Act; value = $Value; text = $Text }
    if ($ViaStep) { $in['viaStep'] = $true }
    return [ordered]@{ name = $Name; input = $in }
}

Register-NvVector -Name 'overlay-consolejob' -About 'a job button of the Slint console''s details pane, answered by the console itself (native/overlay/collect/src/consolejob.rs): Invoke-ChatOverlayConsoleJob (src/overlay-host.ps1) for now, first, turn, cancel and save - its words, tone, done and request {job, seq, wake} - over a data/ folder, and the files and jobs.log lines each leaves. input: now, files {path under data/, text | hex}, hold (paths held open with no sharing for the call: data/watcher.lock held is a watcher alive), args {id, act, value, text}, viaStep (an act that is no button: the Rust side answers none and writes nothing). expect: {answer: {text, tone, done, request}; files: every file of data/ but logs/jobs.log and the locks, a .json read back, by path; log: jobs.log''s lines, the stamp cut off}' -Cases {
    $id = $script:NvConsoleJobId
    $id2 = '20261019-203016-0c0d'
    $hangul = -join @([char]0xD55C, [char]0xAE00)
    $lock = @(New-NvConsoleJobFile 'watcher.lock' '')
    $mk = { param($n, $act, $files, $o, [switch]$ViaStep) New-NvConsoleJobCase -Name $n -Act $act -Files $files -ViaStep:$ViaStep @o }
    $copy = New-NvConsoleJobFile 'queue/copy of the job.json' (ConvertTo-NvJson (New-NvConsoleJobData) -Compress)

    # --- the job is gone ---------------------------------------------------------------
    foreach ($a in 'now', 'first', 'turn', 'cancel', 'save') {
        & $mk "$a`: no job file" $a @() @{ Text = 'new' }
        & $mk "$a`: another job's file only" $a (Get-NvConsoleJobStock -Id $id2) @{ Text = 'new' }
        & $mk "$a`: an id in two job files is no job" $a (@(Get-NvConsoleJobStock) + @($copy)) @{ Text = 'new' }
    }
    & $mk 'gone: an empty id' 'first' (Get-NvConsoleJobStock) @{ Id = '' }
    & $mk 'gone: an id of spaces' 'first' (Get-NvConsoleJobStock) @{ Id = '  ' }
    & $mk 'gone: a part of the id is not the job' 'first' (Get-NvConsoleJobStock) @{ Id = '20261019-203015' }

    # --- how the job is found ------------------------------------------------------------
    & $mk 'found: by its id with a # before it' 'first' (Get-NvConsoleJobStock) @{ Id = "#$id" }
    & $mk 'found: by its id with spaces round it' 'first' (Get-NvConsoleJobStock) @{ Id = "  $id " }
    & $mk 'found: by its id in upper case, the job''s own id said' 'first' (Get-NvConsoleJobStock) @{ Id = $id.ToUpperInvariant() }
    & $mk 'found: a job file named otherwise' 'first' @((New-NvConsoleJobFile 'queue/misnamed.json' (ConvertTo-NvJson (New-NvConsoleJobData) -Compress))) @{}
    & $mk 'found: a seq that is a string' 'first' (Get-NvConsoleJobStock -Seq '12') @{}
    & $mk 'found: a seq with a fraction' 'first' (Get-NvConsoleJobStock -Seq 7.0) @{}
    & $mk 'found: another job with a like id is no twin' 'first' (@(Get-NvConsoleJobStock) + @(New-NvConsoleJobFile "queue/$id-2.json" (ConvertTo-NvJson (New-NvConsoleJobData -Id "$id-2") -Compress))) @{}

    # --- now, next in line and in turn -------------------------------------------------------
    $ahead = '2026-10-19T23:00:00.0000000Z'
    $past = '2026-10-19T12:00:00.0000000Z'
    $put = '2026-10-19T10:00:00.0000000Z'
    foreach ($a in 'now', 'first', 'turn') {
        foreach ($s in 'queued', 'running', 'done', 'failed', 'needs-input', 'skipped', 'cancelling') {
            & $mk "$a`: a $s job" $a (Get-NvConsoleJobStock -State $s) @{}
        }
        & $mk "$a`: the state in another case is queued" $a (Get-NvConsoleJobStock -State 'Queued') @{}
        & $mk "$a`: a set time still ahead is dropped" $a (Get-NvConsoleJobWith ([ordered]@{ notBefore = $ahead })) @{}
        & $mk "$a`: a set time with an offset still ahead is dropped" $a (Get-NvConsoleJobWith ([ordered]@{ notBefore = '2026-10-20T08:00:00.0000000+09:00' })) @{}
        & $mk "$a`: a set time past is cleared and not said" $a (Get-NvConsoleJobWith ([ordered]@{ notBefore = $past })) @{}
        & $mk "$a`: a set time of this very instant is not ahead" $a (Get-NvConsoleJobWith ([ordered]@{ notBefore = $script:NvConsoleJobNow })) @{}
        & $mk "$a`: put first and sent now before, when spare kept" $a (Get-NvConsoleJobWith ([ordered]@{ first = $put; sendNow = $true; whenSpare = $true })) @{}
        & $mk "$a`: put first, sent now and a set time ahead before" $a (Get-NvConsoleJobWith ([ordered]@{ notBefore = $ahead; first = $put; sendNow = $true })) @{}
        & $mk "$a`: a repeating job keeps the slot it left" $a (Get-NvConsoleJobWith ([ordered]@{ notBefore = $ahead; every = 'daily 09:00' })) @{}
        & $mk "$a`: a repeating job with no time ahead keeps none" $a (Get-NvConsoleJobWith ([ordered]@{ notBefore = $null; every = 'daily 09:00' })) @{}
        & $mk "$a`: a running job keeps its set time" $a (Get-NvConsoleJobWith ([ordered]@{ notBefore = $ahead; first = $put; sendNow = $true }) -State 'running') @{}
        & $mk "$a`: the other jobs' files are not touched" $a (@(Get-NvConsoleJobStock) + @(Get-NvConsoleJobStock -Id $id2)) @{}
        & $mk "$a`: a Korean title is no matter" $a @((New-NvConsoleJobFile "queue/$id.json" (ConvertTo-NvJson (New-NvConsoleJobData -Title "$hangul title") -Compress))) @{}
        & $mk "$a`: a job file with a lone surrogate escape" $a @((New-NvConsoleJobFile "queue/$id.json" ('{"id":"' + $id + '","seq":4,"state":"queued","title":"a \ud800 b","history":[]}'))) @{}
        & $mk "$a`: a job file that is a list of one job" $a @((New-NvConsoleJobFile "queue/$id.json" ('[' + (ConvertTo-NvJson (New-NvConsoleJobData) -Compress) + ']'))) @{}
    }

    # --- cancel ------------------------------------------------------------------------------
    $run = Get-NvConsoleJobStock -State 'running'
    & $mk 'cancel: a watcher is alive' 'cancel' (@($run) + $lock) @{ Hold = @('watcher.lock') }
    & $mk 'cancel: a watcher is alive, a cancel file is there already' 'cancel' (@($run) + $lock + @(New-NvConsoleJobFile "queue/$id.cancel" 'old')) @{ Hold = @('watcher.lock') }
    & $mk 'cancel: no watcher, the lock file is not held' 'cancel' (@($run) + $lock) @{}
    & $mk 'cancel: no watcher, no lock file' 'cancel' $run @{}
    & $mk 'cancel: no watcher, a repeating job has no next copy' 'cancel' (Get-NvConsoleJobWith ([ordered]@{ every = 'daily 09:00' }) -State 'running') @{}
    & $mk 'cancel: no watcher, a Korean title' 'cancel' @((New-NvConsoleJobFile "queue/$id.json" (ConvertTo-NvJson (New-NvConsoleJobData -State 'running' -Title "$hangul $([char]0xB7) job") -Compress))) @{}
    & $mk 'cancel: no watcher, the seq a string' 'cancel' (Get-NvConsoleJobStock -State 'running' -Seq '12') @{}
    foreach ($s in 'queued', 'done', 'failed', 'needs-input', 'skipped', 'cancelling') {
        & $mk "cancel: a $s job had ended, a watcher alive" 'cancel' (@(Get-NvConsoleJobStock -State $s) + $lock) @{ Hold = @('watcher.lock') }
        & $mk "cancel: a $s job had ended, no watcher" 'cancel' (Get-NvConsoleJobStock -State $s) @{}
    }
    & $mk 'cancel: the state in another case says what it says' 'cancel' (Get-NvConsoleJobStock -State 'DONE') @{}
    & $mk 'cancel: a file with a lone surrogate escape and no watcher' 'cancel' @((New-NvConsoleJobFile "queue/$id.json" ('{"id":"' + $id + '","seq":4,"state":"running","title":"a \ud800 b","history":[{"at":"2026-10-19T11:00:00.1234567Z","state":"queued","why":"added"}]}'))) @{}

    # --- save ----------------------------------------------------------------------------------
    & $mk 'save: the head the queue wrote is kept' 'save' (Get-NvConsoleJobStock) @{ Text = 'Fix it better.' }
    & $mk 'save: a prompt with no head is replaced whole' 'save' (Get-NvConsoleJobStock -Prompt 'old words') @{ Text = 'new words' }
    & $mk 'save: the head and the white space after it are kept' 'save' (Get-NvConsoleJobStock -Prompt "  `n<!--chatq:x`ny-->  `r`n`tFix it.") @{ Text = 'new' }
    & $mk 'save: a head that is never closed is no head' 'save' (Get-NvConsoleJobStock -Prompt "<!-- chatq: a`n`nFix it.") @{ Text = 'new' }
    & $mk 'save: empty text' 'save' (Get-NvConsoleJobStock) @{ Text = '' }
    & $mk 'save: Korean text and line breaks' 'save' (Get-NvConsoleJobStock) @{ Text = "$hangul`r`n`r`n$hangul" }
    & $mk 'save: the prompt file is not there' 'save' @((Get-NvConsoleJobStock)[0]) @{ Text = 'new' }
    & $mk 'save: the job''s seq a string' 'save' (Get-NvConsoleJobStock -Seq '12') @{ Text = 'new' }
    foreach ($s in 'running', 'done', 'failed', 'needs-input', 'skipped', 'cancelling') {
        & $mk "save: a $s job is not edited" 'save' (Get-NvConsoleJobStock -State $s) @{ Text = 'new' }
    }
    & $mk 'save: the state in another case is queued' 'save' (Get-NvConsoleJobStock -State 'Queued') @{ Text = 'new' }

    # --- acts that are no button --------------------------------------------------------------------
    & $mk 'step: an act that is no button' 'delete' (Get-NvConsoleJobStock) @{} -ViaStep
    & $mk 'step: an act in another case is no button' 'First' (Get-NvConsoleJobStock) @{} -ViaStep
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
    $held = @()
    try {
        foreach ($h in @($In.hold)) { if ($h) { $held += [System.IO.File]::Open((Join-Path $d ([string]$h).Replace('/', $sep)), 'Open', 'Read', 'None') } }
        $r = Use-NvClock ([string]$In.now) { Invoke-ChatOverlayConsoleJob $In.args }
    }
    finally { foreach ($h in $held) { $h.Dispose() } }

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
