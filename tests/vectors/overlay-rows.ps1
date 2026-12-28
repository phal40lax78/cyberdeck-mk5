# tests/vectors/overlay-rows.ps1: native/vectors/overlay-rows.json, the
# overlay's rows as Get-ChatOverlayRows builds them, and the words, counts
# and notes around them, for the Rust collector's shadow
# (native/overlay/collect, src/rows.rs, words.rs, notes.rs). Every case is
# at an instant (input.now) in a zone and a culture. Kinds:
#
# - rows: Get-ChatOverlayRows over input.sessions, texts, jobs, eta,
#   cutoff, unread, auto, background, tabs and sendAt - every row in its
#   key order, each stateText with its age cut off (Get-ChatAge reads
#   [datetime]::Now, which no vector can set) and hasAge saying one was
#   there - and the header's counts, by Invoke-ChatOverlayCycle's own
#   expression copied here (it has no function of its own).
# - row: one hand-made row's state words, its stateText the same way, and
#   its clock (Get-ChatOverlayRowClock).
# - stateAge: a row's stateText whole, Get-ChatAge's [datetime]::Now
#   made the case's now.
# - age: Get-ChatAge of an age in seconds, far from every threshold.
# - cutOff: Format-ChatOverlayCutOff and Get-ChatOverlayCutOffReset.
# - deferral: Format-ChatOverlayDeferral of a job.
# - background: Format-ChatOverlayBackground.
# - where: Get-ChatOverlayWhere of an entrypoint.
# - leaf: a session row's project for its cwd (Split-Path -Leaf).
# - cut: a session row's title and prompt cut to 80 and 240 UTF-16 units,
#   as code units (a cut emoji leaves a lone surrogate).
# - notes: Get-ChatOverlayNotes of a header.
# - counts: the counts over hand-made rows and jobs.
#
# Times go in as epoch ms; the [datetime] fields PowerShell holds (a
# text's Mtime, a cut-off's ResetsAt and At, SendAt) are made here from
# them as local times; job stamps go in as ISO strings with Z, which both
# editions' ConvertTo-ChatqDate read alike.

function Get-NvOverlayRowsMs([string]$At) {
    return [DateTimeOffset]::Parse($At, $script:NvInv).ToUnixTimeMilliseconds()
}

function Get-NvOverlayRowsIso([int64]$Ms) {
    return [DateTimeOffset]::FromUnixTimeMilliseconds($Ms).UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'", $script:NvInv)
}

function ConvertTo-NvOverlayRowsLocal($Ms) {
    if ($null -eq $Ms) { return $null }
    return [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$Ms).LocalDateTime
}

function Get-NvOverlayRowsInt64($O, [string]$Name) {
    $v = Get-ChatField $O $Name
    if ($null -eq $v) { return $null }
    return [int64]$v
}

function New-NvOverlayRowsCase([string]$Kind, [string]$Label, [string]$Now, [string]$Zone, [string]$Culture, $Input2) {
    $in = [ordered]@{ kind = $Kind; now = $Now; zone = $Zone; culture = $Culture }
    foreach ($k in $Input2.Keys) { $in[$k] = $Input2[$k] }
    return [ordered]@{ name = "$Kind $Label"; input = $in }
}

# --- the inputs, as the cycle holds them -------------------------------------
function ConvertTo-NvOverlayRowsSession($S) {
    return [pscustomobject]@{
        Pid = [int](Get-ChatField $S 'pid'); SessionId = [string](Get-ChatField $S 'sessionId'); Cwd = [string](Get-ChatField $S 'cwd')
        Status = [string](Get-ChatField $S 'status'); WaitingFor = Get-ChatField $S 'waitingFor'; Name = [string](Get-ChatField $S 'name')
        Kind = [string](Get-ChatField $S 'kind'); ProcStart = $null; StartedAt = Get-ChatField $S 'startedAt'
        UpdatedAt = Get-ChatField $S 'updatedAt'; StatusUpdatedAt = Get-ChatField $S 'statusUpdatedAt'; PidDomain = ''
        Entrypoint = [string](Get-ChatField $S 'entrypoint'); Version = ''
    }
}

function ConvertTo-NvOverlayRowsText($T) {
    return [pscustomobject]@{
        Path = Get-ChatField $T 'path'; ActiveAt = Get-NvOverlayRowsInt64 $T 'activeAt'; Mtime = ConvertTo-NvOverlayRowsLocal (Get-ChatField $T 'mtime')
        CustomTitle = Get-ChatField $T 'customTitle'; Sidecar = Get-ChatField $T 'sidecar'; AiTitle = Get-ChatField $T 'aiTitle'
        First = Get-ChatField $T 'first'; Prompt = Get-ChatField $T 'prompt'; PromptKind = Get-ChatField $T 'promptKind'
        Pending = Get-NvOverlayRowsInt64 $T 'pending'; Mode = Get-ChatField $T 'mode'
    }
}

function ConvertTo-NvOverlayRowsCutOff($C) {
    return [pscustomobject]@{
        Id = [string](Get-ChatField $C 'id'); Title = [string](Get-ChatField $C 'title'); Why = [string](Get-ChatField $C 'why')
        ResetsAt = ConvertTo-NvOverlayRowsLocal (Get-ChatField $C 'resetsAt'); At = ConvertTo-NvOverlayRowsLocal (Get-ChatField $C 'at')
        Cwd = [string](Get-ChatField $C 'cwd'); Path = [string](Get-ChatField $C 'path'); Cause = [string](Get-ChatField $C 'cause')
    }
}

function ConvertTo-NvOverlayRowsAuto($A) {
    return [pscustomobject]@{
        State = [string](Get-ChatField $A 'state'); Words = [string](Get-ChatField $A 'words'); Long = [string](Get-ChatField $A 'long')
        Why = [string](Get-ChatField $A 'why'); Seq = Get-ChatField $A 'seq'; JobId = Get-ChatField $A 'jobId'
    }
}

function ConvertTo-NvOverlayRowsMap($O, [scriptblock]$Make) {
    $h = @{}
    if ($O) { foreach ($p in $O.PSObject.Properties) { $h[$p.Name] = & $Make $p.Value } }
    return $h
}

function Get-NvOverlayRowsCounts($Rows, $JobViews) {
    # Invoke-ChatOverlayCycle's counts, as it writes them
    $rows = @($Rows)
    $jobs = @($JobViews | ForEach-Object { $_.Job })
    $queued = @($JobViews | Where-Object { $_.Job.state -eq 'queued' })
    $chats = @($rows | Where-Object { $_.kind -eq 'session' } | ForEach-Object { $_.chat })
    return [pscustomobject]@{
        waiting = @($chats | Where-Object { $_ -eq 'waiting' }).Count; busy = @($chats | Where-Object { $_ -eq 'busy' }).Count
        idle = @($chats | Where-Object { $_ -eq 'idle' }).Count
        running = @($jobs | Where-Object { $_.state -eq 'running' }).Count; queued = $queued.Count
        needsInput = @($jobs | Where-Object { $_.state -eq 'needs-input' }).Count
        cutOff = @($rows | Where-Object { $_.status -eq 'cutoff' }).Count
        unread = @($rows | Where-Object { $_.unread }).Count
        auto = @($rows | Where-Object { $_.status -eq 'cutoff' -and (Get-ChatField $_ 'auto') -and $_.auto.state -in 'armed', 'due' }).Count
    }
}

function ConvertTo-NvOverlayRowsAnswer($Row) {
    # a row in its key order, its stateText's age cut off
    $o = [ordered]@{}
    foreach ($p in $Row.PSObject.Properties) {
        if ($p.Name -ne 'stateText') { $o[$p.Name] = $p.Value; continue }
        $st = [string]$p.Value
        $age = [string]$Row.status -ne 'cutoff' -and $Row.since -and $Row.status -ne 'queued'
        if ($age) {
            $i = $st.LastIndexOf(' ')
            if ($st.Substring($i + 1) -cnotmatch '^(now|\d+(m|h|d|mo|y))$') { throw "no age at the end of '$st'" }
            $st = $st.Substring(0, $i)
        }
        $o['stateText'] = $st
        $o['hasAge'] = [bool]$age
    }
    return $o
}

