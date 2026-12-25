# tests/vectors/overlay-request.ps1: the requests the chip's open writes, and
# the two reads that go with them, as the Rust open does them
# (native/overlay/collect/src/request.rs). The generator for
# native/vectors/overlay-request.json; the runner is
# native/overlay/collect/tests/request.rs.
#
# Kinds of input:
# - open: Write-ChatOpenRequest into data/open-request, with Save-ChatRequest's
#   carry of the earlier requests (before: id and age in seconds, the last one
#   the file's own)
# - watch: Write-ChatWatchRequest into the same file
# - runState: Read-ChatRunState of data/run-state; text is the file (null:
#   no file), bom the byte-order marks before it
# - runHosts: the hostPids Show-ChatFresh takes of a run state for a job,
#   its chip branch's own condition
# - runningJob: the first job Get-ChatqJobs lists that is running and is
#   this chat's, over the jobs in data/queue
#
# An answer for a request is the file, parsed: id masked to <id>, at to <at>,
# the earlier ones' at as the seconds before the clock, and under <order> the
# keys as the file has them; under <hostPidsText> the text the field is
# written as, which is how a one-pid list is told from a number. The clock is
# pinned and the zone UTC.

$script:NvOverlayRequestNow = '2026-10-15T05:00:00.000Z'

function New-NvOverlayRequestCase([string]$Name, [string]$Kind, $Fields) {
    $i = [ordered]@{ kind = $Kind }
    foreach ($k in $Fields.Keys) { $i[$k] = $Fields[$k] }
    [ordered]@{ name = $Name; input = $i }
}

function Use-NvOverlayRequestClock([scriptblock]$Do) {
    Use-NvTimeZone 'UTC' { Use-NvClock $script:NvOverlayRequestNow $Do }
}

# --- the fixture ---------------------------------------------------------------

function Set-NvOverlayRequestFiles($In, [string]$Dir) {
    if ((Get-NvHas $In 'before') -and $In.before) {
        $now = [DateTimeOffset]::Parse($script:NvOverlayRequestNow, $script:NvInv)
        $reqs = @(foreach ($b in @($In.before)) {
                [ordered]@{ id = [string]$b.id; kind = 'open'; sessionId = 's0'; cwd = 'C:\p'; title = 'old'
                    at = $now.AddSeconds(-[double]$b.agoSec).UtcDateTime.ToString('o', $script:NvInv)
                }
            })
        $top = [ordered]@{}
        foreach ($k in $reqs[$reqs.Count - 1].Keys) { $top[$k] = $reqs[$reqs.Count - 1][$k] }
        if ($reqs.Count -gt 1) { $top['earlier'] = [object[]]@($reqs[0..($reqs.Count - 2)]) }
        [IO.File]::WriteAllBytes((Join-Path $Dir 'open-request'), $script:NvUtf8.GetBytes((ConvertTo-NvJson $top -Compress)))
    }
    if ((Get-NvHas $In 'text') -and $null -ne $In.text) {
        $bytes = New-Object System.Collections.Generic.List[byte]
        $marks = 0
        if (Get-NvHas $In 'bom') { $marks = [int]$In.bom }
        for ($n = 0; $n -lt $marks; $n++) { $bytes.AddRange([byte[]](0xEF, 0xBB, 0xBF)) }
        $bytes.AddRange([byte[]]$script:NvUtf8.GetBytes([string]$In.text))
        [IO.File]::WriteAllBytes((Join-Path $Dir 'run-state'), $bytes.ToArray())
    }
    if ((Get-NvHas $In 'jobs') -and $In.jobs) {
        $null = New-Item -ItemType Directory -Path (Join-Path $Dir 'queue') -Force
        foreach ($j in @($In.jobs)) {
            $o = [ordered]@{ id = [string]$j.id; seq = [int]$j.seq; kind = $(if ((Get-NvHas $j 'kind')) { [string]$j.kind } else { 'prompt' })
                state = [string]$j.state; sessionId = [string]$j.sessionId; createdAt = [string]$j.createdAt
            }
            [IO.File]::WriteAllBytes((Join-Path $Dir "queue\$($j.id).json"), $script:NvUtf8.GetBytes((ConvertTo-NvJson $o -Compress)))
        }
    }
}

