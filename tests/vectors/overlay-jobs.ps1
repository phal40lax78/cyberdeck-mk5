# tests/vectors/overlay-jobs.ps1: native/vectors/overlay-jobs.json (native/SPEC.md 6.1).
# The overlay collector's queue part (native/overlay/collect/src/queue.rs):
# the cycle's JobsSig block of Invoke-ChatOverlayCycle (src/overlay-data.ps1)
# run pass by pass on a context of its own - the views, Close-ChatqAnsweredJobs,
# the blocks every 60 s and Get-ChatqEta -SendAt, then the header's next and
# counts - and Test-ChatqJobAnswered and Get-ChatqBlocks on their own.
#
# The block below Invoke-NvOverlayJobsPass runs is the cycle's own lines,
# copied; keep them in step. The shadow collector closes nothing, so
# Complete-ChatqJob is a no-op here: gone is what Close-ChatqAnsweredJobs
# would skip, and the job files stay as they were. Test-ChatqWatcherAlive is
# the input's watcher: the Rust side takes no lock either.
#
# A case writes its files into a data/ of its own: queue/j<n>.json from a
# recipe (as board.ps1's: id j<n>, seq n, title "chat <n>", provider claude,
# cwd code\app, rule typed, kind prompt, promptFile p<n>.md, mode default,
# state queued, createdAt n minutes past 2026-10-14T08:00Z, the recipe's
# other fields over these, a null one dropping it), each job file last
# written an hour before the pass's now plus n seconds; a prompt per job
# ("Prompt <n>." unless prompts says); and files, {path, lines, mtime}. A
# string '@/x/y' in a path, a job's path or home is <data>\x\y, and an
# answer says '@' for <data>. $HOME is <data>\home: Get-ChatqHomeDir and
# Read-ChatqUsageCache are given that in place of the real one.
#
# Zones with no DST, India (+05:30) and Lima (-05:00), now 09:00 UTC on
# Thursday 2026-10-15. A stamp with no zone is UTC to 5.1 and the zone's
# wall clock to pwsh 7. Times in answers are UTC 'o'.

