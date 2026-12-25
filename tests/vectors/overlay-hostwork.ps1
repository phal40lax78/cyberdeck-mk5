# tests/vectors/overlay-hostwork.ps1: native/vectors/overlay-hostwork.json,
# the overlay's own host-work notes: Update-ChatHostWorkNotes
# (src/host-work.ps1) over scripted passes, in a data/ of the case's own
# (Enter-NvData), as native/overlay/collect/src/hostwork.rs ports it. Read
# by native/overlay/collect/tests/hostwork.rs.
#
# input.procs is the process table (Get-ChatProcessTable through its seam),
# a pass's procs replacing it ('none' for a listing that failed); texts
# each chat's transcript, made in the case's data/ with that many bytes;
# pre the files in data/host-work before the first pass, mtimeSec their
# write time in seconds after the base (else now). A pass at atSec gives
# the live entries, alive the host pids Test-ChatHostAlive answers for
# (through $script:ChatHostAliveSeam, kept to the next pass that names
# them), bg each chat's workflows, agents and shells, jobs, print the print-mode
# entries (-Alive), and touch files written over before it. Each pass's
# answer is data/host-work's files by name, each note parsed, a chat's
# file as its name alone.

$script:OverlayHostWorkBase = '2026-03-01T00:00:00Z'

