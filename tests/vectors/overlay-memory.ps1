# tests/vectors/overlay-memory.ps1: native/vectors/overlay-memory.json,
# Windows' memory running short, a program growing fast and the overlay's
# own restart fuse, as the Rust collector ports them (native/overlay/collect:
# memory.rs, leaks.rs, restart.rs). Windows' processes come through
# $script:ChatMemoryProcsSeam, so Get-ChatMemorySums' own loop runs. Four
# kinds of case:
# - memory: Update-ChatOverlayMemory over scripted looks, the commit
#   figures through $script:ChatMemorySeam; each look's answer, the lines
#   it logged, the tray's news it left, MemSaid and how often it walked;
# - leaks: Update-ChatOverlayLeaks the same way (a 'sums' look asks only
#   Get-ChatOverlayProcessSums, as memory's top programs would); each
#   look's growing programs, the samples' ages, the news, the lines, the
#   walks and what it threw;
# - restart: Update-ChatOverlayRestartDue over calls; Settled and
#   MemRestart after each;
# - reduce: Get-ChatMemorySums over one listing, by name and then pid.
# A process's bytes are given in GB, times 1GB on both sides; a commit's
# limit and free too.

$script:OverlayMemoryBase = '2026-03-01T00:00:00Z'

function Get-NvOverlayMemoryBase($In) {
    $b = if (Get-NvHas $In 'base') { [string]$In.base } else { $script:OverlayMemoryBase }
    return [DateTimeOffset]::Parse($b, $script:NvInv)
}

function Get-NvOverlayMemoryAt($Base, $Sec) {
    # the local time $Sec after the instant $Base: across a DST change the
    # wall clock jumps, as a pass's Get-Date does
    return $Base.AddMilliseconds([Math]::Round([double]$Sec * 1000)).LocalDateTime
}

function Get-NvOverlayMemorySorted($Items) {
    # ordinal order, as the Rust runner sorts
    $a = [string[]]@(@($Items) | Where-Object { $null -ne $_ })
    [Array]::Sort($a, [StringComparer]::Ordinal)
    return , $a
}

function New-NvOverlayMemoryProc($X) {
    # a [System.Diagnostics.Process] as Get-ChatMemorySums reads one
    $o = [pscustomobject]@{ ProcessName = [string]$X.name; Id = [int]$X.pid; PrivateMemorySize64 = [double]$X.gb * 1GB }
    $o | Add-Member -MemberType ScriptMethod -Name Dispose -Value { }
    return $o
}

function Use-NvOverlayMemorySeams([scriptblock]$Block) {
    # the walk through the procs seam, from $script:OverlayMemoryProcs: a
    # list, 'throw', or 'none' (Get-ChatMemorySums giving $null, as off
    # Windows); the commit figures from $script:OverlayMemoryCommit
    $wasC = $script:ChatMemorySeam
    $wasT = $script:ChatMemoryTopSeam
    $wasS = $script:ChatMemorySumsSeam
    $wasP = $script:ChatMemoryProcsSeam
    try {
        $script:ChatMemoryTopSeam = $null
        $script:ChatMemorySeam = {
            $c = $script:OverlayMemoryCommit
            if ($null -eq $c) { return $null }
            return @{ Limit = [double]$c.limit * 1GB; Free = [double]$c.free * 1GB }
        }
        $script:ChatMemoryProcsSeam = {
            $script:OverlayMemoryWalks++
            if ($script:OverlayMemoryProcs -is [string]) { throw 'the walk broke' }
            return @(foreach ($x in @($script:OverlayMemoryProcs)) { if ($x) { New-NvOverlayMemoryProc $x } })
        }
        & $Block
    }
    finally {
        $script:ChatMemorySeam = $wasC
        $script:ChatMemoryTopSeam = $wasT
        $script:ChatMemorySumsSeam = $wasS
        $script:ChatMemoryProcsSeam = $wasP
    }
}