function Invoke-NvOverlayRows($In, $Now) {
    $texts = ConvertTo-NvOverlayRowsMap $In.texts { param($t) ConvertTo-NvOverlayRowsText $t }
    $eta = ConvertTo-NvOverlayRowsMap $In.eta { param($e) [string]$e }
    $sendAt = ConvertTo-NvOverlayRowsMap $In.sendAt { param($ms) ConvertTo-NvOverlayRowsLocal $ms }
    $auto = ConvertTo-NvOverlayRowsMap $In.auto { param($a) ConvertTo-NvOverlayRowsAuto $a }
    $bg = ConvertTo-NvOverlayRowsMap $In.background {
        param($b)
        [pscustomobject]@{ Count = [int]$b.count; Workflows = [int]$b.workflows; Agents = [int]$b.agents; Shells = [int]$b.shells; Since = Get-NvOverlayRowsInt64 $b 'since' }
    }
    $unread = @{}
    foreach ($u in @($In.unread)) { if ($u) { $unread[[string]$u] = $true } }
    $sessions = @(foreach ($s in @($In.sessions)) { if ($s) { ConvertTo-NvOverlayRowsSession $s } })
    $jobs = @(foreach ($j in @($In.jobs)) { if ($j) { [pscustomobject]@{ Job = $j.job; First = [string]$j.first } } })
    $cut = @(foreach ($c in @($In.cutoff)) { if ($c) { ConvertTo-NvOverlayRowsCutOff $c } })
    $tabs = @(foreach ($t in @($In.tabs)) {
            if ($t) {
                [pscustomobject]@{
                    SessionId = [string]$t.sessionId; Cwd = [string]$t.cwd; Label = [string]$t.label; Window = [string]$t.window; HostPid = [int]$t.hostPid
                    Provider = [string](Get-ChatField $t 'provider'); Job = [string](Get-ChatField $t 'job'); State = [string](Get-ChatField $t 'state')
                    Title = [string](Get-ChatField $t 'title'); EndedAt = Get-NvOverlayRowsInt64 $t 'endedAt'
                }
            }
        })
    $rows = @(Get-ChatOverlayRows -Sessions $sessions -Texts $texts -Jobs $jobs -Eta $eta -Now $Now -CutOff $cut -Unread $unread `
            -Auto $auto -Background $bg -Tabs $tabs -SendAt $sendAt)
    return [ordered]@{ rows = @(foreach ($r in $rows) { ConvertTo-NvOverlayRowsAnswer $r }); counts = (Get-NvOverlayRowsCounts $rows $jobs) }
}

# --- the fixtures ------------------------------------------------------------
function Get-NvOverlayRowsAt([int64]$Base, [double]$Minutes) { return [int64]($Base + [int64]($Minutes * 60000)) }

function New-NvOverlayRowsMix([int64]$B) {
    # sessions, duplicates, texts, tabs and background work
    $longPrompt = ('p' * 230) + ' tail end!'
    $title81 = ('word ' * 16) + 'x'
    return [ordered]@{
        sessions = @(
            [ordered]@{ pid = 112; sessionId = 's1'; status = 'waiting'; statusUpdatedAt = (Get-NvOverlayRowsAt $B -30); waitingFor = 'permission to run Bash'; entrypoint = 'claude-vscode'; cwd = 'C:\work\alpha'; name = 'alpha chat' },
            [ordered]@{ pid = 113; sessionId = 's2'; status = 'waiting'; statusUpdatedAt = (Get-NvOverlayRowsAt $B -5); waitingFor = [ordered]@{ type = 'question' }; entrypoint = 'cli'; cwd = 'D:/proj/beta/'; name = 'beta' },
            [ordered]@{ pid = 114; sessionId = 's3'; status = 'Busy'; statusUpdatedAt = (Get-NvOverlayRowsAt $B -40); entrypoint = 'sdk-py'; cwd = '\\srv\share\gamma'; name = 'gamma' },
            [ordered]@{ pid = 115; sessionId = 's4'; status = 'busy'; updatedAt = (Get-NvOverlayRowsAt $B -2); entrypoint = 'CLAUDE-VSCODE'; cwd = 'C:\work\delta\'; name = 'delta' },
            [ordered]@{ pid = 116; sessionId = 's5'; status = 'idle'; startedAt = (Get-NvOverlayRowsAt $B -100); entrypoint = 'claude-vscode'; cwd = 'C:\work\eps'; name = 'eps' },
            [ordered]@{ pid = 117; sessionId = 's6'; status = 'idle'; startedAt = (Get-NvOverlayRowsAt $B -7); entrypoint = 'claude-vscode'; cwd = 'C:\work\zeta'; name = 'zeta new tab' },
            [ordered]@{ pid = 999; sessionId = 'S6'; status = 'busy'; statusUpdatedAt = (Get-NvOverlayRowsAt $B -3); entrypoint = 'cli'; cwd = 'C:\work\zeta2'; name = 'zeta again' },
            [ordered]@{ pid = 333; sessionId = 's1'; status = 'busy'; statusUpdatedAt = (Get-NvOverlayRowsAt $B -1); entrypoint = 'sdk-cli'; cwd = 'C:\elsewhere'; name = 'alpha run' },
            [ordered]@{ pid = 334; sessionId = 's5'; status = 'waiting'; statusUpdatedAt = (Get-NvOverlayRowsAt $B -1); waitingFor = 'pick one'; entrypoint = 'cli'; cwd = 'C:\other'; name = 'eps 2' },
            [ordered]@{ pid = 118; sessionId = 's7'; status = 'idle'; updatedAt = (Get-NvOverlayRowsAt $B -9); entrypoint = ''; cwd = ''; name = '' },
            [ordered]@{ pid = 119; sessionId = 's8'; status = 'unknown'; entrypoint = 'claude-vscode'; cwd = 'C:\work\eta'; name = 'eta' },
            [ordered]@{ pid = 120; sessionId = 's9'; status = 'idle'; startedAt = '1760490000000'; entrypoint = 'SDK-CLI'; cwd = 'Q:\'; name = 'theta' },
            [ordered]@{ pid = 121; sessionId = ''; status = 'busy'; name = 'no id' },
            [ordered]@{ pid = 122; sessionId = 's10'; status = 'busy'; statusUpdatedAt = 0; updatedAt = (Get-NvOverlayRowsAt $B -11); entrypoint = 'cli'; cwd = '/home/me/iota'; name = 'iota'; waitingFor = 'not waiting' }
        )
        texts = [ordered]@{
            s1 = [ordered]@{ path = 'C:\t\s1.jsonl'; customTitle = 'Alpha rename'; sidecar = 'side'; aiTitle = 'ai'; prompt = 'do it'; promptKind = 'user'; mode = 'plan' }
            S2 = [ordered]@{ path = 'C:\t\s2.jsonl'; customTitle = ''; aiTitle = 'Beta   ai'; first = 'first prompt'; prompt = ''; promptKind = 'last' }
            s3 = [ordered]@{ path = 'C:\t\s3.jsonl'; first = 'gamma first'; prompt = 'old prompt'; promptKind = 'last'; pending = (Get-NvOverlayRowsAt $B -0.1) }
            s4 = [ordered]@{ path = 'C:\t\s4.jsonl'; first = "  delta`t first  "; prompt = $longPrompt; promptKind = 'command'; pending = (Get-NvOverlayRowsAt $B -0.03) }
            s5 = [ordered]@{ path = 'C:\t\s5.jsonl'; sidecar = 'side title'; activeAt = (Get-NvOverlayRowsAt $B -50); mode = 'default' }
            s6 = [ordered]@{ path = ''; first = 'never sent' }
            s8 = [ordered]@{ path = 'C:\t\s8.jsonl'; mtime = (Get-NvOverlayRowsAt $B -300) }
            s9 = [ordered]@{ path = 'C:\t\s9.jsonl'; customTitle = $title81; activeAt = (Get-NvOverlayRowsAt $B -61) }
            s10 = [ordered]@{ path = 'C:\t\s10.jsonl'; activeAt = (Get-NvOverlayRowsAt $B -1); pending = (Get-NvOverlayRowsAt $B -0.05) }
            'tab-1' = [ordered]@{ path = 'C:\t\tab1.jsonl'; activeAt = (Get-NvOverlayRowsAt $B -15); prompt = 'tab prompt'; promptKind = 'user'; mode = 'acceptEdits' }
            'tab-3' = [ordered]@{ first = 'no path yet' }
            'tab-4' = [ordered]@{ path = 'C:\t\tab4.jsonl'; mtime = (Get-NvOverlayRowsAt $B -2000) }
        }
        jobs = @(); eta = [ordered]@{}; sendAt = [ordered]@{}; cutoff = @(); auto = [ordered]@{}
        unread = @('S2', 'tab-1', 's9')
        background = [ordered]@{
            s7 = [ordered]@{ count = 1; workflows = 1; agents = 0; shells = 0; since = (Get-NvOverlayRowsAt $B -20) }
            'TAB-1' = [ordered]@{ count = 2; workflows = 0; agents = 2; shells = 0; since = 0 }
            s3 = [ordered]@{ count = 1; workflows = 0; agents = 0; shells = 1; since = (Get-NvOverlayRowsAt $B -2) }
            s8 = [ordered]@{ count = 0; workflows = 0; agents = 0; shells = 0; since = (Get-NvOverlayRowsAt $B -2) }
            s9 = [ordered]@{ count = 3; workflows = 1; agents = 1; shells = 1; since = (Get-NvOverlayRowsAt $B -4) }
        }
        tabs = @(
            [ordered]@{ sessionId = 'tab-1'; cwd = 'C:\tabs\one'; label = 'Tab label'; window = 'one'; hostPid = 500 },
            [ordered]@{ sessionId = 'S1'; cwd = 'C:\tabs\held'; label = 'held'; window = 'one'; hostPid = 500 },
            [ordered]@{ sessionId = 'tab-3'; cwd = 'C:\tabs\three'; label = 'no path'; window = 'two'; hostPid = 501 },
            [ordered]@{ sessionId = 'tab-4'; cwd = 'C:/tabs/four/'; label = 'Only   the label'; window = 'two'; hostPid = 501 },
            [ordered]@{ sessionId = 'tab-5'; cwd = 'C:\tabs\five'; label = 'no text'; window = 'two'; hostPid = 501 },
            [ordered]@{ sessionId = ''; cwd = 'C:\tabs\none'; label = 'no id'; window = 'two'; hostPid = 501 }
        )
    }
}

