# tests/vectors/jobs-repeat.ps1: native/vectors/jobs-repeat.json - the next
# copy of a repeating job that has ended (chatq -Every): Add-ChatqRepeat
# (src/commands.ps1) over ConvertFrom-ChatqEvery, Get-ChatqEveryNext,
# Get-ChatqRowById, Read-ChatqPrompt, Find-ChatqSavedPrompt and New-ChatqJob.
# Rust: chatq-core's repeat::add, read by
# native/crates/chatq-core/tests/jobs_repeat_vectors.rs.
#
# An input is one call, in a data/ of the case's own, {D} standing for it (the
# drive letter upper case) and {G} for the slug of {D}\proj, the folder Claude
# files a chat of that cwd under; in a transcript, a queue file and the index
# {D} is written as that file holds it. Times are UTC stamps; the clock is
# pinned at input.now, in the zone input.zone ({id: its Windows id,
# utcOffsetMinutes}), where a schedule by the clock is read.
# - files: transcripts {path under data/, lines, mtime}, lines joined by a line
#   feed with a final one; {D}\proj is always made, the chats' cwd.
# - queue: files {name, text} of data/queue; index and prompts, the text of
#   data/chat-index.csv and data/prompts.json, none when not given.
# - id, the job that ended, as its file has it; why, what it ended for.
#
# The answer is {jobs, prompts, log}: the .json files of data/queue after, by
# name, read back, a path made {D} and {G} again; its other files, by name, as
# text; jobs.log's lines with the stamp cut off. A UTC stamp has its seven
# digits: pwsh 7 drops a fraction's last zeros when it saves a job it read, and
# Rust keeps the text (native/SPEC.md, "Reading stamps").
#
# What the vector leaves out, where Rust differs on purpose (native/SPEC.md 8):
# a Codex or Antigravity chat the index does not hold, which PowerShell
# describes from its transcript and Rust takes from the ended job (a unit test
# of repeat.rs holds that), and an Antigravity chat's folder.

$script:NvRepeatNow = '2026-12-04T01:00:00.2500001Z'   # a Friday, 10:00 in Seoul
$script:NvRepeatId = '20261204-090000-0a01'
$script:NvRepeatSid = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b0b'

