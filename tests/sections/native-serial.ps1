# tests/sections/native-serial.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set,
# native.ps1's twin harness (New-NvFixture, Start-NvEngine, Read-NvRun) above all.

# --- the serial twin: jobs side by side ---
Section 'native serial twin'
# No PowerShell twin can exist for N > 1, so the oracle is chatqd at 1: one
# scenario, a fixture of its own each, run at 1 (the `parallel` seam, which
# the fixtures of native.ps1 set to 1 in any case) and with no limit (no seam
# and no `parallel` in config.json: the default itself) and compared. Compared: every job's final file less its stamps, the
# set of alerts.log lines (and each job's own alerts, by the CHATQ_JOB an
# alert command is given), each job's .jsonl and each run-state file's last
# phase. Not compared: the order of lines across jobs. Where a stop in one
# run changes what the others do (a lane limited mid-run, an outage, a login
# failure) the two differ by design: those cases are the lane rule's own.
# The runs overlap for certain: the fake CLI (FAKE_HOLD) writes its first
# line and waits for <hold>\<sessionId>.go. At 1 every go file is there
# before the run, or the twin would wait for ever; wide the harness writes
# them once every run of the first wave has a line in its .jsonl, reading
# state.json first: that wave is going at once, and nothing else is.
if (-not (Get-Command New-NvFixture -EA SilentlyContinue)) {
    Write-Host '  skip  the serial twin: no real chatqd build, so native.ps1 made no twin harness' -ForegroundColor Yellow
}
else {
    $nvSrToastsAt = $script:Toasts.Count
    $nvSrNtfysAt = $script:Ntfys.Count
    $script:nvAskText = $null
    # an alert command that records each alert's event and CHATQ_JOB
    $nvSrCfg = [ordered]@{ toast = $false; handover = $false; command = "[IO.File]::AppendAllText('{root}\hook.txt', `$env:CHATQ_EVENT + '|' + `$env:CHATQ_JOB + [char]10)" }
    # a job as New-NvJob makes it, or the continue of its chat, with a number of its own: each job is
    # made and removed in turn, so every one would be #1, and alerts name a job by its number
    $script:nvSrSeq = 100
    function New-NvSrJob([string]$Target, [string]$Text, [switch]$Continue, [hashtable]$Set = @{}) {
        $j = if ($Continue) { New-TestJob $Target '' -Continue } else { New-TestJob $Target $Text }
        $Set['seq'] = ++$script:nvSrSeq
        foreach ($k in $Set.Keys) { Set-ChatqProp $j $k $Set[$k] }
        if ($Set.Count) { $null = Save-ChatqJob $j -Existing }
        foreach ($f in "$($j.id).json", $j.promptFile) { if ($f) { Copy-Item -LiteralPath (Join-Path $script:ChatqQueueDir $f) -Destination $nvStash -Force } }
        $null = Remove-ChatqJob (Find-ChatqJob $j.id -Exact) 'test'
        return $j
    }
    # the go file of a job's chat: its fake CLI goes on
    function Write-NvSrGo([string]$Root, $Job) { [IO.File]::WriteAllText((Join-Path $Root "hold\$($Job.sessionId).go"), '', $utf8) }
    # the stream log of a job has a line: its run has begun
    function Test-NvSrLined([string]$Root, $Job) {
        $f = Join-Path $Root "data\logs\$($Job.id).jsonl"
        (Test-Path -LiteralPath $f) -and ((Read-NvShared $f).Length -gt 0)
    }
    # a case under chatqd at 1 and wide, on fixtures alike but for their name and N. -Wide: the other N
    # in place of 999, the default's no limit (board::NO_CAP), which config.json's `parallel` then names (its results are kept under wide all the same).
    # -Wave: the jobs (their places in $Jobs) going together once the first fill is done wide,
    # the rest waiting for a slot or for their chat; -Withhold: jobs whose go file never comes
    # (a deadline ends them); -Free: jobs whose go file is there before the run, wide too, so that
    # they do not wait for a wave (a deadline is every run's, and a wave's wait would eat it);
    # -Cancel: jobs cancelled once their run has a line (wide, once the wave is released: a cancel
    # before would end a run the overlap is to be proved with). Besides
    # Read-NvRun's, each run carries Overlap (state.json's runs as the wave was released),
    # Early (jobs outside the wave that had begun by then), Max (the most runs state.json
    # held in any sample) and, by job id, what the twin compares
    function Invoke-NvSerial([string]$Name, $Jobs, [int[]]$Wave, [int[]]$Withhold = @(), [int[]]$Cancel = @(), [int[]]$Free = @(), [hashtable]$Seams = @{}, [int]$Secs = 600, [int]$Wide = 999) {
        $out = [ordered]@{}
        $script:nvRuns = $false
        # a run to cancel is never let go: it holds after its first line until the cancel ends it, at 1 as wide
        $Withhold = @($Withhold) + @($Cancel)
        foreach ($n in 1, $Wide) {
            # at 1 the seam; wide, no seam ('config'): the key if the case gives one, else the default, no limit
            $cfg = $nvSrCfg
            if ($n -ne 999 -and $n -gt 1) { $cfg = [ordered]@{}; foreach ($k in $nvSrCfg.Keys) { $cfg[$k] = $nvSrCfg[$k] }; $cfg['parallel'] = $n }
            $r = New-NvFixture "$Name-n$n" $Jobs $cfg @{} (@{ parallel = $(if ($n -eq 1) { 1 } else { 'config' }) } + $Seams) @{} @{}
            Send-NvNow $r
            $null = New-Item -ItemType Directory -Path (Join-Path $r 'hold') -Force
            # at 1 every go file is there before the run, wide the free jobs'
            for ($i = 0; $i -lt $Jobs.Count; $i++) { if ($i -notin $Withhold -and ($n -eq 1 -or $i -in $Free)) { Write-NvSrGo $r $Jobs[$i] } }
            $script:nvSr = @{ Root = $r; N = $n; Jobs = $Jobs; Wave = $Wave; Withhold = $Withhold; Cancel = $Cancel; Released = $false; Cancelled = @{}; Overlap = $null; Early = @() }
            $during = {
                $c = $script:nvSr
                if ($c.N -ge 2 -and -not $c.Released -and -not @($c.Wave | Where-Object { -not (Test-NvSrLined $c.Root $c.Jobs[$_]) }).Count) {
                    # state.json caught mid-write reads as nothing: the next sample
                    $s = try { [IO.File]::ReadAllText((Join-Path $c.Root 'data\state.json')) | ConvertFrom-Json } catch { $null }
                    # a run has its first line a beat before state.json names it: wait for all of the wave
                    if ($s -and @($s.runs).Count -ge $c.Wave.Count) {
                        $c.Released = $true
                        $c.Overlap = @($s.runs).Count
                        $c.Early = @(for ($i = 0; $i -lt $c.Jobs.Count; $i++) { if ($i -notin $c.Wave -and (Test-NvSrLined $c.Root $c.Jobs[$i])) { $i } })
                        for ($i = 0; $i -lt $c.Jobs.Count; $i++) { if ($i -notin $c.Withhold) { Write-NvSrGo $c.Root $c.Jobs[$i] } }
                    }
                }
                foreach ($i in $c.Cancel) {
                    if (-not $c.Cancelled[$i] -and ($c.N -eq 1 -or $c.Released) -and (Test-NvSrLined $c.Root $c.Jobs[$i])) {
                        [IO.File]::WriteAllText((Join-Path $c.Root "data\queue\$($c.Jobs[$i].id).cancel"), '', $utf8)
                        $c.Cancelled[$i] = $true
                    }
                }
            }
            $p = Start-NvEngine $r 'native' @{ FAKE_HOLD = '{root}\hold' }
            $run = Read-NvRun $r (Wait-NvEngine $p $r $during $Secs)
            $max = 0
            foreach ($x in @($run.Sets)) { $k = @((($x -split '=', 2)[1] -split '\|', 2)[0] -split ',' | Where-Object { $_ }).Count; if ($k -gt $max) { $max = $k } }
            $run | Add-Member -NotePropertyName Overlap -NotePropertyValue $script:nvSr.Overlap
            $run | Add-Member -NotePropertyName Early -NotePropertyValue @($script:nvSr.Early)
            $run | Add-Member -NotePropertyName Max -NotePropertyValue $max
            # what the twin compares, by job: the stream log, the run-state file's phase, the alerts naming it
            $d = Join-Path $r 'data'
            $per = @{}
            $hook = @($run.Hook -split '\r?\n' | Where-Object { $_ })
            foreach ($j in $Jobs) {
                $jl = Join-Path $d "logs\$($j.id).jsonl"
                $rs = Join-Path $d "run-states\$($j.id).json"
                $per[[string]$j.id] = @{
                    Jsonl = $(if (Test-Path -LiteralPath $jl) { Get-NvMask (Read-NvShared $jl) $run.Pid $r } else { '' })
                    Phase = $(if (Test-Path -LiteralPath $rs) { [string]((Read-NvShared $rs) | ConvertFrom-Json).phase } else { '' })
                    Alerts = (@($hook | Where-Object { $_ -like "*|#$($j.seq)" } | Sort-Object) -join ',')
                }
            }
            $run | Add-Member -NotePropertyName Per -NotePropertyValue $per
            $run | Add-Member -NotePropertyName AlertLines -NotePropertyValue ((@($run.Logs['alerts.log'] -split "`n" | Where-Object { $_ } | Sort-Object)) -join "`n")
            $out[$(if ($n -eq 1) { 'n1' } else { 'wide' })] = $run
        }
        return $out
    }
    # what 1 and wide must agree on, and what each did on its own: the jobs' states in order, and the
    # wave's size, which state.json held as it was released wide (-1: no wave, nothing to prove of it)
    function Compare-NvSerial($T, $Jobs, [string[]]$States, [int]$Wave, [int]$Wide = 999) {
        $a = $T.n1
        $b = $T.wide
        $bad = @()
        if (-not $a.Exited -or -not $b.Exited) { $bad += "exited: at 1 $($a.Exited), wide $($b.Exited)" }
        for ($i = 0; $i -lt $Jobs.Count; $i++) {
            $id = [string]$Jobs[$i].id
            foreach ($e in 'n1', 'wide') { if ($T[$e].States["$id.json"] -cne $States[$i]) { $bad += "job $i at $e`: $($T[$e].States["$id.json"]), wanted $($States[$i])" } }
            if ($a.Jobs["$id.json"] -cne $b.Jobs["$id.json"]) { $bad += "job $i's file: at 1 $($a.Jobs["$id.json"]) / wide $($b.Jobs["$id.json"])" }
            if ($a.Per[$id].Jsonl -cne $b.Per[$id].Jsonl) { $bad += "job $i's .jsonl: at 1 '$($a.Per[$id].Jsonl)' / wide '$($b.Per[$id].Jsonl)'" }
            if (-not $a.Per[$id].Jsonl) { $bad += "job $i has no .jsonl" }
            if ($a.Per[$id].Alerts -cne $b.Per[$id].Alerts) { $bad += "job $i's alerts: at 1 '$($a.Per[$id].Alerts)' / wide '$($b.Per[$id].Alerts)'" }
            if (-not $a.Per[$id].Alerts) { $bad += "job $i has no alerts" }
            if ($a.Per[$id].Phase -cne $b.Per[$id].Phase -or $a.Per[$id].Phase -cne 'ended') { $bad += "job $i's run-state: at 1 '$($a.Per[$id].Phase)', wide '$($b.Per[$id].Phase)', wanted ended" }
        }
        if ($a.AlertLines -cne $b.AlertLines) { $bad += "alerts.log: at 1 '$($a.AlertLines -replace "`n", ' // ')' / wide '$($b.AlertLines -replace "`n", ' // ')'" }
        # 1 never holds two runs; wide holds the whole first wave at once, and not a job that waits for a slot or its chat
        if ($a.Max -gt 1) { $bad += "at 1, $($a.Max) runs in state.json at once" }
        if ($Wave -ge 0 -and $b.Overlap -ne $Wave) { $bad += "wide, $($b.Overlap) run(s) in state.json as the wave was released, wanted $Wave" }
        if ($Wave -ge 0 -and @($b.Early).Count) { $bad += "wide, job(s) $(@($b.Early) -join ',') had begun before their slot or chat was free" }
        foreach ($e in 'n1', 'wide') { if ($T[$e].State -notmatch 'runs=\[\]') { $bad += "$e`: state.json ends with runs: $($T[$e].State)" } }
        # state.json's slots is the N in force: 1 by the seam, the wide run's by the key or the default
        foreach ($e in 'n1', 'wide') {
            $want = if ($e -eq 'n1') { 1 } else { $Wide }
            $off = @($T[$e].Sets | Where-Object { ($_ -split '\|', 2)[1] -ne "$want" })
            if ($off.Count) { $bad += "$e`: state.json said slots other than $want while a run went: $($off -join ' ')" }
        }
        $bad
    }

    # four jobs on four chats, prompts and continues mixed, three of them in one folder
    $nvSrA = @((New-NvSrJob 'card redesign' 'serial twin: the card'), (New-NvSrJob 'log viewer' 'serial twin: the log viewer'),
        (New-NvSrJob 'Mobile only chat' 'serial twin: mobile'), (New-NvSrJob $idTong '' -Continue))
    $nvSrTa = Invoke-NvSerial 'serial-four' $nvSrA -Wave 0, 1, 2, 3
    $nvSrTaBad = @(Compare-NvSerial $nvSrTa $nvSrA 'done', 'done', 'done', 'done' 4)
    if ($nvSrA[3].kind -ne 'continue' -or $nvSrA[3].sessionId -ne $idTong) { $nvSrTaBad += "the continue is $($nvSrA[3].kind) of $($nvSrA[3].sessionId)" }
    Check 'the serial twin, four jobs on four chats (prompts and a continue, three in one folder): the same at 1 and with no limit - each job''s file, its .jsonl, alerts and run-state phase - and all four going at once with no limit' (-not $nvSrTaBad) ($nvSrTaBad -join ' || ')

    # two jobs on one chat plus one on another: with no limit the second job of the chat still waits for the first
    $nvSrB = @((New-NvSrJob 'card redesign' 'serial twin: the card, first'), (New-NvSrJob 'card redesign' 'serial twin: the card, second'), (New-NvSrJob 'Mobile only chat' 'serial twin: mobile'))
    $nvSrTb = Invoke-NvSerial 'serial-chat' $nvSrB -Wave 0, 2
    $nvSrTbBad = @(Compare-NvSerial $nvSrTb $nvSrB 'done', 'done', 'done' 2)
    Check 'the serial twin, two jobs on one chat and one on another: the same at 1 and with no limit, the chat''s second job not begun while its first runs' (-not $nvSrTbBad) ($nvSrTbBad -join ' || ')

    # a -First job: five jobs at 4 slots (`parallel` 4), the one put first is in the first wave and a job of queue order waits
    $nvSrC = @((New-NvSrJob 'card redesign' 'serial twin: the card'), (New-NvSrJob 'log viewer' 'serial twin: the log viewer'), (New-NvSrJob 'Mobile only chat' 'serial twin: mobile'),
        (New-NvSrJob 'Edge alpha tool' 'serial twin: edge alpha'), (New-NvSrJob 'Edge beta tool' 'serial twin: edge beta, first' @{ first = (Get-Date).ToUniversalTime().ToString('o') }))
    $nvSrTc = Invoke-NvSerial 'serial-first' $nvSrC -Wave 4, 0, 1, 2 -Wide 4
    $nvSrTcBad = @(Compare-NvSerial $nvSrTc $nvSrC 'done', 'done', 'done', 'done', 'done' 4 -Wide 4)
    Check 'the serial twin, a -First job among five under `parallel` 4: the same at 1 and at 4, the first job in the first four and the fourth in queue order waiting for a slot' (-not $nvSrTcBad) ($nvSrTcBad -join ' || ')

    # a Claude job and a Codex job
    $nvSrD = @((New-NvSrJob 'card redesign' 'serial twin: claude'), (New-NvSrJob 'Codex gitignore thread' 'serial twin: codex'))
    $nvSrTd = Invoke-NvSerial 'serial-codex' $nvSrD -Wave 0, 1
    $nvSrTdBad = @(Compare-NvSerial $nvSrTd $nvSrD 'done', 'done' 2)
    if ($nvSrD[1].provider -ne 'codex') { $nvSrTdBad += "the second job is $($nvSrD[1].provider)" }
    Check 'the serial twin, a Claude job and a Codex job: the same at 1 and with no limit, both going at once' (-not $nvSrTdBad) ($nvSrTdBad -join ' || ')

    # a cancel of one run: the other two go on and end as they would alone
    $nvSrE = @((New-NvSrJob 'card redesign' 'serial twin: the card'), (New-NvSrJob 'log viewer' 'serial twin: cancelled'), (New-NvSrJob 'Mobile only chat' 'serial twin: mobile'))
    $nvSrTe = Invoke-NvSerial 'serial-cancel' $nvSrE -Wave 0, 1, 2 -Cancel 1
    $nvSrTeBad = @(Compare-NvSerial $nvSrTe $nvSrE 'done', 'failed', 'done' 3)
    Check 'the serial twin, a cancel of one run of three: that job cancelled and the others done, alike at 1 and with no limit' (-not $nvSrTeBad) ($nvSrTeBad -join ' || ')

    # a deadline on one run (runTimeout 60 s): its go file never comes. The deadline is every run's, so
    # the others are not held for a wave: they end by themselves long before it, wide as at 1
    $nvSrF = @((New-NvSrJob 'card redesign' 'serial twin: the card'), (New-NvSrJob 'Mobile only chat' 'serial twin: mobile'), (New-NvSrJob 'log viewer' 'serial twin: the deadline'))
    $nvSrTf = Invoke-NvSerial 'serial-deadline' $nvSrF -Wave @() -Withhold 2 -Free 0, 1 -Seams @{ runTimeout = 60 }
    $nvSrTfBad = @(Compare-NvSerial $nvSrTf $nvSrF 'done', 'done', 'failed' -1)
    foreach ($e in 'n1', 'wide') { if ($nvSrTf[$e].Logs['watcher.log'] -notlike '*failed: timeout*') { $nvSrTfBad += "$e`: no run timed out: $($nvSrTf[$e].Logs['watcher.log'])" } }
    Check 'the serial twin, a deadline on one run of three: that job failed as timed out and the others done, alike at 1 and with no limit' (-not $nvSrTfBad) ($nvSrTfBad -join ' || ')

    # N from config.json: `parallel` 2 with three jobs on three chats, so the third waits for a slot
    $nvSrG = @((New-NvSrJob 'card redesign' 'serial twin: the card'), (New-NvSrJob 'log viewer' 'serial twin: the log viewer'), (New-NvSrJob 'Mobile only chat' 'serial twin: mobile'))
    $nvSrTg = Invoke-NvSerial 'serial-config-2' $nvSrG -Wave 0, 1 -Wide 2
    $nvSrTgBad = @(Compare-NvSerial $nvSrTg $nvSrG 'done', 'done', 'done' 2 -Wide 2)
    Check 'the serial twin, config.json parallel 2 over three chats: the same as at 1, two going at once, the third waiting for a slot, state.json saying slots 2' (-not $nvSrTgBad) ($nvSrTgBad -join ' || ')

    Check 'the serial twin toasts, pushes and starts nothing outside its captures' ($script:Toasts.Count -eq $nvSrToastsAt -and $script:Ntfys.Count -eq $nvSrNtfysAt) "toasts $nvSrToastsAt -> $($script:Toasts.Count), ntfy $nvSrNtfysAt -> $($script:Ntfys.Count)"
}