function New-NvOverlayRowsJob([string]$Id, [int]$Seq, [string]$State, [string]$Sid, $Extra) {
    $j = [ordered]@{ id = $Id; seq = $Seq; state = $State; provider = 'claude'; sessionId = $Sid; title = "job $Id"; cwd = "C:\jobs\$Id" }
    if ($Extra) { foreach ($k in $Extra.Keys) { $j[$k] = $Extra[$k] } }
    return $j
}

function New-NvOverlayRowsJobs([int64]$B) {
    # jobs riding on open chats, and jobs with rows of their own
    $iso = { param($min) Get-NvOverlayRowsIso (Get-NvOverlayRowsAt $B $min) }
    $jw = @(
        @('q1', 1, 'queued', 'j-open', [ordered]@{ createdAt = (& $iso -90) }, 'first line q1'),
        @('q2', 2, 'queued', 'j-open', [ordered]@{ createdAt = (& $iso -80) }, 'q2'),
        @('r1', 3, 'running', 'j-busy', [ordered]@{ startedAt = (& $iso -12) }, 'r1'),
        @('n1', 4, 'needs-input', 'j-wait', [ordered]@{ endedAt = (& $iso -6) }, 'n1'),
        @('n2', 5, 'needs-input', 'J-OPEN', [ordered]@{ endedAt = (& $iso -4) }, 'n2'),
        @('q3', 6, 'queued', '', [ordered]@{ createdAt = (& $iso -70) }, 'q3 has no chat'),
        @('q4', 7, 'queued', 'j-open', [ordered]@{ provider = 'codex'; createdAt = (& $iso -60) }, 'q4 codex'),
        @('q5', 8, 'queued', 'x-none', [ordered]@{ createdAt = (& $iso -50) }, $null),
        @('q6', 9, 'queued', '', [ordered]@{ createdAt = (& $iso -40); kind = 'continue' }, 'continue'),
        @('q7', 10, 'queued', '', [ordered]@{ createdAt = (& $iso -30) }, 'q7'),
        @('q8', 11, 'queued', '', [ordered]@{ createdAt = (& $iso -20); title = $null; cwd = $null }, 'q8'),
        @('q9', 12, 'queued', '', [ordered]@{ createdAt = (& $iso -19); deferUntil = (& $iso 10); deferWhy = 'background'; deferSince = (& $iso -5) }, 'q9'),
        @('q10', 13, 'queued', '', [ordered]@{ createdAt = (& $iso -18); deferUntil = (& $iso 10); deferWhy = 'Background'; deferSince = (& $iso (-8 * 1440)) }, 'q10'),
        @('q11', 14, 'queued', '', [ordered]@{ createdAt = (& $iso -17); deferUntil = (& $iso 10); deferWhy = 'background'; deferSince = (& $iso (-3 * 1440)) }, 'q11'),
        @('q12', 15, 'queued', '', [ordered]@{ createdAt = (& $iso -16); deferUntil = (& $iso 10); deferWhy = 'in-use' }, 'q12'),
        @('q13', 16, 'queued', '', [ordered]@{ createdAt = (& $iso -15); deferUntil = (& $iso -1); deferWhy = 'in-use' }, 'q13'),
        @('q18', 26, 'queued', '', [ordered]@{ createdAt = (& $iso -10); deferUntil = (& $iso 10); deferWhy = 'turn' }, 'q18'),
        @('q14', 17, 'queued', '', [ordered]@{ createdAt = (& $iso -14); deferUntil = (& $iso 10); deferWhy = 'background' }, 'q14'),
        @('q15', 18, 'queued', '', [ordered]@{ createdAt = (& $iso -13); deferUntil = (& $iso 10); deferWhy = 'vscode' }, 'q15'),
        @('r2', 19, 'running', '', [ordered]@{ startedAt = (& $iso -9) }, 'r2'),
        @('n3', 20, 'needs-input', '', [ordered]@{ endedAt = (& $iso -8); result = [ordered]@{ reason = 'asks a question' } }, 'n3'),
        @('n4', 21, 'needs-input', '', [ordered]@{ endedAt = (& $iso -7); result = [ordered]@{ ok = $false } }, 'n4'),
        @('f1', 22, 'failed', '', [ordered]@{ endedAt = (& $iso -1) }, 'f1'),
        @('q16', 23, 'Queued', '', [ordered]@{ createdAt = (& $iso -12) }, 'q16'),
        @('q17', '24', 'queued', '', [ordered]@{ seq = '24'; createdAt = (& $iso -11) }, 'q17'),
        @('r3', 25, 'running', '', [ordered]@{ }, 'r3 no start')
    )
    $jobs = @(foreach ($x in $jw) { [ordered]@{ job = (New-NvOverlayRowsJob $x[0] $x[1] $x[2] $x[3] $x[4]); first = $x[5] } })
    return [ordered]@{
        sessions = @(
            [ordered]@{ pid = 10; sessionId = 'j-open'; status = 'idle'; startedAt = (Get-NvOverlayRowsAt $B -200); entrypoint = 'claude-vscode'; cwd = 'C:\j\open'; name = 'open' },
            [ordered]@{ pid = 11; sessionId = 'j-busy'; status = 'busy'; statusUpdatedAt = (Get-NvOverlayRowsAt $B -3); entrypoint = 'claude-vscode'; cwd = 'C:\j\busy'; name = 'busy' },
            [ordered]@{ pid = 12; sessionId = 'j-wait'; status = 'waiting'; statusUpdatedAt = (Get-NvOverlayRowsAt $B -2); entrypoint = 'claude-vscode'; cwd = 'C:\j\wait'; name = 'wait' }
        )
        texts = [ordered]@{ 'j-open' = [ordered]@{ path = 'C:\t\open.jsonl'; activeAt = (Get-NvOverlayRowsAt $B -10) } }
        jobs = $jobs
        eta = [ordered]@{
            q1 = '17:10'; q2 = 'after #1'; r1 = 'running'; q3 = 'Tue 09:00'; q4 = 'next'; q5 = 'when Claude is back'; q6 = '13:00 (retry)'
            q7 = 'tue 13:00'; q9 = 'waits for a background command (since 11:55)'; q12 = 'whatever'; q13 = '12:30 (chat busy)'; q15 = '13:10 (open in VS Code)'; Q16 = 'Wed 08:00'
        }
        sendAt = [ordered]@{ q1 = (Get-NvOverlayRowsAt $B 250); Q3 = (Get-NvOverlayRowsAt $B 3000); q4 = 0 }
        cutoff = @(); auto = [ordered]@{}; unread = @(); background = [ordered]@{}; tabs = @()
    }
}