function Invoke-NvOverlayHostWork($In, [string]$Name) {
    $data = Enter-NvData $Name
    $dir = $script:ChatHostWorkDir
    $null = New-Item -ItemType Directory -Path $dir -Force
    $base = [DateTimeOffset]::Parse($script:OverlayHostWorkBase, $script:NvInv)
    $wasT = $script:ChatProcessTableSeam
    $wasA = $script:ChatHostAliveSeam
    try {
        $script:OverlayHostWorkProcs = $null
        $toProcs = {
            param($l)
            if ($l -is [string]) { return $null }
            return @(foreach ($x in @($l)) {
                    if ($null -eq $x) { continue }
                    # local, as ChatProcTable's DateTime.FromFileTime gives it
                    $start = if ($x.start) { [datetime]::Parse([string]$x.start, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime() } else { $null }
                    [pscustomobject]@{ ProcessId = [int]$x.pid; ParentProcessId = [int]$x.parent; Name = [string]$x.name; CreationDate = $start }
                })
        }
        $script:OverlayHostWorkProcs = & $toProcs $In.procs
        $script:ChatProcessTableSeam = { if ($null -eq $script:OverlayHostWorkProcs) { return $null }; return @($script:OverlayHostWorkProcs) }
        $script:OverlayHostWorkAlive = @()
        $script:ChatHostAliveSeam = { param($HostPid, $HostStart) return ($script:OverlayHostWorkAlive -contains [int]$HostPid) }
        $write = {
            param($w)
            $p = Join-Path $dir ([string]$w.name)
            $t = if (Get-NvHas $w 'note') { $w.note | ConvertTo-Json -Depth 6 } else { [string]$w.text }
            $before = if (Test-Path -LiteralPath $p) { [IO.File]::GetLastWriteTimeUtc($p) } else { $null }
            [IO.File]::WriteAllText($p, $t, $script:NvUtf8)
            if (Get-NvHas $w 'mtimeSec') { [IO.File]::SetLastWriteTimeUtc($p, $base.AddSeconds([double]$w.mtimeSec).UtcDateTime) }
            elseif ($null -ne $before -and [IO.File]::GetLastWriteTimeUtc($p) -le $before) {
                # a rewrite inside one file-time tick (~16 ms on Windows) keeps
                # the old write time, which the overlay's stamp check cannot
                # tell from no rewrite: make the tick differ, as the Rust
                # harness's write does
                [IO.File]::SetLastWriteTimeUtc($p, $before.AddSeconds(1))
            }
        }
        foreach ($w in @($In.pre)) { if ($w) { & $write $w } }
        $ctx = @{ Chains = @{}; Text = @{} }
        foreach ($pr in @($In.texts.PSObject.Properties)) {
            $tp = Join-Path $data "$($pr.Name).jsonl"
            [IO.File]::WriteAllText($tp, ('x' * [int]$pr.Value))
            $ctx.Text[$pr.Name] = @{ Path = $tp }
        }
        $entry = {
            param($e)
            [pscustomobject]@{ SessionId = [string]$e.sessionId; Pid = [int]$e.pid; ProcStart = $e.procStart; StartedAt = $e.startedAt
                Status = [string]$e.status; Cwd = [string]$e.cwd; Entrypoint = [string]$e.entrypoint; Kind = [string]$e.kind }
        }
        $out = [System.Collections.Generic.List[object]]::new()
        foreach ($p in @($In.passes)) {
            if (Get-NvHas $p 'procs') { $script:OverlayHostWorkProcs = & $toProcs $p.procs }
            if (Get-NvHas $p 'alive') { $script:OverlayHostWorkAlive = @(foreach ($x in @($p.alive)) { if ($null -ne $x) { [int]$x } }) }
            foreach ($w in @($p.touch)) { if ($w) { & $write $w } }
            $live = @(foreach ($e in @($p.live)) { if ($e) { & $entry $e } })
            $alive = @(foreach ($e in @($p.print)) { if ($e) { & $entry $e } })
            $bg = @{}
            if ($p.bg) { foreach ($pr in @($p.bg.PSObject.Properties)) { $bg[$pr.Name] = [pscustomobject]@{ Workflows = [int]$pr.Value.workflows; Agents = [int]$pr.Value.agents; Shells = [int](Get-ChatField $pr.Value 'shells') } } }
            $jobs = @(foreach ($j in @($p.jobs)) { if ($j) { [pscustomobject]@{ state = [string]$j.state; sessionId = [string]$j.sessionId } } })
            $now = $base.AddSeconds([double]$p.atSec).LocalDateTime
            Update-ChatHostWorkNotes $ctx $live $alive $bg $jobs $now
            $files = @(Get-ChildItem -LiteralPath $dir -File | Sort-Object { $_.Name } -Culture '' | ForEach-Object {
                    $n = $null
                    if ($_.Extension -eq '.json') {
                        # a file that is no JSON is null
                        $n = try { Read-NvJson ([IO.File]::ReadAllText($_.FullName)) } catch { $null }
                        foreach ($c in @($n.chats)) { if ($c -and $c.file) { $c.file = Split-Path -Leaf ([string]$c.file) } }
                    }
                    [ordered]@{ name = $_.Name; note = $n }
                })
            $out.Add([ordered]@{ files = $files })
        }
        return , $out.ToArray()
    }
    finally {
        $script:ChatProcessTableSeam = $wasT
        $script:ChatHostAliveSeam = $wasA
    }
}

Register-NvVector -Name 'overlay-hostwork' -About "Update-ChatHostWorkNotes (src/host-work.ps1) over scripted passes: each pass's data/host-work notes; times are seconds after $($script:OverlayHostWorkBase), in Korea Standard Time" -Cases {
    $ms = [DateTimeOffset]::Parse($script:OverlayHostWorkBase, $script:NvInv).ToUnixTimeMilliseconds()
    $tP = { param($id, $par, $name, $start = $null) [ordered]@{ pid = $id; parent = $par; name = $name; start = $start } }
    $tree = @(
        (& $tP 10 100 'claude.exe'), (& $tP 11 100 'claude.exe'), (& $tP 12 100 'claude.exe'), (& $tP 13 100 'claude.exe'),
        (& $tP 100 101 'Code.exe' '2026-02-28T20:00:00Z'), (& $tP 101 4 'Code.exe' '2026-02-28T19:00:00Z'), (& $tP 4 0 'explorer.exe'),
        (& $tP 20 200 'claude.exe'), (& $tP 200 4 'Code - Insiders.exe' '2026-02-28T21:00:00Z'),
        (& $tP 30 300 'claude.exe'), (& $tP 300 4 'pwsh.exe' '2026-02-28T21:00:00Z'),
        (& $tP 40 400 'claude.exe'), (& $tP 400 4 'code.exe'),
        (& $tP 50 500 'claude.exe'), (& $tP 500 4 'Code.exe' '2026-02-28T22:00:00Z'))
    # a chat: its sid, pid, status, and how many minutes before the base it started
    $E = { param($sid, $procId, $st, $min = 60, $ep = 'claude-vscode', $kind = 'interactive')
        [ordered]@{ sessionId = $sid; pid = $procId; procStart = 1; startedAt = ($ms - $min * 60000); status = $st; cwd = "D:\w\$sid"; entrypoint = $ep; kind = $kind } }
    $texts = [ordered]@{ aaa = 10; BBB = 20; ccc = 30; ddd = 40; eee = 50; ggg = 70 }
    # the extra keys sorted: a hashtable's order is each edition's own
    $P = { param($at, $live, $more = @{}) $o = [ordered]@{ atSec = $at; live = @($live) }; foreach ($k in @($more.Keys | Sort-Object)) { $o[$k] = $more[$k] }; $o }
    $C = { param($name, $passes, $more = @{}) $i = [ordered]@{ procs = $tree; texts = $texts; pre = @(); passes = @($passes) }; foreach ($k in @($more.Keys | Sort-Object)) { $i[$k] = $more[$k] }; [ordered]@{ name = $name; input = $i } }
    $all = @(100, 200, 400, 500)
    $hs100 = '2026-02-28T20:00:00.0000000Z'
    $chat = { param($sid, $why = 'turn') [ordered]@{ sessionId = $sid; cwd = "D:\w\$sid"; file = "x\$sid.jsonl"; why = $why; size = 1; since = $null } }

    & $C 'a turn, then a prompt, then idle: the note kept 30 s, then removed while its host runs' @(
        (& $P 0 @((& $E 'aaa' 10 'busy')) @{ alive = $all }),
        (& $P 5 @((& $E 'aaa' 10 'waiting'))),
        (& $P 10 @((& $E 'aaa' 10 'idle'))),
        (& $P 35 @((& $E 'aaa' 10 'idle'))),
        (& $P 36 @((& $E 'aaa' 10 'idle'))))
    & $C 'the host gone: no write, and its note left for the cut-off look' @(
        (& $P 0 @((& $E 'aaa' 10 'busy')) @{ alive = $all }),
        (& $P 5 @((& $E 'aaa' 10 'busy'), (& $E 'BBB' 11 'busy')) @{ alive = @(200) }),
        (& $P 6 @((& $E 'aaa' 10 'idle'))),
        (& $P 40 @()),
        (& $P 41 @() @{ alive = $all }))
    & $C 'background is work; a running job or a print run into the chat is not; nothing out is none' @(
        (& $P 0 @((& $E 'aaa' 10 'idle'), (& $E 'BBB' 11 'idle'), (& $E 'ccc' 12 'idle'), (& $E 'ddd' 13 'idle')) @{ alive = $all
                bg = [ordered]@{ aaa = @{ workflows = 1; agents = 0 }; BBB = @{ workflows = 0; agents = 2 }; ccc = @{ workflows = 0; agents = 1 }; ddd = @{ workflows = 0; agents = 0 } }
                jobs = @([ordered]@{ state = 'running'; sessionId = 'BBB' }, [ordered]@{ state = 'queued'; sessionId = 'aaa' })
                print = @((& $E 'ccc' 99 'busy' 1 'cli' 'print'))
            }),
        (& $P 1 @((& $E 'aaa' 10 'idle'), (& $E 'BBB' 11 'idle'), (& $E 'ccc' 12 'idle')) @{
                bg = [ordered]@{ ccc = @{ workflows = 0; agents = 1 } }
                print = @((& $E 'ccc' 99 'busy' 1 'sdk-ts' 'interactive'))
            }),
        (& $P 2 @((& $E 'aaa' 10 'idle'), (& $E 'BBB' 11 'idle'), (& $E 'ccc' 12 'idle')) @{
                bg = [ordered]@{ ccc = @{ workflows = 0; agents = 1 } }
                print = @((& $E 'ccc' 99 'busy' 1 'cli' ''))
            }))
    & $C 'a background command still running is noted, with how many; written again as the count changes; gone 30 s after the last' @(
        (& $P 0 @((& $E 'aaa' 10 'idle'), (& $E 'BBB' 11 'idle'), (& $E 'ccc' 12 'busy')) @{ alive = $all
                bg = [ordered]@{ aaa = @{ workflows = 0; agents = 0; shells = 2 }; BBB = @{ workflows = 1; agents = 0; shells = 1 }; ccc = @{ workflows = 0; agents = 0; shells = 1 } }
            }),
        (& $P 5 @((& $E 'aaa' 10 'idle')) @{ bg = [ordered]@{ aaa = @{ workflows = 0; agents = 0; shells = 1 } } }),
        (& $P 6 @((& $E 'aaa' 10 'idle')) @{ bg = [ordered]@{ aaa = @{ workflows = 0; agents = 0; shells = 1 } }
                jobs = @([ordered]@{ state = 'running'; sessionId = 'aaa' })
            }),
        (& $P 35 @((& $E 'aaa' 10 'idle'))),
        (& $P 36 @((& $E 'aaa' 10 'idle'))))
    & $C 'an adopted note''s shell chat is held for the grace, its count kept' @(
        (& $P 0 @((& $E 'BBB' 11 'busy')) @{ alive = @(100) }),
        (& $P 31 @((& $E 'BBB' 11 'busy')))) @{ pre = @(
            [ordered]@{ name = '100.json'; note = [ordered]@{ v = 1; hostPid = 100; hostStart = $hs100; at = '2026-02-28T23:59:50.0000000Z'
                    chats = @([ordered]@{ sessionId = 'aaa'; cwd = 'D:\w\aaa'; file = 'x\aaa.jsonl'; why = 'shell'; size = 1; since = $null; shells = 3 }); by = 'overlay' } })
    }
    & $C 'the extension''s note stands 60 s from its at; one of an earlier process of the pid is left' @(
        (& $P 0 @((& $E 'aaa' 10 'busy'), (& $E 'eee' 20 'busy')) @{ alive = $all }),
        (& $P 29 @((& $E 'aaa' 10 'busy'), (& $E 'eee' 20 'busy'))),
        (& $P 30 @((& $E 'aaa' 10 'busy'), (& $E 'eee' 20 'busy'))),
        (& $P 31 @((& $E 'aaa' 10 'busy'), (& $E 'eee' 20 'busy')))) @{ pre = @(
            [ordered]@{ name = '100.json'; note = [ordered]@{ v = 1; hostPid = 100; hostStart = $hs100; at = '2026-02-28T23:59:30.0000000Z'; chats = @((& $chat 'zzz')) } },
            [ordered]@{ name = '200.json'; note = [ordered]@{ v = 1; hostPid = 200; hostStart = '2026-02-28T10:00:00.0000000Z'; at = '2026-02-28T10:00:00.0000000Z'; chats = @((& $chat 'yyy')) } })
    }
    & $C 'the overlay''s notes from before: one whose host runs taken over - written anew, or removed with nothing at work; a dead host''s and the extension''s left' @(
        (& $P 0 @((& $E 'aaa' 10 'busy')) @{ alive = @(100, 400, 500) }),
        (& $P 1 @((& $E 'aaa' 10 'busy'))),
        (& $P 2 @()),
        (& $P 32 @())) @{ pre = @(
            [ordered]@{ name = '100.json'; note = [ordered]@{ v = 1; hostPid = 100; hostStart = $hs100; at = '2026-02-28T23:00:00.0000000Z'; chats = @((& $chat 'aaa')); by = 'overlay' } },
            [ordered]@{ name = '500.json'; note = [ordered]@{ v = 1; hostPid = 500; hostStart = '2026-02-28T22:00:00.0000000Z'; at = '2026-02-28T23:00:00.0000000Z'; chats = @((& $chat 'ggg')); by = 'OVERLAY' } },
            [ordered]@{ name = '200.json'; note = [ordered]@{ v = 1; hostPid = 200; hostStart = $null; at = '2026-02-28T23:00:00.0000000Z'; chats = @((& $chat 'eee')); by = 'overlay' } },
            [ordered]@{ name = '400.json'; note = [ordered]@{ v = 1; hostPid = 400; hostStart = $null; at = '2026-02-28T23:00:00.0000000Z'; chats = @((& $chat 'fff')) } },
            [ordered]@{ name = 'x1.json'; note = [ordered]@{ v = 1; by = 'overlay' } })
    }
    & $C 'an adopted note is held as seen for the 30 s grace, its chat in no pass (a cold scan): kept at 0, 29 and 30 s, removed after; a chat seen again in time keeps it' @(
        (& $P 0 @() @{ alive = @(100, 500) }),
        (& $P 29 @()),
        (& $P 30 @((& $E 'ggg' 50 'idle') ) @{ bg = [ordered]@{ ggg = @{ workflows = 0; agents = 1 } } }),
        (& $P 31 @()),
        (& $P 59 @()),
        (& $P 61 @())) @{ pre = @(
            [ordered]@{ name = '100.json'; note = [ordered]@{ v = 1; hostPid = 100; hostStart = $hs100; at = '2026-02-28T23:59:50.0000000Z'; chats = @((& $chat 'aaa' 'background')); by = 'overlay' } },
            [ordered]@{ name = '500.json'; note = [ordered]@{ v = 1; hostPid = 500; hostStart = '2026-02-28T22:00:00.0000000Z'; at = '2026-02-28T23:59:50.0000000Z'; chats = @((& $chat 'ggg' 'background')); by = 'overlay' } })
    }
    & $C 'written again every 10 minutes, and at once when its file was written over' @(
        (& $P 0 @((& $E 'aaa' 10 'busy')) @{ alive = $all }),
        (& $P 300 @((& $E 'aaa' 10 'busy'))),
        (& $P 599 @((& $E 'aaa' 10 'busy'))),
        (& $P 600 @((& $E 'aaa' 10 'busy'))),
        (& $P 601 @((& $E 'aaa' 10 'busy')) @{ touch = @([ordered]@{ name = '100.json'; note = [ordered]@{ v = 1; hostPid = 100; hostStart = $hs100; at = 'x'; chats = @(); by = 'overlay' } }) }),
        (& $P 602 @((& $E 'aaa' 10 'busy'))))
    & $C 'notes past 12 hours by their write time pruned at a write, any name; other files kept' @(
        (& $P 0 @() @{ alive = $all }),
        (& $P 1 @((& $E 'aaa' 10 'busy')))) @{ pre = @(
            [ordered]@{ name = '900.json'; text = '{}'; mtimeSec = -46860 },
            [ordered]@{ name = '901.json'; text = '{}'; mtimeSec = -39600 },
            [ordered]@{ name = 'old.json'; text = 'not json'; mtimeSec = -46860 },
            [ordered]@{ name = 'old.txt'; text = 'x'; mtimeSec = -46860 })
    }
    & $C 'no note: no transcript, a cli chat, no Code above it, a listing that failed (asked again)' @(
        (& $P 0 @((& $E 'fff' 11 'busy'), (& $E 'BBB' 12 'busy' 60 'cli'), (& $E 'ccc' 30 'busy'), (& $E 'aaa' 10 'busy')) @{ alive = $all; procs = 'none' }),
        (& $P 1 @((& $E 'fff' 11 'busy'), (& $E 'BBB' 12 'busy' 60 'cli'), (& $E 'ccc' 30 'busy'), (& $E 'aaa' 10 'busy')) @{ procs = $tree }),
        (& $P 2 @((& $E 'ccc' 30 'busy'), (& $E '' 13 'busy'))))
    & $C 'two chats of one window sorted case-blind; one chat in two processes the busier, since its oldest start; two windows' @(
        (& $P 0 @((& $E 'BBB' 11 'waiting' 30), (& $E 'aaa' 10 'idle' 90), (& $E 'aaa' 12 'busy' 20), (& $E 'eee' 20 'waiting' 5)) @{ alive = $all }),
        (& $P 1 @((& $E 'BBB' 11 'busy' 30), (& $E 'aaa' 10 'idle' 90), (& $E 'aaa' 12 'BUSY' 20), (& $E 'eee' 20 'waiting' 5))),
        (& $P 2 @((& $E 'BBB' 11 'busy' 30), (& $E 'aaa' 10 'waiting' 90), (& $E 'aaa' 12 'idle' 20))))
    & $C 'a Code with no start: no hostStart' @(
        (& $P 0 @((& $E 'ggg' 40 'busy')) @{ alive = $all }),
        (& $P 31 @()))
} -Expect {
    param($In, $Name)
    Use-NvTimeZone 'Korea Standard Time' { $script:OverlayHostWorkOut = Invoke-NvOverlayHostWork $In $Name }
    $r = $script:OverlayHostWorkOut
    $script:OverlayHostWorkOut = $null
    return , @($r)
}