function Set-NvOverlayMemoryProcs($Procs) {
    $script:OverlayMemoryProcs = $Procs
    $script:ChatMemorySumsSeam = if ($Procs -is [string] -and $Procs -eq 'none') { { $script:OverlayMemoryWalks++; $null } } else { $null }
}

function ConvertTo-NvOverlayMemoryLow($M) {
    if ($null -eq $M) { return $null }
    return [ordered]@{ percent = [int]$M.percent; freeGB = [double]$M.freeGB; top = [string[]]@($M.top) }
}

function ConvertTo-NvOverlayMemoryLeak($L) {
    return [ordered]@{ name = [string]$L.name; grewGB = [double]$L.grewGB; nowGB = [double]$L.nowGB; pid = [int]$L.pid; minutes = [int]$L.minutes }
}

function Invoke-NvOverlayMemoryLooks($In) {
    $Ctx = @{ Config = @{ memoryWarn = $null } }
    $script:OverlayMemoryLog = [System.Collections.Generic.List[string]]::new()
    # found before the tool's by the functions called from this scope
    function Write-ChatOverlayLog { param($Message, [switch]$Always) $script:OverlayMemoryLog.Add([string]$Message) }
    $script:OverlayMemoryCommit = $null
    Set-NvOverlayMemoryProcs @()
    $base = Get-NvOverlayMemoryBase $In
    $out = [System.Collections.Generic.List[object]]::new()
    foreach ($lk in @($In.looks)) {
        $now = Get-NvOverlayMemoryAt $base $lk.atSec
        if (Get-NvHas $lk 'warn') { $Ctx.Config.memoryWarn = $lk.warn }
        if (Get-NvHas $lk 'commit') { $script:OverlayMemoryCommit = $lk.commit }
        if (Get-NvHas $lk 'procs') { Set-NvOverlayMemoryProcs $lk.procs }
        $act = -not ((Get-NvHas $lk 'act') -and -not $lk.act)
        $script:OverlayMemoryWalks = 0
        $script:OverlayMemoryLog.Clear()
        $err = $null
        try { $r = Update-ChatOverlayMemory $Ctx $now -Act:$act }
        catch { $err = $_.Exception.Message; $r = $Ctx.MemLow }
        $news = $Ctx.MemNews
        $Ctx.MemNews = $null
        $out.Add([ordered]@{
                result  = (ConvertTo-NvOverlayMemoryLow $r)
                said    = [string[]]@($script:OverlayMemoryLog)
                news    = (ConvertTo-NvOverlayMemoryLow $news)
                memSaid = [bool]$Ctx.MemSaid
                walks   = [int]$script:OverlayMemoryWalks
                error   = $err
            })
    }
    return , $out.ToArray()
}