function New-NvOverlayJobsCase {
    param([string]$Name, [System.Collections.IDictionary]$More, [string]$Zone = 'India Standard Time', [int]$Off = 330)
    $in = [ordered]@{ zone = $Zone; utcOffsetMinutes = $Off; now = '2026-10-15T09:00:00.0000000Z' }
    foreach ($k in $More.Keys) { $in[$k] = $More[$k] }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvOverlayJobsJob {
    # a recipe: n, and the fields over n's defaults ($null drops one)
    param([int]$N, [System.Collections.IDictionary]$Set)
    $e = [ordered]@{ n = $N }
    if ($Set) { foreach ($k in @($Set.Keys)) { $e[$k] = $Set[$k] } }
    return $e
}

function Expand-NvOverlayJobsPath {
    param($S, [string]$Data)
    if ($S -is [string] -and $S.StartsWith('@/')) { return $Data + '\' + ($S.Substring(2) -replace '/', '\') }
    return $S
}

function Get-NvOverlayJobsFile {
    # a job file from its recipe
    param($E, [string]$Data)
    $n = [int]$E.n
    $j = [ordered]@{
        id = "j$n"; seq = $n; title = "chat $n"; provider = 'claude'; cwd = 'code\app'; rule = 'typed'; kind = 'prompt'
        promptFile = "p$n.md"; mode = 'default'; state = 'queued'; createdAt = ('2026-10-14T08:' + ([string]$n).PadLeft(2, '0') + ':00.0000000Z')
    }
    foreach ($p in $E.PSObject.Properties) {
        if ($p.Name -ceq 'n') { continue }
        if ($null -eq $p.Value) { $j.Remove($p.Name) } else { $j[$p.Name] = (Expand-NvOverlayJobsPath $p.Value $Data) }
    }
    return $j
}

function Get-NvOverlayJobsList {
    param($In, [string]$Field)
    if ($null -eq $In -or -not $In.PSObject.Properties[$Field]) { return , @() }
    return , @($In.$Field)
}

function Write-NvOverlayJobsText {
    param([string]$Path, [string]$Text, [string]$Utc)
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Path) -Force
    [System.IO.File]::WriteAllText($Path, $Text, (New-Object System.Text.UTF8Encoding $false))
    if ($Utc) {
        $t = [datetime]::Parse($Utc, [System.Globalization.CultureInfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime()
        [System.IO.File]::SetLastWriteTimeUtc($Path, $t)
    }
}

function Write-NvOverlayJobsFiles {
    # one pass's or case's files: jobs (all queue/*.json replaced), prompts,
    # files and state.json
    param($In, [string]$Data, [datetime]$NowUtc)
    $q = $script:ChatqQueueDir
    if ($In.PSObject.Properties['jobs']) {
        if (Test-Path -LiteralPath $q) { Get-ChildItem -LiteralPath $q -Filter *.json -File | Remove-Item -Force }
        $null = New-Item -ItemType Directory -Path $q -Force
        foreach ($e in (Get-NvOverlayJobsList $In 'jobs')) {
            $f = Join-Path $q "j$([int]$e.n).json"
            $at = $NowUtc.AddHours(-1).AddSeconds([int]$e.n).ToString('o')
            Write-NvOverlayJobsText $f (ConvertTo-NvJson (Get-NvOverlayJobsFile $e $Data)) $at
            $pf = if ($e.PSObject.Properties['promptFile']) { $e.promptFile } else { "p$([int]$e.n).md" }
            $own = $In.PSObject.Properties['prompts'] -and $In.prompts.PSObject.Properties[[string]$pf]
            if ($pf -and -not $own) { Write-NvOverlayJobsText (Join-Path $q $pf) "Prompt $([int]$e.n)." }
        }
    }
    if ($In.PSObject.Properties['prompts']) {
        foreach ($p in $In.prompts.PSObject.Properties) { Write-NvOverlayJobsText (Join-Path $q $p.Name) ([string]$p.Value) }
    }
    foreach ($f in (Get-NvOverlayJobsList $In 'files')) {
        $text = (@($f.lines) | ForEach-Object { [string]$_ + "`n" }) -join ''
        Write-NvOverlayJobsText (Expand-NvOverlayJobsPath ([string]$f.path) $Data) $text ([string]$f.mtime)
    }
    if ($In.PSObject.Properties['state']) { Write-NvOverlayJobsText $script:ChatqStatePath (ConvertTo-NvJson $In.state) }
}

function ConvertTo-NvOverlayJobsUtc($D) {
    if ($null -eq $D) { return $null }
    return ([datetime]$D).ToUniversalTime().ToString('o')
}

function ConvertTo-NvOverlayJobsBlocks {
    # Get-ChatqBlocks' answer, lane by lane
    param($Blocks, [string]$Data)
    $out = [ordered]@{}
    foreach ($k in @($Blocks.Keys | Sort-Object)) {
        $b = $Blocks[$k]
        $st = if ($b.PSObject.Properties['Status']) { $b.Status } else { $null }
        $si = if ($b.PSObject.Properties['Since']) { ConvertTo-NvOverlayJobsUtc $b.Since } else { $null }
        $out[([string]$k).Replace($Data, '@')] = [ordered]@{
            until = (ConvertTo-NvOverlayJobsUtc $b.Until); type = $b.Type; source = $b.Source; status = $st; since = $si
        }
    }
    return $out
}

function Invoke-NvOverlayJobsPass {
    # the cycle's queue block, its own lines, on $Ctx; Close-ChatqAnsweredJobs'
    # $Now is the pass's
    param($Ctx)
    $now = Get-Date
    $err = $null
    # --- from Invoke-ChatOverlayCycle -------------------------------------
    $sig = ''
    if (Test-Path -LiteralPath $script:ChatqQueueDir) {
        $max = 0L
        $files = @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter *.json -File -EA SilentlyContinue)
        foreach ($f in $files) { if ($f.LastWriteTimeUtc.Ticks -gt $max) { $max = $f.LastWriteTimeUtc.Ticks } }
        $sig = "$($files.Count)|$max"
    }
    if ($sig -ne $Ctx.JobsSig) {
        $Ctx.JobsSig = $sig
        try {
            $Ctx.Jobs = @(Get-ChatqJobs | Where-Object { $_.state -in 'queued', 'running', 'needs-input' } | ForEach-Object {
                    $first = if ($_.kind -eq 'continue') { 'continue' } else { (Get-ChatqPromptStats ([string](Read-ChatqPrompt $_))).First }
                    [pscustomobject]@{ Job = $_; First = $first }
                })
        }
        catch { $err = "queue: $($_.Exception.Message)" }
        $Ctx.BlocksAt = [datetime]::MinValue
    }
    $gone = @()
    try { $gone = @(Close-ChatqAnsweredJobs $Ctx $now) } catch { $err = "answered jobs: $($_.Exception.Message)" }
    if ($gone) {
        $Ctx.Jobs = @($Ctx.Jobs | Where-Object { [string]$_.Job.id -notin $gone })
    }
    $queued = @($Ctx.Jobs | Where-Object { $_.Job.state -eq 'queued' })
    if (-not $queued) { $Ctx.Blocks = @{} }
    elseif (($now - $Ctx.BlocksAt).TotalSeconds -ge 60) {
        $Ctx.Blocks = try { Get-ChatqBlocks } catch { @{} }
        if (-not $Ctx.Blocks) { $Ctx.Blocks = @{} }
        $Ctx.BlocksAt = $now
    }
    $jobs = @($Ctx.Jobs | ForEach-Object { $_.Job })
    $sendAt = @{}
    $eta = if ($jobs) { Get-ChatqEta $jobs $Ctx.Blocks -SendAt $sendAt } else { @{} }
    $next = $null
    foreach ($j in $jobs) { if ($j.state -eq 'queued' -and $eta[$j.id]) { $next = [string]$eta[$j.id]; break } }
    # --- end of the cycle's lines -----------------------------------------
    $e = [ordered]@{}
    foreach ($k in @($eta.Keys | Sort-Object)) { $e[[string]$k] = [string]$eta[$k] }
    $s = [ordered]@{}
    foreach ($k in @($sendAt.Keys | Sort-Object)) { $s[[string]$k] = ConvertTo-NvOverlayJobsUtc $sendAt[$k] }
    $a = [ordered]@{}
    foreach ($k in @($Ctx.Answered.Keys | Sort-Object)) {
        $v = $Ctx.Answered[$k]
        $a[[string]$k] = [ordered]@{ len = [int64]$v.Len; typedAt = $(if ($null -ne $v.TypedAt) { [int64]$v.TypedAt } else { $null }) }
    }
    return [ordered]@{
        sig = $sig
        views = @($Ctx.Jobs | ForEach-Object { [ordered]@{ id = [string]$_.Job.id; first = [string]$_.First } })
        gone = @($gone | ForEach-Object { [string]$_ })
        eta = $e; sendAt = $s; next = $next
        running = @($jobs | Where-Object { $_.state -eq 'running' }).Count
        queued = $queued.Count
        needsInput = @($jobs | Where-Object { $_.state -eq 'needs-input' }).Count
        error = $(if ($err) { $err.Substring(0, $err.IndexOf(':')) } else { $null })
        answered = $a
    }
}

function Get-NvOverlayJobsLine {
    # a transcript's user record, typed at $At
    param([string]$Text, [string]$At)
    return '{"type":"user","message":{"role":"user","content":"' + $Text + '"},"uuid":"u-' + $At + '","timestamp":"' + $At + '"}'
}

function Get-NvOverlayJobsReply {
    param([string]$At)
    return '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"ok"}]},"timestamp":"' + $At + '"}'
}

function Get-NvOverlayJobsQuota {
    # a transcript line with a quotaLimits record
    param([string]$Status, $ResetsAt, $Type, [string]$At = '2026-10-15T08:00:00.000Z')
    $q = [ordered]@{ status = $Status; resetsAt = $ResetsAt }
    if ($null -ne $Type) { $q['rateLimitType'] = $Type }
    return '{"type":"system","subtype":"api_error","error":{"quotaLimits":' + (ConvertTo-NvJson $q -Compress) + '},"timestamp":"' + $At + '"}'
}

function Get-NvOverlayJobsRollout {
    # a rollout's token_count line with a rate_limits snapshot, as given
    param([string]$Limits)
    return '{"timestamp":"2026-10-15T08:40:00.000Z","type":"event_msg","payload":{"type":"token_count","rate_limits": ' + $Limits + '}}'
}

Register-NvVector -Name 'overlay-jobs' -About 'The overlay collector''s queue part (native/overlay/collect/src/queue.rs), golden. do pass: the queue block of Invoke-ChatOverlayCycle (src/overlay-data.ps1) on a context of its own, pass by pass, each pass''s files written first and the clock at its now; Complete-ChatqJob does nothing (gone is what Close-ChatqAnsweredJobs would skip) and Test-ChatqWatcherAlive is the pass''s watcher. Each pass answers sig, views [{id, first}], gone, eta and sendAt by id, next, running, queued, needsInput, error (the prefix: queue or answered jobs), answered (Ctx.Answered: len, typedAt). texts: sessionId to the open chat''s TypedAt. answered: Ctx.Answered seeded, len and typedAt, at ageSec before now. do answered: Test-ChatqJobAnswered of the job, read back from its file, and typedAt. do blocks: Get-ChatqBlocks, lane to {until, type, source, status, since}. Files: queue/j<n>.json from id j<n>, seq n, title "chat <n>", provider claude, cwd code\app, rule typed, kind prompt, promptFile p<n>.md, mode default, state queued, createdAt n minutes past 2026-10-14T08:00:00Z, the other fields over these, a null one dropping it, last written now - 1 h + n s; prompts "Prompt <n>." unless prompts says; files {path, lines (each ended by LF), mtime}. @/x is <data>\x, in paths, path and home, and answers say @ for <data>; $HOME is <data>\home. Zone utcOffsetMinutes east of UTC; a stamp with no zone is UTC to 5.1 and the zone''s wall clock to pwsh 7. Times are UTC o.' -Cases {
    $lima = 'SA Pacific Standard Time'
    $J = { param($N, $Set) New-NvOverlayJobsJob $N $Set }

    # --- views ----------------------------------------------------------------
    New-NvOverlayJobsCase 'views: states, kinds and first lines' ([ordered]@{ do = 'pass'; passes = @(
                [ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; jobs = @(
                        (& $J 1),
                        (& $J 2 ([ordered]@{ state = 'running' })),
                        (& $J 3 ([ordered]@{ state = 'needs-input'; sessionId = 's3'; provider = 'codex'; endedAt = '2026-10-15T08:00:00Z' })),
                        (& $J 4 ([ordered]@{ state = 'done' })),
                        (& $J 5 ([ordered]@{ state = 'QUEUED'; kind = 'Continue'; promptFile = $null })),
                        (& $J 6 ([ordered]@{ promptFile = 'none.md' })),
                        (& $J 7 ([ordered]@{ state = 'failed' })),
                        (& $J 8 ([ordered]@{ first = '2026-10-15T08:30:00.0000000Z' }))
                    )
                    prompts = [ordered]@{ 'p2.md' = "<!-- chatq: prompt for 'chat 2' (claude). -->`n`n   `n  Run the tests.  `nThen commit."; 'p8.md' = "`n`n second`n" }
                    files = @([ordered]@{ path = '@/queue/none.md.txt'; lines = @('x'); mtime = '2026-10-15T08:00:00Z' })
                }) })
    # a job naming no prompt file reads as an empty prompt (1.3.8): before,
    # its read threw and every pass kept the views it had. A prompt file that
    # is there but will not read still keeps them; no case holds that
    New-NvOverlayJobsCase 'views: a job with no prompt file shows, its first line empty' ([ordered]@{ do = 'pass'; passes = @(
                [ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; jobs = @((& $J 1), (& $J 2)) },
                [ordered]@{ now = '2026-10-15T09:00:05.0000000Z'; jobs = @((& $J 1), (& $J 2), (& $J 3 ([ordered]@{ promptFile = $null }))) },
                [ordered]@{ now = '2026-10-15T09:00:10.0000000Z' },
                [ordered]@{ now = '2026-10-15T09:00:15.0000000Z'; jobs = @((& $J 1), (& $J 3)) }
            ) })
    New-NvOverlayJobsCase 'views: a file that does not parse, and a folder named like a job' ([ordered]@{ do = 'pass'; passes = @(
                [ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; jobs = @((& $J 1))
                    files = @(
                        [ordered]@{ path = '@/queue/bad.json'; lines = @('{"id": "jx", '); mtime = '2026-10-15T08:30:00Z' },
                        [ordered]@{ path = '@/queue/dir.json/x.txt'; lines = @('x'); mtime = '2026-10-15T08:30:00Z' },
                        [ordered]@{ path = '@/queue/noid.json'; lines = @('{"state": "queued"}'); mtime = '2026-10-15T08:20:00Z' }
                    )
                }) })
    New-NvOverlayJobsCase 'views: no queue folder' ([ordered]@{ do = 'pass'; passes = @([ordered]@{ now = '2026-10-15T09:00:00.0000000Z' }) })

    # --- eta ------------------------------------------------------------------
    $state = [ordered]@{
        blocked = [ordered]@{ claude = [ordered]@{ until = '2026-10-15T11:00:00.0000000Z'; type = 'five_hour'; source = 'probe' } }
        outage = [ordered]@{ codex = [ordered]@{ since = '2026-10-15T08:10:00.0000000Z'; next = '2026-10-15T09:20:00.0000000Z'; status = 'major_outage' } }
        listening = $false
    }
    $waits = @(
        (& $J 1 ([ordered]@{ state = 'running' })),
        (& $J 2),
        (& $J 3),
        (& $J 4 ([ordered]@{ provider = 'codex' })),
        (& $J 5 ([ordered]@{ home = '@/work'; notBefore = '2026-10-15T20:00:00.0000000Z' })),
        (& $J 6 ([ordered]@{ provider = 'copilot' })),
        (& $J 7 ([ordered]@{ provider = 'copilot'; deferUntil = '2026-10-15T10:00:00.0000000Z'; deferWhy = 'background'; deferSince = '2026-10-15T08:00:00.0000000Z' })),
        (& $J 8 ([ordered]@{ provider = 'copilot'; deferUntil = '2026-10-15T10:00:00.0000000Z'; deferWhy = 'VSCode' })),
        (& $J 9 ([ordered]@{ provider = 'copilot'; retryAt = '2026-10-15T10:30:00.0000000Z' })),
        (& $J 10 ([ordered]@{ provider = 'copilot'; deferUntil = '2026-10-15T10:00:00.0000000Z'; deferWhy = 'in-use'; notBefore = '2026-10-15T12:00:00.0000000Z' })),
        (& $J 11 ([ordered]@{ provider = 'copilot'; deferUntil = '2026-10-15T08:00:00.0000000Z'; deferWhy = 'busy' })),
        (& $J 12 ([ordered]@{ provider = 'copilot'; deferUntil = '2026-10-15T10:00:00.0000000Z'; deferWhy = 'busy' })),
        (& $J 13 ([ordered]@{ provider = 'copilot'; deferUntil = '2026-10-15T10:00:00.0000000Z'; deferWhy = 'in-use' })),
        (& $J 14 ([ordered]@{ provider = 'copilot'; deferUntil = '2026-10-15T10:00:00.0000000Z'; deferWhy = 'background'; deferSince = '2026-10-01T08:00:00.0000000Z' })),
        (& $J 15 ([ordered]@{ provider = 'copilot'; notBefore = '2026-10-17T03:00:00.0000000Z' })),
        (& $J 16 ([ordered]@{ state = 'needs-input' })),
        (& $J 17 ([ordered]@{ provider = 'copilot'; deferUntil = '2026-10-15T10:00:00.0000000Z'; deferWhy = 'background'; deferSince = '2026-10-13T08:00:00.0000000Z' })),
        (& $J 18 ([ordered]@{ provider = 'copilot'; deferUntil = '2026-10-15T10:00:00.0000000Z'; deferWhy = 'turn' })),
        (& $J 19 ([ordered]@{ provider = 'copilot'; deferUntil = '2026-10-15T10:00:00.0000000Z'; deferWhy = 'turn'; notBefore = '2026-10-15T12:00:00.0000000Z' }))
    )
    New-NvOverlayJobsCase 'eta: every wait, India' ([ordered]@{ do = 'pass'; passes = @([ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; watcher = $true; state = $state; jobs = $waits }) })
    New-NvOverlayJobsCase 'eta: every wait, Lima' ([ordered]@{ do = 'pass'; passes = @([ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; watcher = $true; state = $state; jobs = $waits }) }) $lima -300
    New-NvOverlayJobsCase 'eta: nothing running, the first free one is next' ([ordered]@{ do = 'pass'; passes = @([ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; jobs = @((& $J 1), (& $J 2), (& $J 3 ([ordered]@{ notBefore = '2026-10-15T09:30:00Z' })), (& $J 4 ([ordered]@{ notBefore = '2026-10-15T09:30:20Z' }))) }) })
    # N slots: state.json's slots; the same jobs at one slot
    # are the old chain, run after run
    $side = @(
        (& $J 1 ([ordered]@{ state = 'running'; sessionId = 'a' })),
        (& $J 2 ([ordered]@{ state = 'running'; sessionId = 'b' })),
        (& $J 3 ([ordered]@{ sessionId = 'c' })),
        (& $J 4 ([ordered]@{ sessionId = 'd' })),
        (& $J 5 ([ordered]@{ sessionId = 'E' })),
        (& $J 6 ([ordered]@{ sessionId = 'A' })),
        (& $J 7 ([ordered]@{ provider = 'codex' })),
        (& $J 8 ([ordered]@{ notBefore = '2026-10-15T09:30:00Z'; sessionId = 's1' })),
        (& $J 9 ([ordered]@{ notBefore = '2026-10-15T09:30:20Z'; sessionId = 's2' })),
        (& $J 10 ([ordered]@{ notBefore = '2026-10-15T09:30:40Z'; sessionId = 's3' })),
        (& $J 11 ([ordered]@{ notBefore = '2026-10-15T09:30:50Z'; sessionId = 's4' })),
        (& $J 12 ([ordered]@{ notBefore = '2026-10-15T09:30:10Z'; sessionId = 'S1' })),
        (& $J 13 ([ordered]@{ notBefore = '2026-10-15T09:30:10Z' })),
        (& $J 14 ([ordered]@{ notBefore = '2026-10-15T09:30:10Z' }))
    )
    New-NvOverlayJobsCase 'eta: three slots, a place free, the job N back, the chat''s own, and jobs due together' ([ordered]@{ do = 'pass'; passes = @([ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; state = [ordered]@{ slots = 3 }; jobs = $side }) })
    New-NvOverlayJobsCase 'eta: three slots, one run going' ([ordered]@{ do = 'pass'; passes = @([ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; state = [ordered]@{ slots = 3 }; jobs = @((& $J 1 ([ordered]@{ state = 'running'; sessionId = 'a' })), (& $J 2 ([ordered]@{ sessionId = 'a' })), (& $J 3 ([ordered]@{ sessionId = 'b' })), (& $J 4 ([ordered]@{ sessionId = 'c' })), (& $J 5 ([ordered]@{ sessionId = 'd' })), (& $J 6 ([ordered]@{ sessionId = 'e' })))  }) })
    New-NvOverlayJobsCase 'eta: one slot, the same jobs run after run' ([ordered]@{ do = 'pass'; passes = @([ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; jobs = @($side | Where-Object { $_.n -ne 2 }) }) })
    New-NvOverlayJobsCase 'eta: a slots that is no whole number is 1, 999 is no limit' ([ordered]@{ do = 'pass'; passes = @(
                [ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; state = [ordered]@{ slots = '3' }; jobs = $side },
                [ordered]@{ now = '2026-10-15T09:00:01.0000000Z'; state = [ordered]@{ slots = 999 }; jobs = $side + @((& $J 20 ([ordered]@{ sessionId = 'z' }))) }
            ) })
    New-NvOverlayJobsCase 'eta: stamps with no zone, Lima' ([ordered]@{ do = 'pass'; passes = @([ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; jobs = @(
                        (& $J 1 ([ordered]@{ notBefore = '2026-10-15T06:00:00' })),
                        (& $J 2 ([ordered]@{ retryAt = '2026-10-15T08:30:00' })),
                        (& $J 3 ([ordered]@{ notBefore = '2026-10-15T03:00:00' }))
                    ) }) }) $lima -300
    New-NvOverlayJobsCase 'eta: blocks kept a minute, and dropped with nothing queued' ([ordered]@{ do = 'pass'; passes = @(
                [ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; watcher = $true; state = $state; jobs = @((& $J 1)) },
                [ordered]@{ now = '2026-10-15T09:00:30.0000000Z'; watcher = $true; state = [ordered]@{ listening = $false } },
                [ordered]@{ now = '2026-10-15T09:01:00.0000000Z'; watcher = $true },
                [ordered]@{ now = '2026-10-15T09:01:10.0000000Z'; watcher = $true; state = $state; jobs = @((& $J 1 ([ordered]@{ state = 'running' }))) },
                [ordered]@{ now = '2026-10-15T09:01:20.0000000Z'; watcher = $true; jobs = @((& $J 1)) }
            ) })

    # --- answered jobs --------------------------------------------------------
    $end = '2026-10-15T08:00:00.0000000Z'
    New-NvOverlayJobsCase 'answered: open chats' ([ordered]@{ do = 'pass'; passes = @([ordered]@{ now = '2026-10-15T09:00:00.0000000Z'
                    jobs = @(
                        (& $J 1 ([ordered]@{ state = 'needs-input'; sessionId = 's1'; endedAt = $end })),
                        (& $J 2 ([ordered]@{ state = 'needs-input'; sessionId = 's2'; endedAt = $end })),
                        (& $J 3 ([ordered]@{ state = 'needs-input'; sessionId = 's3'; endedAt = $end; provider = 'codex' })),
                        (& $J 4 ([ordered]@{ state = 'needs-input'; endedAt = $end })),
                        (& $J 5 ([ordered]@{ state = 'Needs-Input'; sessionId = 'S5'; endedAt = $end; provider = 'Claude' })),
                        (& $J 6 ([ordered]@{ state = 'needs-input'; sessionId = 's6' })),
                        (& $J 7 ([ordered]@{ state = 'needs-input'; sessionId = 's7'; endedAt = $end })),
                        (& $J 8)
                    )
                    texts = [ordered]@{ s1 = 1792051200001; s2 = 1792051200000; s3 = 1792054000000; s5 = 1792054000000; s6 = 1792054000000; s7 = 0 }
                }) })
    $tp = '@/t/s1.jsonl'
    $old = Get-NvOverlayJobsLine 'start it' '2026-10-15T07:58:00.000Z'
    New-NvOverlayJobsCase 'answered: a transcript read once it moved, then a minute on' ([ordered]@{ do = 'pass'; passes = @(
                [ordered]@{ now = '2026-10-15T09:00:00.0000000Z'
                    jobs = @((& $J 1 ([ordered]@{ state = 'needs-input'; sessionId = 's1'; endedAt = $end; path = $tp })), (& $J 2))
                    files = @([ordered]@{ path = $tp; lines = @($old); mtime = '2026-10-15T07:59:00Z' })
                },
                [ordered]@{ now = '2026-10-15T09:00:10.0000000Z'
                    files = @([ordered]@{ path = $tp; lines = @($old, (Get-NvOverlayJobsReply '2026-10-15T08:30:00.000Z')); mtime = '2026-10-15T08:30:00Z' })
                },
                [ordered]@{ now = '2026-10-15T09:00:40.0000000Z'
                    files = @([ordered]@{ path = $tp; lines = @($old, (Get-NvOverlayJobsReply '2026-10-15T08:30:00.000Z'), (Get-NvOverlayJobsLine 'go on' '2026-10-15T08:31:00.000Z')); mtime = '2026-10-15T08:31:00Z' })
                },
                [ordered]@{ now = '2026-10-15T09:01:10.0000000Z' },
                [ordered]@{ now = '2026-10-15T09:01:20.0000000Z' }
            ) })
    New-NvOverlayJobsCase 'answered: seeded, read again only when due' ([ordered]@{ do = 'pass'; passes = @(
                [ordered]@{ now = '2026-10-15T09:00:00.0000000Z'
                    jobs = @(
                        (& $J 1 ([ordered]@{ state = 'needs-input'; sessionId = 's1'; endedAt = $end; path = '@/t/a.jsonl' })),
                        (& $J 2 ([ordered]@{ state = 'needs-input'; sessionId = 's2'; endedAt = $end; path = '@/t/b.jsonl' })),
                        (& $J 3 ([ordered]@{ state = 'needs-input'; sessionId = 's3'; endedAt = $end; path = '@/t/c.jsonl' })),
                        (& $J 4 ([ordered]@{ state = 'needs-input'; sessionId = 's4'; endedAt = $end; path = '@/t/none.jsonl' }))
                    )
                    files = @(
                        [ordered]@{ path = '@/t/a.jsonl'; lines = @($old); mtime = '2026-10-15T08:40:00Z' },
                        [ordered]@{ path = '@/t/b.jsonl'; lines = @($old, (Get-NvOverlayJobsLine 'later' '2026-10-15T08:40:00.000Z')); mtime = '2026-10-15T08:40:00Z' },
                        [ordered]@{ path = '@/t/c.jsonl'; lines = @($old); mtime = '2026-10-15T08:40:00Z' }
                    )
                    answered = [ordered]@{
                        j1 = [ordered]@{ len = -1; ageSec = 10; typedAt = 1792052000000 }
                        j2 = [ordered]@{ len = -1; ageSec = 10; typedAt = $null }
                        j3 = [ordered]@{ len = -1; ageSec = 100; typedAt = 1792052000000 }
                        j4 = [ordered]@{ len = 5; ageSec = 100; typedAt = 1792052000000 }
                    }
                }) })
    # a length seen a minute ago and the same now is not read again, even
    # with a prompt in it; one that changed is
    $later = @($old, (Get-NvOverlayJobsLine 'later' '2026-10-15T08:40:00.000Z'))
    $laterLen = $script:NvUtf8.GetByteCount((($later -join "`n") + "`n"))
    New-NvOverlayJobsCase 'answered: the same length a minute on is not read again' ([ordered]@{ do = 'pass'; passes = @(
                [ordered]@{ now = '2026-10-15T09:00:00.0000000Z'
                    jobs = @(
                        (& $J 1 ([ordered]@{ state = 'needs-input'; sessionId = 's1'; endedAt = $end; path = '@/t/a.jsonl' })),
                        (& $J 2 ([ordered]@{ state = 'needs-input'; sessionId = 's2'; endedAt = $end; path = '@/t/b.jsonl' }))
                    )
                    files = @(
                        [ordered]@{ path = '@/t/a.jsonl'; lines = $later; mtime = '2026-10-15T08:40:00Z' },
                        [ordered]@{ path = '@/t/b.jsonl'; lines = $later; mtime = '2026-10-15T08:40:00Z' }
                    )
                    answered = [ordered]@{
                        j1 = [ordered]@{ len = $laterLen; ageSec = 100; typedAt = $null }
                        j2 = [ordered]@{ len = ($laterLen + 1); ageSec = 100; typedAt = $null }
                    }
                }) })
    New-NvOverlayJobsCase 'answered: looked up again, requeued meanwhile' ([ordered]@{ do = 'pass'; passes = @(
                [ordered]@{ now = '2026-10-15T09:00:00.0000000Z'; jobs = @((& $J 1 ([ordered]@{ state = 'needs-input'; sessionId = 's1'; endedAt = $end }))) },
                [ordered]@{ now = '2026-10-15T09:00:05.0000000Z'; jobs = @((& $J 1 ([ordered]@{ sessionId = 's1'; endedAt = $end })), (& $J 2 ([ordered]@{ promptFile = $null })))
                    texts = [ordered]@{ s1 = 1792054000000 }
                }) })
    New-NvOverlayJobsCase 'answered: two files with one id' ([ordered]@{ do = 'pass'; passes = @([ordered]@{ now = '2026-10-15T09:00:00.0000000Z'
                    jobs = @(
                        (& $J 1 ([ordered]@{ id = 'dup'; state = 'needs-input'; sessionId = 's1'; endedAt = $end })),
                        (& $J 2 ([ordered]@{ id = 'DUP'; state = 'queued'; sessionId = 's1'; endedAt = $end }))
                    )
                    texts = [ordered]@{ s1 = 1792054000000 }
                }) })
    New-NvOverlayJobsCase 'answered: an end with no zone, Lima' ([ordered]@{ do = 'pass'; passes = @([ordered]@{ now = '2026-10-15T09:00:00.0000000Z'
                    jobs = @((& $J 1 ([ordered]@{ state = 'needs-input'; sessionId = 's1'; endedAt = '2026-10-15T05:00:00' })))
                    texts = [ordered]@{ s1 = 1792053000000 }
                }) }) $lima -300

    foreach ($r in @(
            @('after', 'needs-input', $end, 1792051200001), @('equal', 'needs-input', $end, 1792051200000),
            @('zero', 'needs-input', $end, 0), @('none', 'needs-input', $end, $null), @('upper case', 'NEEDS-INPUT', $end, 1792054000000),
            @('queued', 'queued', $end, 1792054000000), @('no end', 'needs-input', $null, 1792054000000), @('bad end', 'needs-input', 'soon', 1792054000000),
            @('offset end', 'needs-input', '2026-10-15T13:30:00+05:30', 1792051200001)
        )) {
        $job = [ordered]@{ id = 'j1'; state = $r[1] }
        if ($null -ne $r[2]) { $job['endedAt'] = $r[2] }
        New-NvOverlayJobsCase "Test-ChatqJobAnswered: $($r[0])" ([ordered]@{ do = 'answered'; job = $job; typedAt = $r[3] })
    }
    New-NvOverlayJobsCase 'Test-ChatqJobAnswered: no zone, Lima' ([ordered]@{ do = 'answered'; job = [ordered]@{ id = 'j1'; state = 'needs-input'; endedAt = '2026-10-15T05:00:00' }; typedAt = 1792053000000 }) $lima -300

    # --- blocks ---------------------------------------------------------------
    New-NvOverlayJobsCase 'blocks: the watcher''s own view' ([ordered]@{ do = 'blocks'; watcher = $true; state = [ordered]@{
                blocked = [ordered]@{
                    claude = [ordered]@{ until = '2026-10-15T11:00:00.0000000Z'; type = 'five_hour'; source = 'probe' }
                    'codex|ci' = [ordered]@{ until = '2026-10-15T08:00:00.0000000Z'; type = 'weekly'; source = 'probe' }
                }
                outage = [ordered]@{ 'claude|work' = [ordered]@{ since = '2026-10-15T08:10:00.0000000Z'; next = '2026-10-15T09:20:00.0000000Z'; status = 'major_outage' }; 'codex' = [ordered]@{ status = 'x' } }
            } })
    $pj = '@/home/.claude/projects/p1'
    $claude = @(
        [ordered]@{ path = "$pj/a.jsonl"; mtime = '2026-10-15T08:00:00Z'; lines = @(
                (Get-NvOverlayJobsQuota 'rejected' 1792069200 'opus'),
                (Get-NvOverlayJobsQuota 'allowed' 1792069200 'five_hour'),
                (Get-NvOverlayJobsQuota 'rejected' 1792051200 'five_hour'),
                (Get-NvOverlayJobsQuota 'rejected' 1792062000 'five_hour'),
                (Get-NvOverlayJobsQuota 'rejected' 1792062600 $null)
            )
        },
        [ordered]@{ path = "$pj/old.jsonl"; mtime = '2026-10-07T08:00:00Z'; lines = @((Get-NvOverlayJobsQuota 'rejected' 1792069200 'weekly')) },
        [ordered]@{ path = "$pj/a/subagents/w/s.jsonl"; mtime = '2026-10-15T08:30:00Z'; lines = @((Get-NvOverlayJobsQuota 'REJECTED' 1792065600 'Seven_Day')) },
        [ordered]@{ path = "$pj/a/subagents/s-old.jsonl"; mtime = '2026-10-15T02:30:00Z'; lines = @((Get-NvOverlayJobsQuota 'rejected' 1792069200 'weekly')) },
        [ordered]@{ path = "$pj/b.txt"; mtime = '2026-10-15T08:00:00Z'; lines = @((Get-NvOverlayJobsQuota 'rejected' 1792069200 'weekly')) }
    )
    New-NvOverlayJobsCase 'blocks: a listening watcher is scanned' ([ordered]@{ do = 'blocks'; watcher = $true; state = [ordered]@{ listening = $true; blocked = [ordered]@{ claude = [ordered]@{ until = '2026-10-15T11:00:00.0000000Z'; type = 'five_hour'; source = 'probe' } } }; files = $claude })
    New-NvOverlayJobsCase 'blocks: Claude transcripts' ([ordered]@{ do = 'blocks'; watcher = $false; files = $claude })
    New-NvOverlayJobsCase 'blocks: a reset in a fraction of a second' ([ordered]@{ do = 'blocks'; files = @(
                [ordered]@{ path = "$pj/a.jsonl"; mtime = '2026-10-15T08:00:00Z'; lines = @((Get-NvOverlayJobsQuota 'rejected' 1792062001.5 'five_hour'), (Get-NvOverlayJobsQuota 'rejected' 1792062000.5 'five_hour')) }
            ) })
    $cache = '{"numStartups":3,"cachedUsageUtilization":{"fetchedAtMs":1792051200000,"utilization":{"limits":[' +
    '{"kind":"five_hour","percent":100,"resets_at":"2026-10-15T12:59:59.855Z"},' +
    '{"kind":"opus","percent":100,"resets_at":"2026-10-15T15:00:00Z"},' +
    '{"percent":100,"resets_at":"2026-10-15T16:00:00Z","scope":"model"},' +
    '{"kind":"weekly","percent":99.5,"resets_at":"2026-10-15T17:00:00Z"},' +
    '{"kind":"seven_day","percent":100,"resets_at":"2026-10-23T09:00:00Z"},' +
    '{"kind":"weekly","percent":"100","resets_at":"2026-10-15T08:00:00Z"}]}},"other":{"a":"}"}}'
    New-NvOverlayJobsCase 'blocks: the usage cache, later than the transcripts' ([ordered]@{ do = 'blocks'; files = @($claude) + @([ordered]@{ path = '@/home/.claude.json'; mtime = '2026-10-15T08:00:00Z'; lines = @($cache) }) })
    New-NvOverlayJobsCase 'blocks: the usage cache with none full' ([ordered]@{ do = 'blocks'; files = @([ordered]@{ path = '@/home/.claude.json'; mtime = '2026-10-15T08:00:00Z'; lines = @('{"cachedUsageUtilization":{"fetchedAtMs":1792051200000,"utilization":{"limits":{"kind":"five_hour","percent":50,"resets_at":"2026-10-15T12:00:00Z"}}}}') }) })
    $cx = '@/home/.codex/sessions/2026/10/15'
    $full = '{"primary":{"used_percent":100.0,"window_minutes":300,"resets_at":1792062000},"secondary":{"used_percent":100,"window_minutes":10080,"resets_at":1792141200}}'
    New-NvOverlayJobsCase 'blocks: a Codex rollout' ([ordered]@{ do = 'blocks'; files = @(
                [ordered]@{ path = "$cx/r1.jsonl"; mtime = '2026-10-15T08:50:00Z'; lines = @(
                        (Get-NvOverlayJobsRollout '{"primary":{"used_percent":100,"window_minutes":300,"resets_at":1792069200}}'),
                        (Get-NvOverlayJobsRollout $full),
                        '{"timestamp":"2026-10-15T08:41:00.000Z","payload":{"rate_limits":{"primary":{"used_percent":100,'
                    )
                }
            ) })
    New-NvOverlayJobsCase 'blocks: a Codex snapshot with no window stops the walk' ([ordered]@{ do = 'blocks'; files = @(
                [ordered]@{ path = "$cx/r1.jsonl"; mtime = '2026-10-15T08:50:00Z'; lines = @((Get-NvOverlayJobsRollout $full)) },
                [ordered]@{ path = "$cx/r2.jsonl"; mtime = '2026-10-15T08:55:00Z'; lines = @((Get-NvOverlayJobsRollout '{"primary":null,"secondary":{"window_minutes":300}}')) }
            ) })
    New-NvOverlayJobsCase 'blocks: Codex windows by length and by place' ([ordered]@{ do = 'blocks'; files = @(
                [ordered]@{ path = "$cx/r1.jsonl"; mtime = '2026-10-15T08:50:00Z'; lines = @(
                        (Get-NvOverlayJobsRollout '{"primary":{"usedPercent":100,"windowDurationMins":43200,"resetsAt":1792141200},"secondary":{"used_percent":120,"resets_at":1792065600}}')
                    )
                },
                [ordered]@{ path = "$cx/r0.jsonl"; mtime = '2026-10-15T08:00:00Z'; lines = @((Get-NvOverlayJobsRollout $full)) }
            ) })
    New-NvOverlayJobsCase 'blocks: Codex secondary by place, a window not full' ([ordered]@{ do = 'blocks'; files = @(
                [ordered]@{ path = "$cx/r1.jsonl"; mtime = '2026-10-15T08:50:00Z'; lines = @(
                        (Get-NvOverlayJobsRollout '{"primary":{"used_percent":99,"resets_at":1792141200},"secondary":{"used_percent":100,"resets_at":1792065600}}')
                    )
                }
            ) })
    New-NvOverlayJobsCase 'blocks: the lanes of queued jobs' ([ordered]@{ do = 'blocks'
            jobs = @(
                (& $J 1 ([ordered]@{ home = '@/work' })),
                (& $J 2 ([ordered]@{ provider = 'codex'; home = '@/cx' })),
                (& $J 3 ([ordered]@{ state = 'done'; home = '@/other' })),
                (& $J 4 ([ordered]@{ state = 'QUEUED'; provider = 'copilot'; home = '@/cp' })),
                (& $J 5 ([ordered]@{ home = '' }))
            )
            files = @(
                [ordered]@{ path = '@/work/projects/x/a.jsonl'; mtime = '2026-10-15T08:00:00Z'; lines = @((Get-NvOverlayJobsQuota 'rejected' 1792062000 'five_hour')) },
                [ordered]@{ path = '@/other/projects/x/a.jsonl'; mtime = '2026-10-15T08:00:00Z'; lines = @((Get-NvOverlayJobsQuota 'rejected' 1792062000 'five_hour')) },
                [ordered]@{ path = '@/cp/projects/y/b.jsonl'; mtime = '2026-10-15T08:00:00Z'; lines = @((Get-NvOverlayJobsQuota 'rejected' 1792065600 'weekly')) },
                [ordered]@{ path = '@/cx/sessions/r.jsonl'; mtime = '2026-10-15T08:00:00Z'; lines = @((Get-NvOverlayJobsRollout $full)) },
                [ordered]@{ path = '@/home/.claude/projects/z/c.jsonl'; mtime = '2026-10-15T08:00:00Z'; lines = @((Get-NvOverlayJobsQuota 'rejected' 1792069200 'session')) }
            ) })
} -Expect {
    param($In, $Name)
    $ojData = Enter-NvData $Name
    $ojWatcher = [bool]($In.PSObject.Properties['watcher'] -and $In.watcher)
    # the shadow's seams: no lock, no write, $HOME in the case's data/
    function Test-ChatqWatcherAlive { $ojWatcher }
    function Complete-ChatqJob { }
    function Get-ChatqHomeDir {
        param([string]$Provider, [string]$Override)
        if ($Override) { return $Override }
        if ($Provider -eq 'codex') { return (Join-Path (Join-Path $ojData 'home') '.codex') }
        return (Join-Path (Join-Path $ojData 'home') '.claude')
    }
    $ojCache = ${function:Read-ChatqUsageCache}
    function Read-ChatqUsageCache {
        param([string]$ConfigDir)
        if (-not $ConfigDir) { $ConfigDir = Join-Path $ojData 'home' }
        & $ojCache $ConfigDir
    }
    Use-NvCulture 'en-US' {
        Use-NvTimeZone ([string]$In.zone) {
            Use-NvClock ([string]$In.now) {
                $ojOff = [System.TimeZoneInfo]::Local.GetUtcOffset((Get-Date)).TotalMinutes
                if ($ojOff -ne [int]$In.utcOffsetMinutes) { throw "$($In.zone) is $ojOff minutes from UTC, not $($In.utcOffsetMinutes)" }
                $ojNow = [datetime]::Parse([string]$In.now, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime()
                switch ([string]$In.do) {
                    'answered' {
                        $null = New-Item -ItemType Directory -Path $script:ChatqQueueDir -Force
                        $ojF = Join-Path $script:ChatqQueueDir 'j1.json'
                        Write-NvOverlayJobsText $ojF (ConvertTo-NvJson $In.job)
                        $ojT = if ($null -ne $In.typedAt) { [int64]$In.typedAt } else { $null }
                        return [bool](Test-ChatqJobAnswered (Read-ChatqJson $ojF) $ojT)
                    }
                    'blocks' {
                        Write-NvOverlayJobsFiles $In $ojData $ojNow
                        return (ConvertTo-NvOverlayJobsBlocks (Get-ChatqBlocks) $ojData)
                    }
                    'pass' {
                        $ojCtx = @{ Jobs = @(); JobsSig = $null; Blocks = @{}; BlocksAt = [datetime]::MinValue; Answered = @{}; Text = @{} }
                        $ojOut = New-Object System.Collections.Generic.List[object]
                        foreach ($ojP in @($In.passes)) {
                            Set-NvClock ([string]$ojP.now)
                            $ojWatcher = [bool]($ojP.PSObject.Properties['watcher'] -and $ojP.watcher)
                            $ojPNow = [datetime]::Parse([string]$ojP.now, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToUniversalTime()
                            Write-NvOverlayJobsFiles $ojP $ojData $ojPNow
                            $ojCtx.Text = @{}
                            if ($ojP.PSObject.Properties['texts']) {
                                foreach ($ojX in $ojP.texts.PSObject.Properties) { $ojCtx.Text[$ojX.Name] = @{ TypedAt = $ojX.Value } }
                            }
                            if ($ojP.PSObject.Properties['answered']) {
                                foreach ($ojX in $ojP.answered.PSObject.Properties) {
                                    $ojV = $ojX.Value
                                    $ojCtx.Answered[$ojX.Name] = @{ Len = [int64]$ojV.len; At = (Get-Date).AddSeconds(-[int]$ojV.ageSec); TypedAt = $(if ($null -ne $ojV.typedAt) { [int64]$ojV.typedAt } else { $null }) }
                                }
                            }
                            [void]$ojOut.Add((Invoke-NvOverlayJobsPass $ojCtx))
                        }
                        return , @($ojOut.ToArray())
                    }
                }
                throw "no such do: $($In.do)"
            }
        }
    }
}