function New-NvOverlayRowsCut([int64]$B) {
    # cut-off chats, open and not, with auto-continue's states
    $iso = { param($min) Get-NvOverlayRowsIso (Get-NvOverlayRowsAt $B $min) }
    $c = { param($id, $why, $resets, $at, $extra)
        $o = [ordered]@{ id = $id; title = "title $id"; why = $why; resetsAt = $resets; at = $at; cwd = "C:\cut\$id"; path = "C:\t\$id.jsonl"; cause = '' }
        if ($extra) { foreach ($k in $extra.Keys) { $o[$k] = $extra[$k] } }
        $o }
    return [ordered]@{
        sessions = @(
            [ordered]@{ pid = 20; sessionId = 'c-idle'; status = 'idle'; startedAt = (Get-NvOverlayRowsAt $B -300); entrypoint = 'claude-vscode'; cwd = 'C:\c\idle'; name = 'idle' },
            [ordered]@{ pid = 21; sessionId = 'c-bg'; status = 'idle'; startedAt = (Get-NvOverlayRowsAt $B -300); entrypoint = 'claude-vscode'; cwd = 'C:\c\bg'; name = 'bg' },
            [ordered]@{ pid = 22; sessionId = 'c-busy'; status = 'busy'; statusUpdatedAt = (Get-NvOverlayRowsAt $B -4); entrypoint = 'claude-vscode'; cwd = 'C:\c\busy'; name = 'busy' },
            [ordered]@{ pid = 23; sessionId = 'c-wait'; status = 'waiting'; statusUpdatedAt = (Get-NvOverlayRowsAt $B -4); entrypoint = 'claude-vscode'; cwd = 'C:\c\wait'; name = 'wait' },
            [ordered]@{ pid = 24; sessionId = 'c-due'; status = 'idle'; startedAt = (Get-NvOverlayRowsAt $B -300); entrypoint = 'claude-vscode'; cwd = 'C:\c\due'; name = 'due' },
            [ordered]@{ pid = 25; sessionId = 'c-ni'; status = 'idle'; startedAt = (Get-NvOverlayRowsAt $B -300); entrypoint = 'claude-vscode'; cwd = 'C:\c\ni'; name = 'ni' }
        )
        texts = [ordered]@{
            'c-idle' = [ordered]@{ path = 'C:\t\ci.jsonl'; activeAt = (Get-NvOverlayRowsAt $B -30) }
            'c-due' = [ordered]@{ path = 'C:\t\cd.jsonl'; activeAt = (Get-NvOverlayRowsAt $B -31) }
            'c-ni' = [ordered]@{ path = 'C:\t\cn.jsonl'; activeAt = (Get-NvOverlayRowsAt $B -32) }
        }
        jobs = @(
            [ordered]@{ job = (New-NvOverlayRowsJob 'aj1' 4 'queued' 'x-armed' ([ordered]@{ auto = $true; createdAt = (& $iso -5) })); first = 'continue' },
            [ordered]@{ job = (New-NvOverlayRowsJob 'aj2' 5 'queued' 'x-ask' ([ordered]@{ auto = $true; createdAt = (& $iso -5) })); first = 'continue' },
            [ordered]@{ job = (New-NvOverlayRowsJob 'r9' 6 'running' 'x-taken' ([ordered]@{ startedAt = (& $iso -1) })); first = 'r9' },
            [ordered]@{ job = (New-NvOverlayRowsJob 'ni1' 7 'needs-input' 'x-ni' ([ordered]@{ endedAt = (& $iso -2) })); first = 'ni1' },
            [ordered]@{ job = (New-NvOverlayRowsJob 'aj3' 8 'queued' 'c-due' ([ordered]@{ auto = 1; createdAt = (& $iso -5) })); first = 'continue' },
            [ordered]@{ job = (New-NvOverlayRowsJob 'ni2' 9 'needs-input' 'c-ni' ([ordered]@{ endedAt = (& $iso -2) })); first = 'ni2' },
            [ordered]@{ job = (New-NvOverlayRowsJob 'aj4' 10 'queued' 'x-plain' ([ordered]@{ auto = $false; createdAt = (& $iso -5) })); first = 'continue' }
        )
        eta = [ordered]@{ aj1 = '14:00'; aj2 = '14:00'; aj3 = 'Fri 09:00'; aj4 = '14:00' }
        sendAt = [ordered]@{ aj1 = (Get-NvOverlayRowsAt $B 120); aj2 = (Get-NvOverlayRowsAt $B 120) }
        cutoff = @(
            (& $c 'c-idle' 'limit' (Get-NvOverlayRowsAt $B 120) (Get-NvOverlayRowsAt $B -10) $null),
            (& $c 'c-bg' 'limit' (Get-NvOverlayRowsAt $B 1500) (Get-NvOverlayRowsAt $B -11) $null),
            (& $c 'c-busy' 'limit' (Get-NvOverlayRowsAt $B 120) (Get-NvOverlayRowsAt $B -12) $null),
            (& $c 'c-wait' 'limit' (Get-NvOverlayRowsAt $B 120) (Get-NvOverlayRowsAt $B -13) $null),
            (& $c 'x-529' 'Overloaded' $null (Get-NvOverlayRowsAt $B -3) $null),
            (& $c 'x-oom' 'restart' $null (Get-NvOverlayRowsAt $B -14) ([ordered]@{ cause = 'oom' })),
            (& $c 'x-crash' 'restart' (Get-NvOverlayRowsAt $B 60) (Get-NvOverlayRowsAt $B -15) ([ordered]@{ cause = 'CRASH' })),
            (& $c 'x-restart' 'RESTART' $null $null [ordered]@{ cause = '' }),
            (& $c 'x-past' 'limit' (Get-NvOverlayRowsAt $B -60) (Get-NvOverlayRowsAt $B -120) $null),
            (& $c 'x-armed' 'limit' (Get-NvOverlayRowsAt $B 120) (Get-NvOverlayRowsAt $B -16) $null),
            (& $c 'x-ask' 'limit' (Get-NvOverlayRowsAt $B 120) (Get-NvOverlayRowsAt $B -17) $null),
            (& $c 'x-taken' 'limit' (Get-NvOverlayRowsAt $B 120) (Get-NvOverlayRowsAt $B -18) $null),
            (& $c 'x-ni' 'limit' (Get-NvOverlayRowsAt $B 120) (Get-NvOverlayRowsAt $B -19) $null),
            (& $c 'c-due' 'limit' (Get-NvOverlayRowsAt $B 1500) (Get-NvOverlayRowsAt $B -20) $null),
            (& $c 'c-ni' 'limit' (Get-NvOverlayRowsAt $B 120) $null $null),
            (& $c 'x-plain' 'limit' 0 (Get-NvOverlayRowsAt $B -21) $null),
            (& $c '' 'limit' (Get-NvOverlayRowsAt $B 120) $null $null),
            (& $c 'x-twice' 'limit' (Get-NvOverlayRowsAt $B 120) (Get-NvOverlayRowsAt $B -22) $null),
            (& $c 'x-twice' 'overloaded' $null (Get-NvOverlayRowsAt $B -23) $null)
        )
        auto = [ordered]@{
            'x-armed' = [ordered]@{ state = 'armed'; words = 'continues at 14:00'; long = 'auto-continue sends a continue at 14:00'; why = ''; seq = 4; jobId = 'aj1' }
            'x-ask' = [ordered]@{ state = 'ask'; words = ''; long = 'asks first'; why = 'switch'; seq = $null; jobId = $null }
            'C-DUE' = [ordered]@{ state = 'Due'; words = 'continues now'; long = ''; why = ''; seq = 8; jobId = 'aj3' }
            'c-idle' = [ordered]@{ state = 'off'; words = ''; long = ''; why = 'off'; seq = $null; jobId = $null }
        }
        unread = @('c-idle')
        background = [ordered]@{ 'c-bg' = [ordered]@{ count = 1; workflows = 0; agents = 0; shells = 1; since = (Get-NvOverlayRowsAt $B -200) } }
        tabs = @()
    }
}