function Invoke-NvOverlayMemoryLeaks($In) {
    $Ctx = @{ Config = @{ leakGB = $null }; LeakSamples = @(); Leaks = @(); LeakNews = @() }
    $script:OverlayMemoryLog = [System.Collections.Generic.List[string]]::new()
    function Write-ChatOverlayLog { param($Message, [switch]$Always) $script:OverlayMemoryLog.Add([string]$Message) }
    Set-NvOverlayMemoryProcs @()
    $base = Get-NvOverlayMemoryBase $In
    $set = (Get-NvHas $In 'unordered') -and $In.unordered
    $out = [System.Collections.Generic.List[object]]::new()
    foreach ($lk in @($In.looks)) {
        $now = Get-NvOverlayMemoryAt $base $lk.atSec
        if (Get-NvHas $lk 'gb') { $Ctx.Config.leakGB = $lk.gb }
        if (Get-NvHas $lk 'procs') { Set-NvOverlayMemoryProcs $lk.procs }
        if (Get-NvHas $lk 'told') {
            if ($Ctx.LeakToldAt -isnot [hashtable]) { $Ctx.LeakToldAt = @{} }
            foreach ($t in @($lk.told)) { $Ctx.LeakToldAt[[string]$t.name] = $now.AddMilliseconds(-[Math]::Round([double]$t.agoSec * 1000)) }
        }
        $act = -not ((Get-NvHas $lk 'act') -and -not $lk.act)
        $script:OverlayMemoryWalks = 0
        $script:OverlayMemoryLog.Clear()
        $err = $null
        if ((Get-NvHas $lk 'do') -and $lk.do -eq 'sums') {
            try { $null = Get-ChatOverlayProcessSums $Ctx $now } catch { $err = $_.Exception.Message }
            $out.Add([ordered]@{ walks = [int]$script:OverlayMemoryWalks; error = $err })
            continue
        }
        try { $null = Update-ChatOverlayLeaks $Ctx $now -Act:$act } catch { $err = $_.Exception.Message }
        $leaks = @(foreach ($l in @($Ctx.Leaks)) { if ($l) { ConvertTo-NvOverlayMemoryLeak $l } })
        $said = [string[]]@($script:OverlayMemoryLog)
        $news = [string[]]@(foreach ($l in @($Ctx.LeakNews)) { if ($l) { [string]$l.name } })
        $Ctx.LeakNews = @()
        if ($set) {
            $leaks = @($leaks | Sort-Object { $_.name })
            $said = Get-NvOverlayMemorySorted $said
            $news = Get-NvOverlayMemorySorted $news
        }
        $out.Add([ordered]@{
                leaks   = $leaks
                samples = [int64[]]@(foreach ($s in @($Ctx.LeakSamples)) { if ($s) { [int64]($now - $s.At).TotalMilliseconds } })
                news    = $news
                said    = $said
                walks   = [int]$script:OverlayMemoryWalks
                error   = $err
            })
    }
    return , $out.ToArray()
}

function Invoke-NvOverlayMemoryRestart($In) {
    $base = Get-NvOverlayMemoryBase $In
    $H = @{ StartedAt = $base.LocalDateTime; Settled = $null; MemRestart = $null; Ctx = @{ Config = @{ restartMB = $null } } }
    if (Get-NvHas $In 'started') { $H.StartedAt = $In.started }
    if (Get-NvHas $In 'already') { $H.MemRestart = $In.already }
    $out = [System.Collections.Generic.List[object]]::new()
    foreach ($c in @($In.calls)) {
        $H.Ctx.Config.restartMB = $c.limit
        Update-ChatOverlayRestartDue $H $c.mb (Get-NvOverlayMemoryAt $base ([double]$c.min * 60))
        $out.Add([ordered]@{ settled = $H.Settled; restart = $H.MemRestart })
    }
    return , $out.ToArray()
}

function Invoke-NvOverlayMemoryReduce($In) {
    Set-NvOverlayMemoryProcs @($In.procs)
    $script:OverlayMemoryWalks = 0
    $sums = Get-ChatMemorySums
    $out = [System.Collections.Generic.List[object]]::new()
    foreach ($k in (Get-NvOverlayMemorySorted @($sums.Keys))) {
        $s = $sums[$k]
        $procs = @(foreach ($i in @($s.Procs.Keys | Sort-Object)) { [ordered]@{ pid = [int]$i; bytes = [double]$s.Procs[$i] } })
        $out.Add([ordered]@{ name = [string]$k; bytes = [double]$s.Bytes; procs = $procs })
    }
    return , $out.ToArray()
}