# --- the answer ----------------------------------------------------------------

function Get-NvOverlayRequestFile([string]$Dir) {
    $p = Join-Path $Dir 'open-request'
    if (-not (Test-Path -LiteralPath $p)) { return $null }
    $text = [IO.File]::ReadAllText($p)
    $o = Read-NvJson $text
    $now = [DateTimeOffset]::Parse($script:NvOverlayRequestNow, $script:NvInv)
    $guid = '^[0-9a-f]{8}-([0-9a-f]{4}-){3}[0-9a-f]{12}$'
    $stamp = '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{7}(Z|[+-]\d\d:\d\d)$'
    $keys = [ordered]@{}
    foreach ($k in $o.PSObject.Properties) {
        $v = $k.Value
        if ($k.Name -eq 'id') { $keys['id'] = $(if ([string]$v -match $guid) { '<id>' } else { $v }) }
        elseif ($k.Name -eq 'at') { $keys['at'] = $(if ([string]$v -match $stamp) { '<at>' } else { $v }) }
        elseif ($k.Name -eq 'hostPids') { $keys['hostPids'] = [object[]]@(foreach ($x in @($v)) { [int]$x }) }
        elseif ($k.Name -eq 'earlier') {
            $keys['earlier'] = [object[]]@(foreach ($e in @($v)) {
                    $m = [ordered]@{}
                    foreach ($q in $e.PSObject.Properties) { $m[$q.Name] = $(if ($q.Name -eq 'at') { [int](($now - [DateTimeOffset]::Parse([string]$q.Value, $script:NvInv)).TotalSeconds) } else { $q.Value }) }
                    $m
                })
        }
        else { $keys[$k.Name] = $v }
    }
    $keys['<order>'] = [object[]]@($o.PSObject.Properties | ForEach-Object { $_.Name })
    $keys['<hostPidsText>'] = $(if ($text -match '"hostPids":(\[[^\]]*\]|[^,}]*)') { $Matches[1] } else { $null })
    return $keys
}