function New-NvRepeatJob($Over, [string]$Id = $script:NvRepeatId, $Seq = 4) {
    $at = '2026-12-04T00:00:00.1234567Z'
    $j = [ordered]@{
        v = 1; id = $Id; seq = $Seq; provider = 'claude'; sessionId = $script:NvRepeatSid; title = 'Weekly digest'; group = 'proj'
        path = ('{D}\claude\projects\{G}\' + $script:NvRepeatSid + '.jsonl'); cwd = '{D}\proj'; home = $null; kind = 'prompt'; promptFile = "$Id.md"
        mode = $null; modeAtQueue = 'default'; model = $null; runModel = $null; first = $null; notBefore = $null; state = 'done'
        attempts = 1; retryAs = 'full'; autoContinue = $false; createdAt = $at; startedAt = $at; endedAt = '2026-12-04T00:59:00.0000000Z'
        runnerPid = $null; result = [ordered]@{ kind = 'done' }; sendNow = $false
        history = @([ordered]@{ at = $at; state = 'queued'; why = 'added' }); every = 'daily 09:00'
    }
    if ($Over) { foreach ($k in @($Over.Keys)) { $j[$k] = $Over[$k] } }
    return $j
}

function Get-NvRepeatFiles($Job, [string]$Prompt = "<!-- chatq: prompt for 'Weekly digest'. -->`n`nWrite the digest.") {
    [ordered]@{ name = "$($Job['id']).json"; text = (ConvertTo-NvJson $Job -Compress) }
    if ($Prompt) { [ordered]@{ name = "$($Job['id']).md"; text = $Prompt } }
}

function New-NvRepeatChat {
    [ordered]@{
        path = ('claude/projects/{G}/' + $script:NvRepeatSid + '.jsonl'); mtime = '2026-12-04T00:59:00Z'
        lines = @(
            '{"type":"user","timestamp":"2026-12-04T00:00:01.000Z","cwd":"{D}\\proj","permissionMode":"default","message":{"role":"user","content":"Weekly digest"}}',
            '{"type":"assistant","timestamp":"2026-12-04T00:00:05.000Z","cwd":"{D}\\proj","message":{"model":"claude-opus-4-1","role":"assistant","content":[{"type":"text","text":"ok"}]}}'
        )
    }
}

function New-NvRepeatCase([string]$Name, $Over, $F, [string]$Why = 'finished') {
    # the ended job with $Over's fields; $F: files, more (other queue files), prompt, index, prompts, now, zone
    if (-not $F) { $F = @{} }
    $i = [ordered]@{ zone = [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 }; now = $script:NvRepeatNow }
    if ($F.ContainsKey('now')) { $i['now'] = $F['now'] }
    $i['files'] = @($(if ($F.ContainsKey('files')) { $F['files'] } else { New-NvRepeatChat }))
    $job = New-NvRepeatJob $Over
    $queue = @($(if ($F.ContainsKey('prompt')) { Get-NvRepeatFiles $job $F['prompt'] } else { Get-NvRepeatFiles $job }))
    if ($F.ContainsKey('more')) { $queue += @($F['more']) }
    $i['queue'] = $queue
    foreach ($k in 'index', 'prompts') { if ($F.ContainsKey($k)) { $i[$k] = $F[$k] } }
    $i['id'] = $script:NvRepeatId
    $i['why'] = $Why
    return [ordered]@{ name = $Name; input = $i }
}

function Expand-NvRepeatText([string]$S, [string]$Data, [switch]$Json) {
    $up = $Data.Substring(0, 1).ToUpperInvariant() + $Data.Substring(1)
    $slug = Get-ChatSlug ($up + '\proj')
    if ($Json) { $up = $up.Replace('\', '\\') }
    return $S.Replace('{D}', $up).Replace('{G}', $slug)
}

function ConvertTo-NvRepeatBack($V, [string]$Data) {
    # a value read back, the case's folder put back as {D} and {G}
    if ($null -eq $V) { return $null }
    if ($V -is [string]) {
        # pwsh 7 writes a stamp it read back without the fraction's last zeros
        if ($V -match '^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(?:\.(\d{1,7}))?Z$') { return $Matches[1] + '.' + ([string]$Matches[2]).PadRight(7, '0') + 'Z' }
        $up = $Data.Substring(0, 1).ToUpperInvariant() + $Data.Substring(1)
        return $V.Replace($up, '{D}').Replace((Get-ChatSlug ($up + '\proj')), '{G}')
    }
    if ($V -is [System.Management.Automation.PSCustomObject]) {
        # by name: -Set's own keys come from a hashtable, in no fixed order
        $names = [string[]]@($V.PSObject.Properties | ForEach-Object { $_.Name })
        [Array]::Sort($names, [StringComparer]::Ordinal)
        $o = [ordered]@{}
        foreach ($n in $names) { $o[$n] = ConvertTo-NvRepeatBack $V.$n $Data }
        return $o
    }
    if ($V -is [System.Collections.IEnumerable]) { return , @(foreach ($x in $V) { , (ConvertTo-NvRepeatBack $x $Data) }) }
    return $V
}

Register-NvVector -Name 'jobs-repeat' -About "the next copy of a repeating job that has ended (chatq -Every): Add-ChatqRepeat (src/commands.ps1) - none for a cancelled one, nor while a copy of the series is open; the same chat (Get-ChatqRowById), the prompt as its file reads now or the saved prompt it follows, mode, model and config dir (New-ChatqJob), for the schedule's next time (ConvertFrom-ChatqEvery, Get-ChatqEveryNext) after now, the job's own notBefore or the slot it left; repeatNext on the ended job; the jobs.log line. input: zone, now, files {path under data/, lines, mtime}, queue files {name, text}, index and prompts (the text of data/chat-index.csv and data/prompts.json), id, why; {D} and {G} stand for the case's data folder and the slug of its proj folder. expect: {jobs, prompts, log}. Rust: repeat::add" -Cases {
    $mk = { param($n, $over, $f, $why = 'finished') New-NvRepeatCase $n $over $f $why }
    $sid2 = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c0c'

    # --- the schedule ------------------------------------------------------------
    foreach ($e in '2h', '90M', 'daily 09:00', 'daily 11:30', 'daily 10:00', 'weekdays 09:00', 'Weekdays 11:00', 'mon,thu 09:00', 'THU,mon 9:05', 'fri 09:00') {
        & $mk "every: $e" ([ordered]@{ every = $e })
    }
    foreach ($e in 'sometimes', '5m', 'daily 24:00', 'mon,xyz 09:00') { & $mk "every: $e is refused" ([ordered]@{ every = $e }) }
    & $mk 'every: from its own time, still ahead' ([ordered]@{ notBefore = '2026-12-06T00:00:00.0000000Z' })
    & $mk 'every: three days late, one copy for the next slot' ([ordered]@{ notBefore = '2026-12-01T00:00:00.0000000Z' })
    & $mk 'every: an interval counts from its own time ahead' ([ordered]@{ every = '2h'; notBefore = '2026-12-04T03:00:00.0000000Z' })
    & $mk 'every: run early, the slot it left is passed over' ([ordered]@{ repeatFrom = '2026-12-05T00:00:00.0000000Z' })
    & $mk 'every: run early, an interval counts from now' ([ordered]@{ every = '2h'; repeatFrom = '2026-12-04T03:00:00.0000000Z' })
    & $mk 'every: the slot it left is past' ([ordered]@{ repeatFrom = '2026-12-03T00:00:00.0000000Z' })

    # --- no copy --------------------------------------------------------------------
    & $mk 'none: no every' ([ordered]@{ every = $null })
    foreach ($s in 'queued', 'running', 'needs-input', 'skipped') { & $mk "none: a $s job" ([ordered]@{ state = $s }) }
    & $mk 'none: cancelled, by the why' ([ordered]@{ state = 'failed' }) $null 'cancelled'
    & $mk 'none: cancelled, by the why in another case' ([ordered]@{ state = 'failed' }) $null 'Cancelled by you'
    & $mk 'none: cancelled, by the result' ([ordered]@{ state = 'failed'; result = [ordered]@{ kind = 'failed'; reason = 'cancelled - its watcher was already gone' } }) $null 'failed'
    $other = { param($over) $o = [ordered]@{ promptFile = 'x.md' }; foreach ($k in $over.Keys) { $o[$k] = $over[$k] }; @(Get-NvRepeatFiles (New-NvRepeatJob $o '20261204-093000-0b02' 5) '') }
    foreach ($s in 'queued', 'running', 'needs-input') {
        & $mk "none: the copy it made is $s" ([ordered]@{ repeatNext = '20261204-093000-0b02' }) @{ more = (& $other ([ordered]@{ state = $s; every = '2h' })) }
        & $mk "none: a newer job of the series is $s" $null @{ more = (& $other ([ordered]@{ state = $s })) }
    }

    # --- a copy all the same ------------------------------------------------------------
    & $mk 'copy: a failed run' ([ordered]@{ state = 'failed'; result = [ordered]@{ kind = 'failed'; reason = 'boom' } }) $null 'boom'
    & $mk 'copy: the copy it made has ended' ([ordered]@{ repeatNext = '20261204-093000-0b02' }) @{ more = (& $other ([ordered]@{ state = 'done' })) }
    & $mk 'copy: the copy it made is gone' ([ordered]@{ repeatNext = '20261204-093000-0b02' })
    & $mk 'copy: an open job of the chat on another schedule' $null @{ more = (& $other ([ordered]@{ state = 'queued'; every = '2h' })) }
    & $mk 'copy: an open job of another chat on the schedule' $null @{ more = (& $other ([ordered]@{ state = 'queued'; sessionId = $sid2 })) }
    & $mk 'copy: numbered after the queue''s jobs' $null @{ more = @(Get-NvRepeatFiles (New-NvRepeatJob ([ordered]@{ every = $null; sessionId = $sid2 }) '20261204-093000-0b02' 31) '') }

    # --- what it carries ------------------------------------------------------------------
    & $mk 'carries: mode, model, typed words, spare minutes' ([ordered]@{ mode = 'plan'; runModel = 'sonnet'; typed = 'digest'; whenSpare = 30 })
    & $mk 'carries: the config dir' ([ordered]@{ home = '{D}\other-home' })
    & $mk 'carries: not a whenSpare out of range' ([ordered]@{ whenSpare = 500 })
    & $mk 'carries: not what the run left on it' ([ordered]@{ autoContinue = $true; first = '2026-12-04T00:30:00.0000000Z'; sendNow = $true; endLen = 12; repeatFrom = '2026-12-03T00:00:00.0000000Z' })
    & $mk 'carries: a title of Korean' ([ordered]@{ title = -join @([char]0xD55C, [char]0xAE00) })

    # --- the prompt -------------------------------------------------------------------------
    & $mk 'prompt: as its file reads now' $null @{ prompt = "<!-- chatq: a -->`n`nEdited since." }
    & $mk 'prompt: its file is gone' $null @{ prompt = '' }
    & $mk 'prompt: nothing under the head' $null @{ prompt = "<!-- chatq: a -->`n`n  `n" }
    $store = ConvertTo-NvJson ([ordered]@{ digest = [ordered]@{ text = 'The saved one.'; saved = '2026-12-01T00:00:00.0000000Z' }; blank = [ordered]@{ text = ' ' } }) -Compress
    & $mk 'prompt: the saved one it follows' ([ordered]@{ use = 'digest' }) @{ prompts = $store }
    & $mk 'prompt: the saved one, its name in another case' ([ordered]@{ use = 'Digest' }) @{ prompts = $store }
    & $mk 'prompt: the saved one, its own file gone' ([ordered]@{ use = 'digest' }) @{ prompts = $store; prompt = '' }
    & $mk 'prompt: the saved one is gone, its own file' ([ordered]@{ use = 'other' }) @{ prompts = $store }
    & $mk 'prompt: the saved one is blank, its own file' ([ordered]@{ use = 'blank' }) @{ prompts = $store }
    & $mk 'prompt: no store of saved ones' ([ordered]@{ use = 'digest' })

    # --- the chat ------------------------------------------------------------------------------
    & $mk 'chat: its transcript is gone' $null @{ files = @() }
    & $mk 'chat: found by its folder when the job has no path' ([ordered]@{ path = $null })
    $cx = '{D}\codex\rollout.jsonl'
    $row = [ordered]@{ Provider = 'codex'; Path = $cx; Size = '100'; Mtime = '200'; Id = 'codex-1'; Title = 'From the index'; Titled = 'auto'; Group = 'proj'; Hidden = 'False'; When = '2026-12-04T09:00:00.0000000+09:00'; First = ''; Last = ''; Cwd = '{D}\proj'; NoCwd = 'False' }
    $csv = { param($r) (($r.Keys | ForEach-Object { '"' + $_ + '"' }) -join ',') + "`n" + (($r.Values | ForEach-Object { '"' + $_ + '"' }) -join ',') + "`n" }
    $roll = [ordered]@{ path = 'codex/rollout.jsonl'; mtime = '2026-12-04T00:59:00Z'; lines = @(
            '{"timestamp":"2026-12-04T00:00:00.000Z","type":"session_meta","payload":{"id":"codex-1","cwd":"{D}\\proj","originator":"codex_cli_rs"}}',
            '{"timestamp":"2026-12-04T00:01:00.000Z","type":"turn_context","payload":{"turn_id":"t1","cwd":"{D}\\proj","approval_policy":"on-request","sandbox_policy":{"type":"workspace-write","network_access":true},"model":"gpt-5-codex","effort":"high"}}') }
    $cj = [ordered]@{ provider = 'codex'; sessionId = 'codex-1'; path = $cx }
    & $mk 'chat: a Codex chat of the index' $cj @{ files = @($roll); index = (& $csv $row) }
    & $mk 'chat: a Codex chat whose rollout is gone' $cj @{ files = @(); index = (& $csv $row) }
    $hid = [ordered]@{}; foreach ($k in $row.Keys) { $hid[$k] = $row[$k] }; $hid['Hidden'] = 'True'
    & $mk 'chat: a Codex chat hidden in the index' $cj @{ files = @($roll); index = (& $csv $hid) }
} -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    $u8 = $script:NvUtf8
    $chatHome = Join-Path $data 'claude'
    $wasHome = $script:ChatClaudeHome
    $wasConfig = $env:CLAUDE_CONFIG_DIR
    $put = {
        param($path, $text)
        $null = New-Item -ItemType Directory -Path (Split-Path $path -Parent) -Force
        [IO.File]::WriteAllBytes($path, $u8.GetBytes($text))
    }
    foreach ($d in 'proj', 'claude\projects') { $null = New-Item -ItemType Directory -Path (Join-Path $data $d) -Force }
    foreach ($f in @($In.files)) {
        $p = Join-Path $data (Expand-NvRepeatText ([string]$f.path) $data).Replace('/', '\')
        & $put $p ((@(@($f.lines) | ForEach-Object { Expand-NvRepeatText ([string]$_) $data -Json }) -join "`n") + "`n")
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
    }
    foreach ($f in @($In.queue)) { & $put (Join-Path $script:ChatqQueueDir ([string]$f.name)) (Expand-NvRepeatText ([string]$f.text) $data -Json) }
    if (Get-NvHas $In 'index') { & $put $script:ChatIndexPath (Expand-NvRepeatText ([string]$In.index) $data) }
    if (Get-NvHas $In 'prompts') { & $put (Get-ChatqPromptsPath) ([string]$In.prompts) }
    Use-NvCulture 'en-US' {
        Use-NvTimeZone ([string]$In.zone.id) {
            Use-NvClock ([string]$In.now) {
                $script:ChatIndexStamp = $null
                $script:ChatIndexCache = $null
                $script:ChatClaudeHome = $chatHome
                $env:CLAUDE_CONFIG_DIR = $chatHome
                try { Add-ChatqRepeat (Find-ChatqJob ([string]$In.id) -Exact) ([string]$In.why) }
                finally {
                    $script:ChatClaudeHome = $wasHome
                    $env:CLAUDE_CONFIG_DIR = $wasConfig
                }
            }
        }
    }
    $names = [string[]]@(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Force -File | ForEach-Object { $_.Name })
    [Array]::Sort($names, [StringComparer]::Ordinal)
    $jobs = [ordered]@{}
    $prompts = [ordered]@{}
    foreach ($n in $names) {
        $text = $u8.GetString([IO.File]::ReadAllBytes((Join-Path $script:ChatqQueueDir $n)))
        if ($n.EndsWith('.json', [StringComparison]::Ordinal)) { $jobs[$n] = ConvertTo-NvRepeatBack (Read-NvJson $text) $data } else { $prompts[$n] = $text }
    }
    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
    $log = @(if (Test-Path -LiteralPath $lp) {
            foreach ($line in $u8.GetString([IO.File]::ReadAllBytes($lp)).Split("`n")) {
                if ($line) { [regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') }
            }
        })
    return [ordered]@{ jobs = $jobs; prompts = $prompts; log = $log }
}