Register-NvVector -Name 'overlay-memory' -About "Windows' memory running short (Update-ChatOverlayMemory, Get-ChatMemoryTop, Get-ChatOverlayProcessSums), a program growing fast (Update-ChatOverlayLeaks), the overlay's restart fuse (Update-ChatOverlayRestartDue), and Get-ChatMemorySums over a listing of processes given through `$script:ChatMemoryProcsSeam; bytes are GB times 1GB, times are seconds (restart: minutes) after $($script:OverlayMemoryBase) or the case's base, in Korea Standard Time or the case's zone" -Cases {
    $pp = { param($id, $name, $gb) [ordered]@{ pid = $id; name = $name; gb = $gb } }
    $cm = { param($l, $f) [ordered]@{ limit = $l; free = $f } }
    $std = @((& $pp 10 'Code' 9.8), (& $pp 11 'claude' 3.1), (& $pp 12 'WINWORD' 1.5), (& $pp 13 'svchost' 0.2))
    $w = { param($gb, $id = 33188) @((& $pp 100 'Code' 3), (& $pp $id 'WINWORD' $gb)) }
    $pac = [ordered]@{ id = 'Pacific Standard Time'; change = '2026-03-08T10:00:00Z'; before = -480; after = -420 }
    $pacFall = [ordered]@{ id = 'Pacific Standard Time'; change = '2026-11-01T09:00:00Z'; before = -420; after = -480 }

    # --- memory -------------------------------------------------------------
    [ordered]@{ name = 'memory: under memoryWarn is not low, at it is, the three holding most named'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 90; procs = $std; commit = (& $cm 25 2.75) },
                [ordered]@{ atSec = 10; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 20; commit = (& $cm 25 0.25) }) }
    }
    [ordered]@{ name = 'memory: 94.999% used is 94'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 95; procs = $std; commit = (& $cm 100 5.001) },
                [ordered]@{ atSec = 10; commit = (& $cm 100 5) }) }
    }
    [ordered]@{ name = 'memory: low until 3 under memoryWarn, then memoryWarn again to go low'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 90; procs = $std; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 10; commit = (& $cm 25 3.25) },
                [ordered]@{ atSec = 20; commit = (& $cm 25 3.5) },
                [ordered]@{ atSec = 30; commit = (& $cm 25 2.75) },
                [ordered]@{ atSec = 40; commit = (& $cm 25 2.5) }) }
    }
    [ordered]@{ name = 'memory: looked at 10 s apart, and again when the clock goes back'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 90; procs = $std; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 9.9; commit = (& $cm 25 5) },
                [ordered]@{ atSec = 10 },
                [ordered]@{ atSec = 5; commit = (& $cm 25 2.5) }) }
    }
    [ordered]@{ name = 'memory: the top programs a minute apart, from the listing a minute keeps'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 90; procs = $std; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 10; procs = @((& $pp 20 'Fresh' 5), (& $pp 21 'Code' 1)) },
                [ordered]@{ atSec = 59.9 },
                [ordered]@{ atSec = 69.9 },
                [ordered]@{ atSec = 80; commit = (& $cm 25 5); procs = $std },
                [ordered]@{ atSec = 90; commit = (& $cm 25 2.5) }) }
    }
    [ordered]@{ name = 'memory: the tray told once in 15 minutes, again past it or with the clock gone back'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 90; procs = $std; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 10; commit = (& $cm 25 5) },
                [ordered]@{ atSec = 20; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 30; commit = (& $cm 25 5) },
                [ordered]@{ atSec = 900; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 910; commit = (& $cm 25 5) },
                [ordered]@{ atSec = 800; commit = (& $cm 25 2.5) }) }
    }
    [ordered]@{ name = 'memory: a Peek pass says nothing, the next that acts does'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 90; procs = $std; commit = (& $cm 25 2.5); act = $false },
                [ordered]@{ atSec = 10; act = $true },
                [ordered]@{ atSec = 20; commit = (& $cm 25 5); act = $false },
                [ordered]@{ atSec = 30; act = $true }) }
    }
    [ordered]@{ name = 'memory: memoryWarn 0, under 0, none or a fraction; a look skipped leaves the next gated'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 90; procs = $std; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 5; warn = 0 },
                [ordered]@{ atSec = 8; warn = 90 },
                [ordered]@{ atSec = 10 },
                [ordered]@{ atSec = 20; warn = -5 },
                [ordered]@{ atSec = 30; warn = $null },
                [ordered]@{ atSec = 40; warn = 94.5 }) }
    }
    [ordered]@{ name = 'memory: no commit figures, a limit of 0, free over the limit, free none'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 90; procs = $std; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 10; commit = $null },
                [ordered]@{ atSec = 20; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 30; commit = (& $cm 0 1) },
                [ordered]@{ atSec = 40; commit = (& $cm 25 27.5) },
                [ordered]@{ atSec = 50; commit = (& $cm 25 $null) }) }
    }
    [ordered]@{ name = 'memory: a walk that throws or gives nothing names no program'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 90; procs = 'throw'; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 10; commit = (& $cm 25 5) },
                [ordered]@{ atSec = 20; commit = (& $cm 25 2.5); procs = $std },
                [ordered]@{ atSec = 30; commit = (& $cm 25 5) },
                [ordered]@{ atSec = 70; commit = (& $cm 25 2.5); procs = 'none' }) }
    }
    [ordered]@{ name = 'memory: 100 times the used over the limit, in that order'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 57; procs = $std; commit = (& $cm 100 43) }) }
    }
    [ordered]@{ name = 'memory: GB to one place, half to even, a fourth program left out'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 50; commit = (& $cm 32 0.25); procs = @((& $pp 1 'Fresh' 5), (& $pp 2 'D' 1.25), (& $pp 3 'C' 0.75), (& $pp 4 'B' 0.35)) },
                [ordered]@{ atSec = 10; commit = (& $cm 32 0.35) },
                [ordered]@{ atSec = 20; commit = (& $cm 32 0.75) },
                [ordered]@{ atSec = 30; commit = (& $cm 32 1.25) },
                [ordered]@{ atSec = 40; commit = (& $cm 32 0.05) },
                [ordered]@{ atSec = 60; commit = (& $cm 32 1.35); procs = @((& $pp 4 'B' 0.35), (& $pp 5 'A' 0.25), (& $pp 6 'E' 0.05)) }) }
    }
    [ordered]@{ name = 'memory: the same words under de-DE'; input = [ordered]@{ kind = 'memory'; culture = 'de-DE'; looks = @(
                [ordered]@{ atSec = 0; warn = 50; commit = (& $cm 32 1.25); procs = @((& $pp 1 'Fresh' 5), (& $pp 2 'D' 1.25), (& $pp 3 'C' 0.75)) }) }
    }
    [ordered]@{ name = 'memory: a share past an Int32 throws and keeps what was'; input = [ordered]@{ kind = 'memory'; looks = @(
                [ordered]@{ atSec = 0; warn = 90; procs = $std; commit = (& $cm 25 2.5) },
                [ordered]@{ atSec = 10; commit = (& $cm 1 (-100000000)) },
                [ordered]@{ atSec = 15; commit = (& $cm 25 5) },
                [ordered]@{ atSec = 20 }) }
    }

    # --- leaks --------------------------------------------------------------
    [ordered]@{ name = 'leaks: Word growing 0.4 GB a minute, held against the newest sample 10 to 15 minutes back'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 300; procs = (& $w 4) },
                [ordered]@{ atSec = 600; procs = (& $w 6) },
                [ordered]@{ atSec = 660; procs = (& $w 6.4) },
                [ordered]@{ atSec = 1200; procs = (& $w 10) },
                [ordered]@{ atSec = 1560; procs = (& $w 12.4) },
                [ordered]@{ atSec = 1800; procs = (& $w 14) },
                [ordered]@{ atSec = 2400; procs = (& $w 14) }) }
    }
    [ordered]@{ name = 'leaks: grown leakGB exactly counts, a hair under does not'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = @((& $pp 1 'A' 1), (& $pp 2 'B' 1)) },
                [ordered]@{ atSec = 600; procs = @((& $pp 1 'A' 3), (& $pp 2 'B' 2.9999999)) }) }
    }
    [ordered]@{ name = 'leaks: 9.99 minutes back is too near, 10.99 rounds to 11'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 599.4; procs = (& $w 5) },
                [ordered]@{ atSec = 659.4; procs = (& $w 5.5) }) }
    }
    [ordered]@{ name = 'leaks: a sample 15 minutes back is kept'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 900; procs = (& $w 5) }) }
    }
    [ordered]@{ name = 'leaks: a sample 15.01 minutes back is gone'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 900.6; procs = (& $w 5) }) }
    }
    [ordered]@{ name = 'leaks: the newest of the samples 10 minutes back'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 120; procs = (& $w 3) },
                [ordered]@{ atSec = 720; procs = (& $w 5.5) }) }
    }
    [ordered]@{ name = 'leaks: once a minute, on the listing memory took first'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 590; do = 'sums'; procs = (& $w 4.5) },
                [ordered]@{ atSec = 600; procs = (& $w 9) },
                [ordered]@{ atSec = 630 },
                [ordered]@{ atSec = 660; procs = (& $w 5) }) }
    }
    [ordered]@{ name = 'leaks: the clock gone back drops the samples ahead of it and what was told'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 600; procs = (& $w 5) },
                [ordered]@{ atSec = 300 },
                [ordered]@{ atSec = 960; procs = (& $w 8) }) }
    }
    [ordered]@{ name = 'leaks: no listing empties the samples'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 600; procs = 'none' },
                [ordered]@{ atSec = 660; procs = (& $w 6) }) }
    }
    [ordered]@{ name = 'leaks: a walk that throws, and the minute after it gives the list as it was'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 600; procs = (& $w 5) },
                [ordered]@{ atSec = 660; procs = 'throw' },
                [ordered]@{ atSec = 690; procs = (& $w 6) },
                [ordered]@{ atSec = 720 }) }
    }
    [ordered]@{ name = 'leaks: a new pid has not grown, nor a pid another program took'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = @((& $pp 5 'WINWORD' 2)) },
                [ordered]@{ atSec = 600; procs = @((& $pp 6 'WINWORD' 8), (& $pp 5 'EXCEL' 8)) }) }
    }
    [ordered]@{ name = 'leaks: names case-blind, the listing''s spelling, told once whatever the case'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = @((& $pp 5 'WINWORD' 2)) },
                [ordered]@{ atSec = 600; procs = @((& $pp 5 'winword' 5)) },
                [ordered]@{ atSec = 660; procs = @((& $pp 5 'WinWord' 6)) }) }
    }
    [ordered]@{ name = 'leaks: the process of a program that grew the most'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = @((& $pp 10 'Code' 1), (& $pp 11 'Code' 1)) },
                [ordered]@{ atSec = 600; procs = @((& $pp 10 'Code' 3.5), (& $pp 11 'Code' 4)) }) }
    }
    [ordered]@{ name = 'leaks: minutes half to even, 10.5 to 10 and 11.5 to 12'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 630; procs = (& $w 5) },
                [ordered]@{ atSec = 690; procs = (& $w 5.5) }) }
    }
    [ordered]@{ name = 'leaks: told 29:59.9 ago is still told, 30:00 is not'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 600; procs = (& $w 5); told = @([ordered]@{ name = 'winword'; agoSec = 1799.9 }) },
                [ordered]@{ atSec = 600.1 }) }
    }
    [ordered]@{ name = 'leaks: told at a time ahead is let go'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 600; procs = (& $w 5); told = @([ordered]@{ name = 'WINWORD'; agoSec = -60 }) }) }
    }
    [ordered]@{ name = 'leaks: a Peek pass says nothing, the next that acts does'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2); act = $false },
                [ordered]@{ atSec = 600; procs = (& $w 5); act = $false },
                [ordered]@{ atSec = 610; act = $true }) }
    }
    [ordered]@{ name = 'leaks: leakGB a fraction, then 0, none and under 0 drop it all'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 0.5; procs = @((& $pp 1 'A' 1)) },
                [ordered]@{ atSec = 600; procs = @((& $pp 1 'A' 1.6)) },
                [ordered]@{ atSec = 610; gb = 0 },
                [ordered]@{ atSec = 620; gb = $null },
                [ordered]@{ atSec = 630; gb = -1 },
                [ordered]@{ atSec = 700; gb = 0.5; procs = @((& $pp 1 'A' 2)) }) }
    }
    [ordered]@{ name = 'leaks: two programs, the most grown first'; input = [ordered]@{ kind = 'leaks'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = @((& $pp 1 'A' 1), (& $pp 2 'B' 1)) },
                [ordered]@{ atSec = 600; procs = @((& $pp 1 'A' 4), (& $pp 2 'B' 6)) }) }
    }
    [ordered]@{ name = 'leaks: two grown alike, in no set order'; input = [ordered]@{ kind = 'leaks'; unordered = $true; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = @((& $pp 1 'A' 1), (& $pp 2 'B' 1)) },
                [ordered]@{ atSec = 600; procs = @((& $pp 1 'A' 4), (& $pp 2 'B' 4)) }) }
    }
    [ordered]@{ name = 'leaks: DST starting, the wall clock an hour on'; input = [ordered]@{ kind = 'leaks'; zone = $pac; base = '2026-03-08T09:55:00Z'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 600; procs = (& $w 6) },
                [ordered]@{ atSec = 1200; procs = (& $w 9) }) }
    }
    [ordered]@{ name = 'leaks: DST ending, the wall clock an hour back'; input = [ordered]@{ kind = 'leaks'; zone = $pacFall; base = '2026-11-01T08:55:00Z'; looks = @(
                [ordered]@{ atSec = 0; gb = 2; procs = (& $w 2) },
                [ordered]@{ atSec = 600; procs = (& $w 6) },
                [ordered]@{ atSec = 1200; procs = (& $w 9) }) }
    }

    # --- restart ------------------------------------------------------------
    [ordered]@{ name = 'restart: nothing settles in the first 30 minutes'; input = [ordered]@{ kind = 'restart'; calls = @(
                [ordered]@{ min = 1; mb = 400; limit = 300 },
                [ordered]@{ min = 29.99; mb = 250; limit = 300 }) }
    }
    [ordered]@{ name = 'restart: settled from 30 minutes on, the lowest'; input = [ordered]@{ kind = 'restart'; calls = @(
                [ordered]@{ min = 30; mb = 290; limit = 300 },
                [ordered]@{ min = 40; mb = 300; limit = 300 },
                [ordered]@{ min = 50; mb = 280; limit = 300 }) }
    }
    [ordered]@{ name = 'restart: due an hour in, over restartMB and 50 over settled'; input = [ordered]@{ kind = 'restart'; calls = @(
                [ordered]@{ min = 30; mb = 280; limit = 300 },
                [ordered]@{ min = 59.99; mb = 340; limit = 300 },
                [ordered]@{ min = 60; mb = 330.5; limit = 300 },
                [ordered]@{ min = 70; mb = 400; limit = 300 }) }
    }
    [ordered]@{ name = 'restart: 49.5 over settled is not due, 50 is'; input = [ordered]@{ kind = 'restart'; calls = @(
                [ordered]@{ min = 30; mb = 280; limit = 300 },
                [ordered]@{ min = 61; mb = 329.5; limit = 300 },
                [ordered]@{ min = 62; mb = 330; limit = 300 }) }
    }
    [ordered]@{ name = 'restart: under restartMB is not due, however far over settled'; input = [ordered]@{ kind = 'restart'; calls = @(
                [ordered]@{ min = 30; mb = 100; limit = 300 },
                [ordered]@{ min = 90; mb = 299.5; limit = 300 },
                [ordered]@{ min = 91; mb = 300; limit = 300 }) }
    }
    [ordered]@{ name = 'restart: restartMB 0, under 0 or none is never; a fraction rounds half to even'; input = [ordered]@{ kind = 'restart'; calls = @(
                [ordered]@{ min = 30; mb = 200; limit = 0 },
                [ordered]@{ min = 61; mb = 900; limit = 0 },
                [ordered]@{ min = 62; mb = 900; limit = -1 },
                [ordered]@{ min = 63; mb = 900; limit = $null },
                [ordered]@{ min = 64; mb = 300; limit = 300.5 },
                [ordered]@{ min = 65; mb = 301.5; limit = 301.5 }) }
    }
    [ordered]@{ name = 'restart: no figure is nothing, not even settling'; input = [ordered]@{ kind = 'restart'; calls = @(
                [ordered]@{ min = 30; mb = $null; limit = 300 },
                [ordered]@{ min = 61; mb = 400; limit = 300 },
                [ordered]@{ min = 62; mb = $null; limit = 300 }) }
    }
    [ordered]@{ name = 'restart: a start that is no time is nothing'; input = [ordered]@{ kind = 'restart'; started = 'not a time'; calls = @(
                [ordered]@{ min = 30; mb = 280; limit = 300 },
                [ordered]@{ min = 90; mb = 900; limit = 300 }) }
    }
    [ordered]@{ name = 'restart: once due, the first reason stands'; input = [ordered]@{ kind = 'restart'; already = 'an earlier reason'; calls = @(
                [ordered]@{ min = 30; mb = 280; limit = 300 },
                [ordered]@{ min = 90; mb = 900; limit = 300 }) }
    }
    [ordered]@{ name = 'restart: due once, the reason kept as the figure moves on'; input = [ordered]@{ kind = 'restart'; calls = @(
                [ordered]@{ min = 31; mb = 250.25; limit = 300 },
                [ordered]@{ min = 75; mb = 512; limit = 300 },
                [ordered]@{ min = 76; mb = 600; limit = 300 }) }
    }

    # --- reduce -------------------------------------------------------------
    [ordered]@{ name = 'reduce: each program summed over its processes'; input = [ordered]@{ kind = 'reduce'; procs = @(
                (& $pp 10 'Code' 1.5), (& $pp 20 'claude' 0.5), (& $pp 11 'Code' 2.25)) }
    }
    [ordered]@{ name = 'reduce: names case-blind, the first spelling kept'; input = [ordered]@{ kind = 'reduce'; procs = @(
                (& $pp 5 'WINWORD' 1), (& $pp 6 'winword' 2)) }
    }
    [ordered]@{ name = 'reduce: a pid seen twice adds both and keeps the last'; input = [ordered]@{ kind = 'reduce'; procs = @(
                (& $pp 10 'Code' 1), (& $pp 10 'Code' 2)) }
    }
    [ordered]@{ name = 'reduce: no process at all'; input = [ordered]@{ kind = 'reduce'; procs = @() }
    }
} -Expect {
    param($In, $Name)
    $zid = if (Get-NvHas $In 'zone') { [string]$In.zone.id } else { 'Korea Standard Time' }
    $script:OverlayMemoryIn = $In
    Use-NvTimeZone $zid {
        Use-NvOverlayMemorySeams {
            $c = if (Get-NvHas $script:OverlayMemoryIn 'culture') { [string]$script:OverlayMemoryIn.culture } else { 'en-US' }
            Use-NvCulture $c {
                $i = $script:OverlayMemoryIn
                switch ([string]$i.kind) {
                    'memory' { $script:OverlayMemoryOut = Invoke-NvOverlayMemoryLooks $i }
                    'leaks' { $script:OverlayMemoryOut = Invoke-NvOverlayMemoryLeaks $i }
                    'restart' { $script:OverlayMemoryOut = Invoke-NvOverlayMemoryRestart $i }
                    'reduce' { $script:OverlayMemoryOut = Invoke-NvOverlayMemoryReduce $i }
                    default { throw "no kind '$($i.kind)'" }
                }
            }
        }
    }
    $r = $script:OverlayMemoryOut
    $script:OverlayMemoryOut = $null
    $script:OverlayMemoryIn = $null
    return , @($r)
}