Register-NvVector -Name 'overlay-request' -About 'The requests the chip''s open writes, as the Rust open does: Write-ChatOpenRequest and Write-ChatWatchRequest (src/chatrm.ps1) into data/open-request - the key order, home null when empty, busy null, hostPids a list with the zeros dropped, file only with a transcript, and Save-ChatRequest''s carry of the earlier ones - Read-ChatRunState, the hostPids Show-ChatFresh takes of a run state for a job, and the first running job of a chat in Get-ChatqJobs''s order' -Cases {
    $ko = U '\uD55C\uAE00'
    $mc = { param($n, $k, $f) New-NvOverlayRequestCase $n $k $f }
    $sid = 'aaaaaaaa-0000-4000-8000-000000000001'
    $file = 'C:\Users\a\.claude\projects\C--p-hc\' + $sid + '.jsonl'
    $open = { param($extra) $i = [ordered]@{ sid = $sid; cwd = 'C:\p\hc'; title = 'a chat'; home = 'C:\Users\a\.claude'; old = 'none'; hostPids = @(4100); file = $file }; foreach ($k in $extra.Keys) { $i[$k] = $extra[$k] }; $i }
    $watch = { param($extra) $i = [ordered]@{ sid = $sid; cwd = 'C:\p\hc'; title = 'a chat'; home = 'C:\Users\a\.claude'; jobId = 'job-1'; seq = 7; hostPids = @(4100) }; foreach ($k in $extra.Keys) { $i[$k] = $extra[$k] }; $i }

    # --- open ------------------------------------------------------------------
    & $mc 'open: a request with everything' 'open' (& $open @{})
    & $mc 'open: no home, no transcript, no pids' 'open' (& $open @{ home = ''; file = $null; hostPids = @() })
    & $mc 'open: the zeros of the pids are dropped' 'open' (& $open @{ hostPids = @(0, 4100, 0) })
    & $mc 'open: a list of one pid is still a list' 'open' (& $open @{ hostPids = @(4100) })
    & $mc 'open: two pids' 'open' (& $open @{ hostPids = @(4100, 4200) })
    & $mc 'open: only zeros is an empty list' 'open' (& $open @{ hostPids = @(0) })
    & $mc 'open: the old process held' 'open' (& $open @{ old = 'held' })
    & $mc 'open: the old process live' 'open' (& $open @{ old = 'live' })
    & $mc 'open: a title with a quote, a backslash and Korean' 'open' (& $open @{ title = ("it's a \ 'chat' " + $ko + ' "q"'); cwd = ('C:\p\' + $ko) })
    & $mc 'open: an earlier request in the file is carried' 'open' (& $open @{ before = @([ordered]@{ id = 'e0'; agoSec = 20 }) })
    & $mc 'open: an earlier one older than 60 s is dropped, one under it kept' 'open' (& $open @{ before = @([ordered]@{ id = 'e0'; agoSec = 90 }, [ordered]@{ id = 'e1'; agoSec = 30 }, [ordered]@{ id = 'e2'; agoSec = 10 }) })

    # --- watch -----------------------------------------------------------------
    & $mc 'watch: a request with everything' 'watch' (& $watch @{})
    & $mc 'watch: no home, no pids' 'watch' (& $watch @{ home = ''; hostPids = @() })
    & $mc 'watch: zeros dropped, a list of one' 'watch' (& $watch @{ hostPids = @(0, 4100) })
    & $mc 'watch: the job''s seq as text' 'watch' (& $watch @{ seq = '12' })
    & $mc 'watch: no seq' 'watch' (& $watch @{ seq = $null })
    & $mc 'watch: a title in Korean' 'watch' (& $watch @{ title = $ko })
    & $mc 'watch: an earlier open request is carried' 'watch' (& $watch @{ before = @([ordered]@{ id = 'e0'; agoSec = 25 }) })

    # --- runState --------------------------------------------------------------
    $rsText = '{"jobId":"job-1","phase":"handover","hostPids":[4100,4200],"title":"a chat"}'
    & $mc 'runState: no file' 'runState' ([ordered]@{ text = $null })
    & $mc 'runState: an object' 'runState' ([ordered]@{ text = $rsText })
    & $mc 'runState: a byte-order mark' 'runState' ([ordered]@{ text = $rsText; bom = 1 })
    & $mc 'runState: two byte-order marks' 'runState' ([ordered]@{ text = $rsText; bom = 2 })
    & $mc 'runState: broken JSON' 'runState' ([ordered]@{ text = '{"jobId":"job-1","phase":' })
    & $mc 'runState: an empty file' 'runState' ([ordered]@{ text = '' })
    & $mc 'runState: white space only' 'runState' ([ordered]@{ text = "  `r`n" })
    & $mc 'runState: the job id in another case' 'runState' ([ordered]@{ text = '{"jobId":"JOB-1","phase":"done","hostPids":[]}' })
    & $mc 'runState: Korean text' 'runState' ([ordered]@{ text = ('{"jobId":"job-1","phase":"running","title":"' + $ko + '"}') })
    & $mc 'runState: a list of one object' 'runState' ([ordered]@{ text = ('[' + $rsText + ']') })
    & $mc 'runState: an empty list' 'runState' ([ordered]@{ text = '[]' })

    # --- runHosts --------------------------------------------------------------
    $rs = { param($extra) $i = [ordered]@{ jobId = 'job-1'; phase = 'handover'; hostPids = @(4100, 4200) }; foreach ($k in $extra.Keys) { $i[$k] = $extra[$k] }; $i }
    $rh = { param($state, $job) [ordered]@{ rs = $state; jobId = $job } }
    & $mc 'runHosts: no run state' 'runHosts' (& $rh $null 'job-1')
    & $mc 'runHosts: handover of the job' 'runHosts' (& $rh (& $rs @{}) 'job-1')
    & $mc 'runHosts: running of the job' 'runHosts' (& $rh (& $rs @{ phase = 'running' }) 'job-1')
    & $mc 'runHosts: the phase in capitals' 'runHosts' (& $rh (& $rs @{ phase = 'RUNNING' }) 'job-1')
    & $mc 'runHosts: the job id in another case' 'runHosts' (& $rh (& $rs @{ jobId = 'JOB-1' }) 'job-1')
    & $mc 'runHosts: ended' 'runHosts' (& $rh (& $rs @{ phase = 'ended' }) 'job-1')
    & $mc 'runHosts: done' 'runHosts' (& $rh (& $rs @{ phase = 'done' }) 'job-1')
    & $mc 'runHosts: another job' 'runHosts' (& $rh (& $rs @{ jobId = 'job-2' }) 'job-1')
    & $mc 'runHosts: no phase' 'runHosts' (& $rh ([ordered]@{ jobId = 'job-1'; hostPids = @(4100) }) 'job-1')
    & $mc 'runHosts: the zeros dropped' 'runHosts' (& $rh (& $rs @{ hostPids = @(0, 4100, 0, 4200) }) 'job-1')
    & $mc 'runHosts: no pids' 'runHosts' (& $rh (& $rs @{ hostPids = @() }) 'job-1')
    & $mc 'runHosts: no hostPids field' 'runHosts' (& $rh ([ordered]@{ jobId = 'job-1'; phase = 'running' }) 'job-1')
    & $mc 'runHosts: hostPids null' 'runHosts' (& $rh (& $rs @{ hostPids = $null }) 'job-1')
    & $mc 'runHosts: one pid not in a list' 'runHosts' (& $rh (& $rs @{ hostPids = 4100 }) 'job-1')
    & $mc 'runHosts: a pid as text' 'runHosts' (& $rh (& $rs @{ hostPids = @('4100', 4200) }) 'job-1')
    & $mc 'runHosts: the fields in other case' 'runHosts' (& $rh ([ordered]@{ JobId = 'job-1'; Phase = 'Running'; HostPids = @(4100) }) 'job-1')

    # --- runningJob ------------------------------------------------------------
    $jb = { param($id, $seq, $state, $s, $at, $kind) $j = [ordered]@{ id = $id; seq = $seq; state = $state; sessionId = $s; createdAt = $at }; if ($kind) { $j['kind'] = $kind }; $j }
    $t1 = '2026-10-15T01:00:00Z'
    $t2 = '2026-10-15T02:00:00Z'
    $rj = { param($want, $jobs) [ordered]@{ sid = $want; jobs = @($jobs) } }
    & $mc 'runningJob: no queue folder' 'runningJob' (& $rj $sid @())
    & $mc 'runningJob: one running job of the chat' 'runningJob' (& $rj $sid @((& $jb 'j-a' 1 'running' $sid $t1 $null)))
    & $mc 'runningJob: queued only' 'runningJob' (& $rj $sid @((& $jb 'j-a' 1 'queued' $sid $t1 $null), (& $jb 'j-b' 2 'done' $sid $t1 $null)))
    & $mc 'runningJob: a running job of another chat' 'runningJob' (& $rj $sid @((& $jb 'j-a' 1 'running' 'bbbbbbbb-0000-4000-8000-000000000002' $t1 $null)))
    & $mc 'runningJob: two running, the older created first' 'runningJob' (& $rj $sid @((& $jb 'j-a' 1 'running' $sid $t2 $null), (& $jb 'j-b' 2 'running' $sid $t1 $null)))
    & $mc 'runningJob: two running made together, by seq' 'runningJob' (& $rj $sid @((& $jb 'j-a' 5 'running' $sid $t1 $null), (& $jb 'j-b' 3 'running' $sid $t1 $null)))
    & $mc 'runningJob: a running continue goes ahead of a prompt' 'runningJob' (& $rj $sid @((& $jb 'j-a' 1 'running' $sid $t1 $null), (& $jb 'j-b' 2 'running' $sid $t2 'continue')))
    & $mc 'runningJob: the state Running' 'runningJob' (& $rj $sid @((& $jb 'j-a' 1 'Running' $sid $t1 $null)))
    & $mc 'runningJob: the chat in capitals' 'runningJob' (& $rj $sid.ToUpperInvariant() @((& $jb 'j-a' 1 'running' $sid $t1 $null)))
    & $mc 'runningJob: the job''s chat in capitals' 'runningJob' (& $rj $sid @((& $jb 'j-a' 1 'running' $sid.ToUpperInvariant() $t1 $null)))
    & $mc 'runningJob: others running, the chat''s found among them' 'runningJob' (& $rj $sid @((& $jb 'j-a' 1 'running' 'bbbbbbbb-0000-4000-8000-000000000002' $t1 $null), (& $jb 'j-b' 2 'queued' $sid $t1 $null), (& $jb 'j-c' 3 'running' $sid $t2 $null)))
} -Expect {
    param($In, $Name)
    $kind = [string]$In.kind
    $dir = Enter-NvData $Name
    Set-NvOverlayRequestFiles $In $dir
    $pidsOf = { param($x) [int[]]@(foreach ($p in @($x)) { [int]$p }) }
    switch ($kind) {
        'open' {
            Use-NvOverlayRequestClock {
                $a = @{ SessionId = [string]$In.sid; Cwd = [string]$In.cwd; Title = [string]$In.title; ConfigHome = [string]$In.home
                    OldProcess = [string]$In.old; HostPids = (& $pidsOf $In.hostPids)
                }
                if ($In.file) { $a['Transcript'] = [string]$In.file }
                Write-ChatOpenRequest @a
                Get-NvOverlayRequestFile $dir
            }
        }
        'watch' {
            Use-NvOverlayRequestClock {
                Write-ChatWatchRequest -SessionId ([string]$In.sid) -Cwd ([string]$In.cwd) -Title ([string]$In.title) -ConfigHome ([string]$In.home) `
                    -JobId ([string]$In.jobId) -Seq $In.seq -HostPids (& $pidsOf $In.hostPids)
                Get-NvOverlayRequestFile $dir
            }
        }
        'runState' {
            $r = Read-ChatRunState -Path $script:ChatRunStatePath
            # an empty list reads as no output at all, which is not a value to write
            if ($null -eq $r) { return [ordered]@{ found = $false; state = $null } }
            return [ordered]@{ found = $true; state = $r }
        }
        'runHosts' {
            $rs = $In.rs
            $hp = [int[]]@()
            if ($rs -and [string](Get-ChatField $rs 'jobId') -eq [string]$In.jobId -and [string](Get-ChatField $rs 'phase') -in 'handover', 'running') {
                $hp = [int[]]@(@(Get-ChatField $rs 'hostPids') | Where-Object { $_ })
            }
            return , [object[]]@(foreach ($p in $hp) { [int]$p })
        }
        'runningJob' {
            $want = [string]$In.sid
            $job = @(Get-ChatqJobs | Where-Object { $_.state -eq 'running' -and [string]$_.sessionId -eq $want }) | Select-Object -First 1
            if ($job) { return [ordered]@{ found = $true; id = [string]$job.id; seq = [int]$job.seq } }
            return [ordered]@{ found = $false; id = $null; seq = $null }
        }
    }
}