function New-NvOverlayRowsWatch([int64]$B) {
    # a job's watch tab (provider, job, state, title, endedAt on the tab): a
    # Codex chat's row needs no transcript text, and none while a queued or
    # running job holds its chat; a Claude one still needs its text
    $iso = { param($min) Get-NvOverlayRowsIso (Get-NvOverlayRowsAt $B $min) }
    $jw = @(
        @('wq1', 1, 'queued', 'cx-queued', [ordered]@{ provider = 'codex'; createdAt = (& $iso -9) }, 'wq1'),
        @('wr1', 2, 'running', 'CX-RUN', [ordered]@{ startedAt = (& $iso -8) }, 'wr1'),
        @('wn1', 3, 'needs-input', 'cx-ni', [ordered]@{ provider = 'codex'; endedAt = (& $iso -7) }, 'wn1'),
        @('wd1', 4, 'done', 'cx-done', [ordered]@{ provider = 'codex'; endedAt = (& $iso -30) }, 'wd1'),
        @('wq2', 5, 'queued', 'cl-queued', [ordered]@{ createdAt = (& $iso -6) }, 'wq2'),
        @('wq3', 6, 'queued', 'ag-queued', [ordered]@{ provider = 'antigravity'; createdAt = (& $iso -4) }, 'wq3')
    )
    $jobs = @(foreach ($x in $jw) { [ordered]@{ job = (New-NvOverlayRowsJob $x[0] $x[1] $x[2] $x[3] $x[4]); first = $x[5] } })
    $tab = { param($sid, $cwd, $label, $more) $o = [ordered]@{ sessionId = $sid; cwd = $cwd; label = $label; window = 'w'; hostPid = 700 }; if ($more) { foreach ($k in $more.Keys) { $o[$k] = $more[$k] } }; $o }
    return [ordered]@{
        sessions = @(
            [ordered]@{ pid = 31; sessionId = 'cx-live'; status = 'busy'; statusUpdatedAt = (Get-NvOverlayRowsAt $B -2); entrypoint = 'claude-vscode'; cwd = 'C:\w\live'; name = 'live' }
        )
        texts = [ordered]@{
            'cx-done' = [ordered]@{ path = 'C:\t\cxdone.jsonl'; activeAt = (Get-NvOverlayRowsAt $B -1); prompt = 'not for a Codex row'; promptKind = 'user'; mode = 'plan' }
            'cl-job' = [ordered]@{ path = 'C:\t\cljob.jsonl'; activeAt = (Get-NvOverlayRowsAt $B -45); prompt = 'claude job prompt'; promptKind = 'user'; mode = 'default' }
            'cl-plain' = [ordered]@{ path = 'C:\t\clplain.jsonl'; activeAt = (Get-NvOverlayRowsAt $B -50); prompt = 'plain'; promptKind = 'user' }
            'cl-nojob' = [ordered]@{ path = 'C:\t\clnojob.jsonl'; activeAt = (Get-NvOverlayRowsAt $B -55) }
            'cl-queued' = [ordered]@{ path = 'C:\t\clq.jsonl'; activeAt = (Get-NvOverlayRowsAt $B -56) }
        }
        jobs = $jobs; eta = [ordered]@{ wq1 = '15:00'; wq2 = '15:05' }; sendAt = [ordered]@{}; cutoff = @(); auto = [ordered]@{}
        unread = @('cx-done', 'cl-job')
        background = [ordered]@{}
        tabs = @(
            (& $tab 'cx-done' 'C:\w\codex done' 'Codex label' ([ordered]@{ provider = 'codex'; job = 'wd1'; state = 'done'; title = 'Codex   job title'; endedAt = (Get-NvOverlayRowsAt $B -5) })),
            (& $tab 'cx-bare' 'D:/w/bare/' 'Only the label' ([ordered]@{ provider = 'codex'; job = 'wb1'; state = 'failed'; title = '' })),
            (& $tab 'cx-nojob' 'C:\w\nojob' 'No job field' ([ordered]@{ provider = 'codex'; title = 'a title with no job'; endedAt = (Get-NvOverlayRowsAt $B -12) })),
            (& $tab 'cx-queued' 'C:\w\queued' 'queued label' ([ordered]@{ provider = 'codex'; job = 'wq1'; state = 'queued'; title = 'queued title'; endedAt = (Get-NvOverlayRowsAt $B -20) })),
            (& $tab 'cx-run' 'C:\w\run' 'run label' ([ordered]@{ provider = 'codex'; job = 'wr1'; state = 'running'; title = 'run title' })),
            (& $tab 'cx-ni' 'C:\w\ni' 'ni label' ([ordered]@{ provider = 'codex'; job = 'wn1'; state = 'needs-input'; title = 'needs input title'; endedAt = (Get-NvOverlayRowsAt $B -7) })),
            (& $tab 'cx-live' 'C:\w\live' 'live label' ([ordered]@{ provider = 'codex'; job = 'wl1'; state = 'done'; title = 'held by a process'; endedAt = (Get-NvOverlayRowsAt $B -3) })),
            (& $tab 'cx-nocwd' '' 'no cwd label' ([ordered]@{ provider = 'codex'; job = 'wc1'; state = 'cancelled'; title = '' })),
            (& $tab 'ag-done' 'C:\w\agy done' 'Antigravity label' ([ordered]@{ provider = 'antigravity'; job = 'wa1'; state = 'done'; title = 'Antigravity   job title'; endedAt = (Get-NvOverlayRowsAt $B -6) })),
            (& $tab 'ag-queued' 'C:\w\agy queued' 'agy queued label' ([ordered]@{ provider = 'antigravity'; job = 'wq3'; state = 'queued'; title = 'agy queued title'; endedAt = (Get-NvOverlayRowsAt $B -20) })),
            (& $tab 'ag-bare' 'D:/w/agybare/' 'Only the agy label' ([ordered]@{ provider = 'Antigravity'; job = 'wa2'; state = 'failed'; title = '' })),
            (& $tab 'cl-job' 'C:\w\claude job' 'Claude job label' ([ordered]@{ provider = 'claude'; job = 'wj1'; state = 'cancelled'; title = 'a title the Claude row ignores'; endedAt = (Get-NvOverlayRowsAt $B -9) })),
            (& $tab 'cl-plain' 'C:\w\claude plain' 'Plain label' $null),
            (& $tab 'cl-nojob' 'C:\w\claude nojob' 'Provider but no job' ([ordered]@{ provider = 'claude'; state = 'done'; title = 'ignored' })),
            (& $tab 'cl-queued' 'C:\w\claude queued' 'Claude queued label' ([ordered]@{ provider = 'claude'; job = 'wj2'; state = 'done' })),
            (& $tab 'cl-notext' 'C:\w\claude notext' 'no text' ([ordered]@{ provider = 'claude'; job = 'wj3'; state = 'done' }))
        )
    }
}

function New-NvOverlayRowsSort([int64]$B, [int]$Count) {
    # -Count idle chats in turn with the same time, or each its own
    $sessions = @()
    $texts = [ordered]@{}
    for ($i = 1; $i -le $Count; $i++) {
        $sid = 'z' + $i.ToString('00')
        $st = @('idle', 'busy', 'waiting')[$i % 3]
        $at = if ($Count -le 16) { Get-NvOverlayRowsAt $B (-10 * [Math]::Floor($i / 4)) } else { Get-NvOverlayRowsAt $B (-7 * $i) }
        $sessions += , ([ordered]@{ pid = 1000 + $i; sessionId = $sid; status = $st; statusUpdatedAt = $at; entrypoint = 'claude-vscode'; cwd = "C:\z\$sid"; name = $sid })
        $texts[$sid] = [ordered]@{ path = "C:\t\$sid.jsonl"; activeAt = $at }
    }
    return [ordered]@{
        sessions = $sessions; texts = $texts; jobs = @(); eta = [ordered]@{}; sendAt = [ordered]@{}; cutoff = @(); auto = [ordered]@{}
        unread = @(); background = [ordered]@{}; tabs = @()
    }
}

Register-NvVector -Name 'overlay-rows' -About "The overlay's rows as Get-ChatOverlayRows builds them (stateText's age cut off, hasAge saying it was there) with the header's counts; a row's state words, stateText and clock; Get-ChatAge of an age in seconds; Format-ChatOverlayCutOff and Get-ChatOverlayCutOffReset; Format-ChatOverlayDeferral; Format-ChatOverlayBackground; Get-ChatOverlayWhere; a session row's project, and its title and prompt as UTF-16 code units; Get-ChatOverlayNotes of a header; the counts of hand-made rows - each at an instant in a zone and a culture" -Cases {
    $kst = 'Korea Standard Time'
    $pst = 'Pacific Standard Time'
    $now = '2026-10-15T03:00:00.0000000Z'
    $nowMs = Get-NvOverlayRowsMs $now
    # --- whole rows -----------------------------------------------------------
    foreach ($cu in 'en-US', 'de-DE', 'ko-KR') { New-NvOverlayRowsCase 'rows' "mix ($cu)" $now $kst $cu (New-NvOverlayRowsMix $nowMs) }
    New-NvOverlayRowsCase 'rows' 'mix (Pacific)' $now $pst 'en-US' (New-NvOverlayRowsMix $nowMs)
    New-NvOverlayRowsCase 'rows' 'jobs' $now $kst 'en-US' (New-NvOverlayRowsJobs $nowMs)
    New-NvOverlayRowsCase 'rows' 'jobs (India, de-DE)' $now 'India Standard Time' 'de-DE' (New-NvOverlayRowsJobs $nowMs)
    New-NvOverlayRowsCase 'rows' 'cut off' $now $kst 'en-US' (New-NvOverlayRowsCut $nowMs)
    # the night the clocks go back: 01:30 comes twice
    $dst = '2026-11-01T06:30:00.0000000Z'
    New-NvOverlayRowsCase 'rows' 'cut off (Pacific, the DST end)' $dst $pst 'en-US' (New-NvOverlayRowsCut (Get-NvOverlayRowsMs $dst))
    New-NvOverlayRowsCase 'rows' 'jobs (Pacific, the DST end)' $dst $pst 'en-US' (New-NvOverlayRowsJobs (Get-NvOverlayRowsMs $dst))
    New-NvOverlayRowsCase 'rows' 'ties keep their order (12 rows)' $now $kst 'en-US' (New-NvOverlayRowsSort $nowMs 12)
    New-NvOverlayRowsCase 'rows' '20 rows, distinct times (ties past 16 not pinned)' $now $kst 'en-US' (New-NvOverlayRowsSort $nowMs 20)
    New-NvOverlayRowsCase 'rows' 'a job''s watch tabs, Codex, Antigravity and Claude' $now $kst 'en-US' (New-NvOverlayRowsWatch $nowMs)
    New-NvOverlayRowsCase 'rows' 'nothing' $now $kst 'en-US' ([ordered]@{ sessions = @(); texts = [ordered]@{}; jobs = @(); eta = [ordered]@{}; sendAt = [ordered]@{}; cutoff = @(); auto = [ordered]@{}; unread = @(); background = [ordered]@{}; tabs = @() })
    # --- one row's words ------------------------------------------------------
    $since = Get-NvOverlayRowsAt $nowMs -5
    foreach ($r in @(
            @('waiting with detail', [ordered]@{ kind = 'session'; status = 'waiting'; detail = 'pick one'; since = $since; job = $null }),
            @('waiting, no detail', [ordered]@{ kind = 'session'; status = 'Waiting'; detail = ''; since = $since; job = $null }),
            @('needs-input', [ordered]@{ kind = 'session'; status = 'needs-input'; detail = 'x'; since = $since; job = $null }),
            @('busy background', [ordered]@{ kind = 'session'; status = 'busy'; detail = '2 agents'; since = $since; job = $null }),
            @('busy', [ordered]@{ kind = 'session'; status = 'BUSY'; detail = $null; since = 0; job = $null }),
            @('running', [ordered]@{ kind = 'job'; status = 'running'; since = $since; job = [ordered]@{ seq = 5; state = 'running'; eta = 'running'; wait = $null } }),
            @('idle, a queued badge', [ordered]@{ kind = 'session'; status = 'idle'; since = $since; job = [ordered]@{ seq = 1; state = 'queued'; eta = '17:10'; wait = $null } }),
            @('idle, a wait wins', [ordered]@{ kind = 'session'; status = 'idle'; since = $since; job = [ordered]@{ seq = 2; state = 'queued'; eta = '17:10'; wait = 'waits for you to leave its tab' } }),
            @('idle, no eta', [ordered]@{ kind = 'session'; status = 'idle'; since = $since; job = [ordered]@{ seq = 3; state = 'queued'; eta = '' } }),
            @('idle, a digit eta', [ordered]@{ kind = 'session'; status = 'idle'; since = $since; job = [ordered]@{ seq = 3; state = 'queued'; eta = '9:05 (retry)' } }),
            @('idle, a lower-case day', [ordered]@{ kind = 'session'; status = 'idle'; since = $since; job = [ordered]@{ seq = 3; state = 'queued'; eta = 'mON 9' } }),
            @('idle, after', [ordered]@{ kind = 'session'; status = 'idle'; since = $since; job = [ordered]@{ seq = 3; state = 'queued'; eta = 'after #2' } }),
            @('idle, two letters', [ordered]@{ kind = 'session'; status = 'idle'; since = $since; job = [ordered]@{ seq = 3; state = 'queued'; eta = 'Tu 9' } }),
            @('waiting, needs-input job', [ordered]@{ kind = 'session'; status = 'waiting'; since = $since; job = [ordered]@{ seq = 4; state = 'needs-input'; eta = $null } }),
            @('needs-input pulled', [ordered]@{ kind = 'session'; status = 'needs-input'; chat = 'idle'; since = $since; job = [ordered]@{ seq = 4; state = 'needs-input'; eta = $null } }),
            @('odd job state', [ordered]@{ kind = 'session'; status = 'idle'; since = $since; job = [ordered]@{ seq = 4; state = 'failed'; eta = $null } }),
            @('job row queued', [ordered]@{ kind = 'job'; status = 'queued'; since = $since; sendAt = (Get-NvOverlayRowsAt $nowMs 30); job = [ordered]@{ seq = 9; state = 'queued'; eta = 'next'; wait = $null } }),
            @('upper-case Queued', [ordered]@{ kind = 'job'; status = 'Queued'; since = $since; job = [ordered]@{ seq = 9; state = 'queued'; eta = 'next' } }),
            @('cutoff with a job', [ordered]@{ kind = 'cutoff'; status = 'cutoff'; detail = 'continues at 14:00'; since = $since; resetsAt = (Get-NvOverlayRowsAt $nowMs 60); job = [ordered]@{ seq = 4; state = 'queued'; eta = '14:00' } }),
            @('cutoff no detail', [ordered]@{ kind = 'cutoff'; status = 'CutOff'; detail = $null; since = $null; resetsAt = $null; job = $null }),
            @('idle, ended done', [ordered]@{ kind = 'session'; status = 'idle'; since = $since; job = $null; ended = 'done' }),
            @('idle, ended needs-input, no time', [ordered]@{ kind = 'session'; status = 'idle'; since = $null; job = $null; ended = 'needs-input' }),
            @('idle, ended empty', [ordered]@{ kind = 'session'; status = 'idle'; since = $since; job = $null; ended = '' }),
            @('idle, ended and a queued badge', [ordered]@{ kind = 'session'; status = 'idle'; since = $since; job = [ordered]@{ seq = 1; state = 'queued'; eta = '17:10' }; ended = 'failed' }),
            @('busy, ended is not said', [ordered]@{ kind = 'session'; status = 'busy'; detail = '2 agents'; since = $since; job = $null; ended = 'done' }),
            @('unknown status', [ordered]@{ kind = 'session'; status = 'stalled'; since = $since; job = $null }),
            @('no status', [ordered]@{ kind = 'session'; since = $since })
        )) {
        New-NvOverlayRowsCase 'row' $r[0] $now $kst 'en-US' ([ordered]@{ row = $r[1] })
    }
    # --- a row's age across the DST end ---------------------------------------
    # 09:20Z is 01:20 PST, the hour after 01:00-01:59 PDT came round again:
    # the age is the wall clock's gap, not the time gone by
    $back = '2026-11-01T09:20:00.0000000Z'
    foreach ($a in @(@('10 min on the wall, 70 gone by', '2026-11-01T08:10:00Z'), @('50 min on the wall, 110 gone by', '2026-11-01T07:30:00Z'),
            @('23 h on the wall, a day gone by', '2026-10-31T09:20:00Z'))) {
        New-NvOverlayRowsCase 'stateAge' $a[0] $back $pst 'en-US' ([ordered]@{ row = [ordered]@{ kind = 'session'; status = 'idle'; since = (Get-NvOverlayRowsMs $a[1]); job = $null } })
    }
    # --- Get-ChatAge ----------------------------------------------------------
    foreach ($a in -100, 5, 125, 7300, 90000, 5200000, 40000000, 100000000) { New-NvOverlayRowsCase 'age' "$a s" $now $kst 'en-US' ([ordered]@{ age = $a }) }
    # --- a cut-off's words ----------------------------------------------------
    foreach ($p in @(
            @('auto words', [ordered]@{ why = 'limit'; resetsAt = (Get-NvOverlayRowsAt $nowMs 60) }, [ordered]@{ state = 'armed'; words = 'continues at 13:00' }),
            @('auto, no words', [ordered]@{ why = 'limit'; resetsAt = (Get-NvOverlayRowsAt $nowMs 60) }, [ordered]@{ state = 'ask'; words = '' }),
            @('overloaded', [ordered]@{ why = 'overloaded'; resetsAt = (Get-NvOverlayRowsAt $nowMs 60) }, $null),
            @('restart oom', [ordered]@{ why = 'restart'; cause = 'OOM' }, $null),
            @('restart other', [ordered]@{ why = 'restart'; cause = 'exit' }, $null),
            @('later today', [ordered]@{ why = 'limit'; resetsAt = (Get-NvOverlayRowsAt $nowMs 125) }, $null),
            @('tomorrow', [ordered]@{ why = 'limit'; resetsAt = (Get-NvOverlayRowsAt $nowMs 900) }, $null),
            @('past', [ordered]@{ why = 'limit'; resetsAt = (Get-NvOverlayRowsAt $nowMs -1) }, $null),
            @('now', [ordered]@{ why = 'limit'; resetsAt = $nowMs }, $null),
            @('zero', [ordered]@{ why = 'limit'; resetsAt = 0 }, $null),
            @('none', [ordered]@{ why = '' }, $null)
        )) {
        New-NvOverlayRowsCase 'cutOff' $p[0] $now $kst 'en-US' ([ordered]@{ cutoff = $p[1]; auto = $p[2] })
    }
    New-NvOverlayRowsCase 'cutOff' 'later today (India)' $now 'India Standard Time' 'en-US' ([ordered]@{ cutoff = [ordered]@{ why = 'limit'; resetsAt = (Get-NvOverlayRowsAt $nowMs 125) }; auto = $null })
    New-NvOverlayRowsCase 'cutOff' 'after midnight (Pacific, de-DE)' '2026-10-15T06:30:00.0000000Z' $pst 'de-DE' ([ordered]@{ cutoff = [ordered]@{ why = 'limit'; resetsAt = (Get-NvOverlayRowsMs '2026-10-15T08:00:00Z') }; auto = $null })
    New-NvOverlayRowsCase 'cutOff' 'across the DST end (Pacific)' $dst $pst 'en-US' ([ordered]@{ cutoff = [ordered]@{ why = 'limit'; resetsAt = (Get-NvOverlayRowsMs '2026-11-01T10:00:00Z') }; auto = $null })
    New-NvOverlayRowsCase 'cutOff' 'the repeated hour (Pacific)' '2026-11-01T08:30:00.0000000Z' $pst 'en-US' ([ordered]@{ cutoff = [ordered]@{ why = 'limit'; resetsAt = (Get-NvOverlayRowsMs '2026-11-01T09:30:00Z') }; auto = $null })
    New-NvOverlayRowsCase 'cutOff' 'past the repeated hour (Pacific)' '2026-11-01T08:30:00.0000000Z' $pst 'en-US' ([ordered]@{ cutoff = [ordered]@{ why = 'limit'; resetsAt = (Get-NvOverlayRowsMs '2026-11-01T09:31:00Z') }; auto = $null })
    # --- a held job's words ---------------------------------------------------
    $iso = { param($min) Get-NvOverlayRowsIso (Get-NvOverlayRowsAt $nowMs $min) }
    foreach ($p in @(
            @('background since 5 min', [ordered]@{ state = 'queued'; deferUntil = (& $iso 5); deferWhy = 'background'; deferSince = (& $iso -5) }),
            @('background since 3 days', [ordered]@{ state = 'queued'; deferUntil = (& $iso 5); deferWhy = 'background'; deferSince = (& $iso -4320) }),
            @('background since 8 days', [ordered]@{ state = 'queued'; deferUntil = (& $iso 5); deferWhy = 'background'; deferSince = (& $iso -11520) }),
            @('background since tomorrow', [ordered]@{ state = 'queued'; deferUntil = (& $iso 5); deferWhy = 'background'; deferSince = (& $iso 1500) }),
            @('background, a bad since', [ordered]@{ state = 'queued'; deferUntil = (& $iso 5); deferWhy = 'background'; deferSince = 'never' }),
            @('in-use', [ordered]@{ state = 'Queued'; deferUntil = (& $iso 5); deferWhy = 'IN-USE' }),
            @('turn', [ordered]@{ state = 'Queued'; deferUntil = (& $iso 5); deferWhy = 'TURN' }),
            @('turn, expired', [ordered]@{ state = 'queued'; deferUntil = (& $iso -1); deferWhy = 'turn' }),
            @('codex-held', [ordered]@{ state = 'queued'; deferUntil = (& $iso 5); deferWhy = 'CODEX-HELD' }),
            @('antigravity-held', [ordered]@{ state = 'queued'; deferUntil = (& $iso 5); deferWhy = 'antigravity-held' }),
            @('antigravity-held, in capitals', [ordered]@{ state = 'Queued'; deferUntil = (& $iso 5); deferWhy = 'ANTIGRAVITY-HELD' }),
            @('antigravity-held, expired', [ordered]@{ state = 'queued'; deferUntil = (& $iso -1); deferWhy = 'antigravity-held' }),
            @('vscode', [ordered]@{ state = 'queued'; deferUntil = (& $iso 5); deferWhy = 'vscode' }),
            @('expired', [ordered]@{ state = 'queued'; deferUntil = (& $iso -1); deferWhy = 'in-use' }),
            @('exactly now', [ordered]@{ state = 'queued'; deferUntil = (& $iso 0); deferWhy = 'in-use' }),
            @('no hold', [ordered]@{ state = 'queued'; deferWhy = 'in-use' }),
            @('running', [ordered]@{ state = 'running'; deferUntil = (& $iso 5); deferWhy = 'in-use' }),
            @('an offset stamp', [ordered]@{ state = 'queued'; deferUntil = '2026-10-15T12:10:00+09:00'; deferWhy = 'background'; deferSince = '2026-10-15T11:00:00+09:00' })
        )) {
        New-NvOverlayRowsCase 'deferral' $p[0] $now $kst 'en-US' ([ordered]@{ job = $p[1] })
    }
    New-NvOverlayRowsCase 'deferral' 'background since 5 days (Pacific, the DST end)' $dst $pst 'en-US' ([ordered]@{ job = [ordered]@{ state = 'queued'; deferUntil = (Get-NvOverlayRowsIso ((Get-NvOverlayRowsMs $dst) + 600000)); deferWhy = 'background'; deferSince = '2026-10-27T09:00:00Z' } })
    New-NvOverlayRowsCase 'deferral' 'background since 6 days (Pacific, the DST end)' $dst $pst 'en-US' ([ordered]@{ job = [ordered]@{ state = 'queued'; deferUntil = (Get-NvOverlayRowsIso ((Get-NvOverlayRowsMs $dst) + 600000)); deferWhy = 'background'; deferSince = '2026-10-26T06:00:00Z' } })
    New-NvOverlayRowsCase 'deferral' 'background since 3 days (ko-KR)' $now $kst 'ko-KR' ([ordered]@{ job = [ordered]@{ state = 'queued'; deferUntil = (& $iso 5); deferWhy = 'background'; deferSince = (& $iso -4320) } })
    # --- background words -----------------------------------------------------
    foreach ($b in @(
            @('one workflow', 1, 1, 0, 0), @('3 workflows', 3, 3, 0, 0), @('one agent', 1, 0, 1, 0), @('2 agents', 2, 0, 2, 0),
            @('one shell', 1, 0, 0, 1), @('4 shells', 4, 0, 0, 4), @('mixed', 2, 1, 0, 1), @('a task', 1, 0, 0, 0), @('none', 0, 0, 0, 0), @('negative', -1, -1, 0, 0))) {
        New-NvOverlayRowsCase 'background' $b[0] $now $kst 'en-US' ([ordered]@{ info = [ordered]@{ count = $b[1]; workflows = $b[2]; agents = $b[3]; shells = $b[4] } })
    }
    # --- where ----------------------------------------------------------------
    foreach ($e in 'claude-vscode', 'CLAUDE-VSCODE', 'sdk-py', 'sdk-ts', 'sdk-cli', 'SDK-CLI', 'cli', '') { New-NvOverlayRowsCase 'where' "'$e'" $now $kst 'en-US' ([ordered]@{ entrypoint = $e }) }
    # --- a project's leaf -----------------------------------------------------
    foreach ($p in 'C:\work\proj', 'C:\work\proj\', 'D:/a/b/', 'D:/a\b', '/home/me/x', 'Q:\', 'Q:/', 'Q:', 'Q:foo', 'name', '\\srv\share', '//srv/share/', '\\srv\share\sub', 'C:\a b\c.d', 'a\b:c') {
        New-NvOverlayRowsCase 'leaf' "'$p'" $now $kst 'en-US' ([ordered]@{ cwd = $p })
    }
    # --- cuts -----------------------------------------------------------------
    $emoji = [regex]::Unescape('\ud83d\ude00')
    foreach ($p in @(
            @('short', 'a title', 'a prompt'),
            @('80 and 240', ('t' * 80), ('p' * 240)),
            @('81 and 241', ('t' * 81), ('p' * 241)),
            @('spaces at the cut', (('t' * 77) + '    more'), (('p' * 238) + ' ' + 'q' * 5)),
            @('white space runs', "  tabs`tand`r`nlines  ", "  kept   as is  "),
            @('an emoji at the cut', (('t' * 79) + $emoji + 'x'), (('p' * 238) + $emoji + 'xx')),
            @('emoji before the cut', (('t' * 78) + $emoji + 'xy'), (('p' * 237) + $emoji + 'xyz')),
            @('no-break space', [regex]::Unescape('a\u00a0\u2003b\u3000'), 'x')
        )) {
        New-NvOverlayRowsCase 'cut' $p[0] $now $kst 'en-US' ([ordered]@{ title = (ConvertTo-NvUnits $p[1]); prompt = (ConvertTo-NvUnits $p[2]) })
    }
    # --- notes ----------------------------------------------------------------
    $u = [ordered]@{ provider = 'Claude'; windows = @() }
    $mem = [ordered]@{ percent = 96; freeGB = 1.2; top = @('Code 9.8 GB', '', 'claude 3.1 GB') }
    $leak = [ordered]@{ name = 'WINWORD'; pid = 33188; grewGB = 6.1; minutes = 10; nowGB = 15.8 }
    $leak0 = [ordered]@{ name = 'node'; pid = 0; grewGB = 2; minutes = 9.6; nowGB = 4.25 }
    $ask = [ordered]@{ count = 3; resetsAt = (Get-NvOverlayRowsAt $nowMs -60); restart = 1; cause = 'oom' }
    foreach ($p in @(
            @('none', [ordered]@{ usage = @($u); usageWhy = $null; watcher = 'none'; next = $null; error = $null; memory = $null; leaks = @(); ask = $null; reload = @() }),
            @('everything', [ordered]@{ usage = @(); usageWhy = 'asking'; watcher = 'running'; next = '13:00'; error = 'queue: bad file'; memory = $mem; leaks = @($leak, $null, $leak0); ask = $ask
                    reload = @([ordered]@{ pid = 1; window = 'proj'; id = 'a'; say = 'the extension updated' }, [ordered]@{ pid = 2; window = ''; id = 'b'; say = '' }) }),
            @('usage why, Claude there', [ordered]@{ usage = @([ordered]@{ provider = 'Codex' }, [ordered]@{ provider = 'claude' }); usageWhy = 'asking'; watcher = 'none'; next = $null }),
            @('usage why, Codex only', [ordered]@{ usage = @([ordered]@{ provider = 'Codex' }); usageWhy = 'held'; watcher = 'Stopped'; next = '13:00' }),
            @('next', [ordered]@{ usage = @($u); watcher = 'running'; next = 'Tue 09:00 (retry)' }),
            @('memory, no top', [ordered]@{ memory = [ordered]@{ percent = 90.5; freeGB = 3; top = @() } }),
            @('ask, limit only', [ordered]@{ ask = [ordered]@{ count = 1; resetsAt = (Get-NvOverlayRowsAt $nowMs -1500); restart = 0; cause = '' } }),
            @('ask, restart only', [ordered]@{ ask = [ordered]@{ count = 2; resetsAt = $null; restart = 2; cause = 'crash' } }),
            @('ask, no reset', [ordered]@{ ask = [ordered]@{ count = 2; resetsAt = 0; restart = 0 } })
        )) {
        New-NvOverlayRowsCase 'notes' $p[0] $now $kst 'en-US' ([ordered]@{ header = $p[1] })
    }
    # status words not known: one note, each word and version once
    foreach ($p in @(
            @('state, one word', [ordered]@{ unknownState = @([ordered]@{ word = 'compacting'; version = '2.1.400' }) }),
            @('state, two words and no version', [ordered]@{ unknownState = @([ordered]@{ word = 'compacting'; version = '' }, [ordered]@{ word = 'Compacting'; version = '' }, [ordered]@{ word = 'paused'; version = '' }); next = '13:00' }),
            @('state, a long word with marks', [ordered]@{ unknownState = @([ordered]@{ word = [regex]::Unescape('a\nb\u001b\u200b\u2028\ud83d\ude00') + ('x' * 40); version = "2.1`t.400" }, [ordered]@{ word = 'y'; version = '2.2' }); memory = $mem }),
            @('state, none', [ordered]@{ unknownState = @() })
        )) {
        New-NvOverlayRowsCase 'notes' $p[0] $now $kst 'en-US' ([ordered]@{ header = $p[1] })
    }
    New-NvOverlayRowsCase 'notes' 'everything (de-DE)' $now $kst 'de-DE' ([ordered]@{ header = [ordered]@{ usageWhy = 'asking'; next = '13:00'; memory = $mem; leaks = @($leak, $leak0); ask = $ask } })
    New-NvOverlayRowsCase 'notes' 'ask (Pacific)' $dst $pst 'en-US' ([ordered]@{ header = [ordered]@{ ask = [ordered]@{ count = 1; resetsAt = (Get-NvOverlayRowsMs '2026-11-01T09:30:00Z'); restart = 0 } } })
    # --- counts ---------------------------------------------------------------
    New-NvOverlayRowsCase 'counts' 'hand-made' $now $kst 'en-US' ([ordered]@{
            rows = @(
                [ordered]@{ kind = 'session'; status = 'waiting'; chat = 'waiting'; unread = $true },
                [ordered]@{ kind = 'session'; status = 'needs-input'; chat = 'Busy'; unread = $false },
                [ordered]@{ kind = 'session'; status = 'idle'; chat = 'idle'; tab = $true },
                [ordered]@{ kind = 'session'; status = 'cutoff'; chat = 'cutoff'; auto = [ordered]@{ state = 'Armed' } },
                [ordered]@{ kind = 'cutoff'; status = 'cutoff'; chat = 'cutoff'; auto = [ordered]@{ state = 'ask' } },
                [ordered]@{ kind = 'cutoff'; status = 'cutoff'; chat = 'cutoff'; auto = $null; unread = 1 },
                [ordered]@{ kind = 'cutoff'; status = 'cutoff'; chat = 'cutoff'; auto = [ordered]@{ state = 'due' } },
                [ordered]@{ kind = 'job'; status = 'queued'; chat = $null },
                [ordered]@{ kind = 'job'; status = 'running'; chat = 'idle' }
            )
            jobs = @(
                [ordered]@{ job = [ordered]@{ id = 'a'; state = 'queued' }; first = '' },
                [ordered]@{ job = [ordered]@{ id = 'b'; state = 'QUEUED' }; first = '' },
                [ordered]@{ job = [ordered]@{ id = 'c'; state = 'running' }; first = '' },
                [ordered]@{ job = [ordered]@{ id = 'd'; state = 'needs-input' }; first = '' },
                [ordered]@{ job = [ordered]@{ id = 'e'; state = 'done' }; first = '' }
            )
        })
} -Expect {
    param($In, $Name)
    return (Use-NvCulture ([string]$In.culture) {
            Use-NvTimeZone ([string]$In.zone) {
                Use-NvClock ([string]$In.now) {
                    $n = Get-Date
                    switch ([string]$In.kind) {
                        'rows' { Invoke-NvOverlayRows $In $n }
                        'row' {
                            $r = $In.row
                            $st = Get-ChatOverlayStateText $r $n
                            $ans = ConvertTo-NvOverlayRowsAnswer ([pscustomobject]@{ status = $r.status; since = $r.since; stateText = $st })
                            $c = Get-ChatOverlayRowClock $r
                            [ordered]@{ stateWords = (Get-ChatOverlayStateWords $r); stateText = $ans.stateText; hasAge = $ans.hasAge; clock = [ordered]@{ from = $c.From; to = $c.To; hold = $c.Hold } }
                        }
                        'stateAge' {
                            # Get-ChatAge's own body with its [datetime]::Now
                            # the case's now, which no vector can set
                            $def = (Get-Command Get-ChatAge).Definition
                            if (-not $def.Contains('[datetime]::Now')) { throw 'Get-ChatAge reads no [datetime]::Now' }
                            $ageNow = $n
                            Set-Item -Path function:local:Get-ChatAge -Value ([scriptblock]::Create($def.Replace('[datetime]::Now', '$ageNow')))
                            [ordered]@{ stateText = (Get-ChatOverlayStateText $In.row $n) }
                        }
                        'age' { [ordered]@{ age = (Get-ChatAge ([datetime]::Now.AddSeconds(-[double]$In.age))) } }
                        'cutOff' {
                            $c = ConvertTo-NvOverlayRowsCutOff $In.cutoff
                            $a = if ($In.auto) { ConvertTo-NvOverlayRowsAuto $In.auto } else { $null }
                            [ordered]@{ words = (Format-ChatOverlayCutOff $c $n -Auto $a); reset = (Get-ChatOverlayCutOffReset $c) }
                        }
                        'deferral' { [ordered]@{ wait = (Format-ChatOverlayDeferral $In.job $n) } }
                        'background' {
                            $i = $In.info
                            [ordered]@{ words = (Format-ChatOverlayBackground ([pscustomobject]@{ Count = [int]$i.count; Workflows = [int]$i.workflows; Agents = [int]$i.agents; Shells = [int]$i.shells })) }
                        }
                        'where' { [ordered]@{ where = (Get-ChatOverlayWhere ([string]$In.entrypoint)) } }
                        'leaf' {
                            $s = ConvertTo-NvOverlayRowsSession ([pscustomobject]@{ pid = 1; sessionId = 'leaf'; status = 'waiting'; cwd = [string]$In.cwd; name = 'n' })
                            $rows = @(Get-ChatOverlayRows -Sessions @($s) -Texts @{} -Jobs @() -Eta @{} -Now $n -CutOff @() -Unread @{} -Auto @{} -Background @{} -Tabs @() -SendAt @{})
                            [ordered]@{ project = [string]$rows[0].project }
                        }
                        'cut' {
                            $s = ConvertTo-NvOverlayRowsSession ([pscustomobject]@{ pid = 1; sessionId = 'cut'; status = 'busy'; cwd = 'C:\x'; name = 'n' })
                            $t = [ordered]@{ cut = [pscustomobject]@{ Path = 'C:\t\cut.jsonl'; First = (ConvertFrom-NvUnits $In.title); Prompt = (ConvertFrom-NvUnits $In.prompt); PromptKind = 'user' } }
                            $rows = @(Get-ChatOverlayRows -Sessions @($s) -Texts $t -Jobs @() -Eta @{} -Now $n -CutOff @() -Unread @{} -Auto @{} -Background @{} -Tabs @() -SendAt @{})
                            [ordered]@{ title = (ConvertTo-NvUnits ([string]$rows[0].title)); prompt = (ConvertTo-NvUnits ([string]$rows[0].prompt)) }
                        }
                        'notes' { [ordered]@{ notes = @(Get-ChatOverlayNotes $In.header) } }
                        'counts' {
                            $jv = @(foreach ($j in @($In.jobs)) { [pscustomobject]@{ Job = $j.job; First = [string]$j.first } })
                            [ordered]@{ counts = (Get-NvOverlayRowsCounts @($In.rows) $jv) }
                        }
                        default { throw "a case of kind '$($In.kind)'" }
                    }
                }
            }
        })
}
