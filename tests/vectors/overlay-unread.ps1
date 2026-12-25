# tests/vectors/overlay-unread.ps1: native/vectors/overlay-unread.json, the
# overlay's unread marks, the VS Code host files and the reload asks, as the
# Rust collector ports them (native/overlay/collect: unread.rs, tabs.rs,
# reloads.rs). Four kinds of case:
# - unread: Update-ChatOverlayUnread over scripted passes, the process
#   table and the window in front through their seams; each pass's marks,
#   chains, statuses and how often each seam was asked;
# - hostfiles: Read-ChatOpenTabs, Read-ChatOpenWindows or
#   Read-ChatReloadPending over a folder of <pid>.json files, Get-Process
#   -Id answered by a function of this generator's; each look's list, the
#   files it removed, and what it threw;
# - reloads: the Reloads block of Invoke-ChatOverlayCycle, cut from the
#   function's own text and run with Read-ChatReloadPending answered here;
#   each pass's header.reload, its notes, ReloadSeen's and ReloadAnswered's
#   ages, whether it read, and what it logged;
# - tabsDue: the cycle's TabsAt block, cut the same way: whether a pass
#   read the tabs, and the error it kept.

$script:OverlayUnreadBase = '2026-03-01T00:00:00Z'

function Get-NvOverlayUnreadSorted($Items) {
    # ordinal order, as the Rust runner sorts
    $a = [string[]]@(@($Items) | Where-Object { $null -ne $_ })
    [Array]::Sort($a, [StringComparer]::Ordinal)
    return , $a
}

function Get-NvOverlayUnreadBlock([string]$From, [string]$To, [switch]$Through) {
    # a stretch of Invoke-ChatOverlayCycle's own text, from $From to $To
    $t = ${function:Invoke-ChatOverlayCycle}.ToString()
    $i = $t.IndexOf($From, [StringComparison]::Ordinal)
    if ($i -lt 0) { throw "Invoke-ChatOverlayCycle has no '$From' any more" }
    $j = $t.IndexOf($To, $i, [StringComparison]::Ordinal)
    if ($j -lt 0) { throw "Invoke-ChatOverlayCycle has no '$To' after '$From'" }
    if ($Through) { $j += $To.Length }
    return $t.Substring($i, $j - $i)
}

function Get-NvOverlayUnreadBase {
    return [DateTimeOffset]::Parse($script:OverlayUnreadBase, $script:NvInv).LocalDateTime
}

function Invoke-NvOverlayUnreadMarks($In) {
    $wasT = $script:ChatProcessTableSeam
    $wasF = $script:ChatForegroundSeam
    $script:OverlayUnreadCalls = @{ table = 0; front = 0 }
    try {
        $script:ChatProcessTableSeam = {
            $script:OverlayUnreadCalls.table++
            if ($null -eq $script:OverlayUnreadProcs) { return $null }
            return @($script:OverlayUnreadProcs)
        }
        $script:ChatForegroundSeam = { $script:OverlayUnreadCalls.front++; $script:OverlayUnreadFront }
        $ctx = @{ LastStatus = @{}; Unread = @{}; Chains = @{}; TabFront = @{} }
        $out = [System.Collections.Generic.List[object]]::new()
        foreach ($p in @($In.passes)) {
            $script:OverlayUnreadCalls.table = 0
            $script:OverlayUnreadCalls.front = 0
            $script:OverlayUnreadFront = [int]$p.foreground
            $list = [System.Collections.Generic.List[object]]::new()
            foreach ($x in @($p.procs)) {
                if ($null -eq $x) { continue }
                $start = if ($x.start) { [datetime]::Parse([string]$x.start, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind) } else { $null }
                $list.Add([pscustomobject]@{ ProcessId = [int]$x.pid; ParentProcessId = [int]$x.parent; Name = [string]$x.name; CreationDate = $start })
            }
            if ($null -eq $p.procs) { $script:OverlayUnreadProcs = $null } else { $script:OverlayUnreadProcs = $list.ToArray() }
            $live = @(foreach ($e in @($p.live)) {
                    if ($null -eq $e) { continue }
                    [pscustomobject]@{ SessionId = [string]$e.sessionId; Pid = [int]$e.pid; ProcStart = $e.procStart; StartedAt = $e.startedAt; Status = [string]$e.status }
                })
            # a pass's VS Code tabs, as Read-ChatOpenTabs gives them
            $tabs = @(foreach ($t in @($p.tabs)) { if ($t) { [pscustomobject]@{ SessionId = [string]$t.sessionId; Front = [bool]$t.front; Shared = [bool]((Get-NvHas $t 'shared') -and $t.shared) } } })
            Update-ChatOverlayUnread $ctx $live $tabs
            foreach ($s in @($p.clear)) { if ($s) { $ctx.Unread.Remove([string]$s) } }
            # the row menu's Mark unread
            foreach ($s in @($p.mark)) { if ($s) { $ctx.Unread[[string]$s] = $true } }
            $out.Add([ordered]@{
                    unread     = (Get-NvOverlayUnreadSorted @($ctx.Unread.Keys))
                    # upper-cased: the Rust port keeps them folded
                    chains     = (Get-NvOverlayUnreadSorted @(foreach ($k in @($ctx.Chains.Keys)) { "$($k.ToUpperInvariant())=$(@($ctx.Chains[$k]) -join '>')" }))
                    lastStatus = (Get-NvOverlayUnreadSorted @(foreach ($k in @($ctx.LastStatus.Keys)) { "$k=$($ctx.LastStatus[$k])" }))
                    tableCalls = [int]$script:OverlayUnreadCalls.table
                    frontCalls = [int]$script:OverlayUnreadCalls.front
                })
        }
        return , $out.ToArray()
    }
    finally {
        $script:ChatProcessTableSeam = $wasT
        $script:ChatForegroundSeam = $wasF
    }
}

function Invoke-NvOverlayUnreadHostFiles($In, [string]$Name) {
    $dir = Join-Path (Enter-NvData $Name) 'host-files'
    if ($In.folder) { $null = New-Item -ItemType Directory -Path $dir -Force }
    $global:OverlayUnreadHosts = @{}
    # Get-Process -Id, as Read-ChatHostFiles asks it: a function is found
    # before the cmdlet
    function global:Get-Process {
        [CmdletBinding()] param([int]$Id)
        if (-not $global:OverlayUnreadHosts.ContainsKey($Id)) { return }
        $ms = $global:OverlayUnreadHosts[$Id]
        $p = [pscustomobject]@{ Id = $Id }
        # a start Windows will not tell: the real StartTime throws, which a
        # property read turns into $null
        if ($null -ne $ms) { $p | Add-Member -NotePropertyName StartTime -NotePropertyValue ([DateTimeOffset]::FromUnixTimeMilliseconds([int64]$ms).LocalDateTime) }
        else { $p | Add-Member -MemberType ScriptProperty -Name StartTime -Value { throw 'Access is denied' } }
        $p
    }
    try {
        $base = Get-NvOverlayUnreadBase
        $out = [System.Collections.Generic.List[object]]::new()
        foreach ($lk in @($In.looks)) {
            if (Get-NvHas $lk 'hosts') {
                $global:OverlayUnreadHosts = @{}
                foreach ($h in @($lk.hosts)) { if ($h) { $global:OverlayUnreadHosts[[int]$h.pid] = $h.startMs } }
            }
            foreach ($w in @($lk.write)) {
                if (-not $w) { continue }
                $bytes = if (Get-NvHas $w 'hex') { ConvertFrom-NvHex ([string]$w.hex) } else { $script:NvUtf8.GetBytes([string]$w.text) }
                # an empty text's bytes unroll to nothing
                if ($null -eq $bytes) { $bytes = New-Object byte[] 0 }
                [IO.File]::WriteAllBytes((Join-Path $dir ([string]$w.name)), $bytes)
            }
            $before = @(if (Test-Path -LiteralPath $dir) { Get-ChildItem -LiteralPath $dir -File | ForEach-Object { $_.Name } })
            $now = $base.AddSeconds([double]$lk.atSec)
            $err = $null
            $got = @()
            try {
                if ($In.mode -eq 'tabs') { $got = @(Read-ChatOpenTabs -Dir $dir -Now $now) }
                elseif ($In.mode -eq 'windows') { $got = @(Read-ChatOpenWindows -Dir $dir -Now $now) }
                else { $got = @(Read-ChatReloadPending -Dir $dir -Now $now) }
            }
            catch { $err = $_.Exception.Message }
            $after = @(if (Test-Path -LiteralPath $dir) { Get-ChildItem -LiteralPath $dir -File | ForEach-Object { $_.Name } })
            $list = @(foreach ($g in $got) {
                    if ($In.mode -eq 'tabs') {
                        $o = [ordered]@{ SessionId = [string]$g.SessionId; Cwd = [string]$g.Cwd; Label = [string]$g.Label; Window = [string]$g.Window; HostPid = [int]$g.HostPid; Front = [bool]$g.Front }
                        if ($g.Shared) { $o['Shared'] = $true }
                        # a watch tab's fields, said only where it has them: an entry without reads as it always did
                        foreach ($f in 'Provider', 'Job', 'State', 'Title') { if ([string]$g.$f) { $o[$f] = [string]$g.$f } }
                        if ($null -ne $g.EndedAt) { $o['EndedAt'] = [int64]$g.EndedAt }
                        $o
                    }
                    elseif ($In.mode -eq 'windows') {
                        [ordered]@{ Window = [string]$g.Window; Cwd = [string]$g.Cwd }
                    }
                    else {
                        [ordered]@{ pid = [int]$g.pid; window = [string]$g.window; id = [string]$g.id; state = [string]$g.state; say = [string]$g.say; text = [string]$g.text; count = [int]$g.count }
                    }
                })
            $out.Add([ordered]@{
                    out     = $list
                    removed = (Get-NvOverlayUnreadSorted @($before | Where-Object { $after -notcontains $_ }))
                    error   = $err
                })
        }
        return , $out.ToArray()
    }
    finally {
        Remove-Item -LiteralPath 'Function:\Get-Process' -EA SilentlyContinue
        Remove-Variable -Name OverlayUnreadHosts -Scope Global -EA SilentlyContinue
        if ((Get-Command Get-Process).CommandType -ne 'Cmdlet') { throw 'Get-Process is still this generator''s function' }
    }
}

function ConvertTo-NvOverlayUnreadAsk($R) {
    return [pscustomobject]@{ pid = [int]$R.pid; window = [string]$R.window; id = [string]$R.id; state = [string]$R.state
        say = [string]$R.say; text = [string]$R.text; count = [int]$R.count }
}

function Invoke-NvOverlayUnreadReloads($In) {
    $code = Get-NvOverlayUnreadBlock 'if ($Ctx.ReloadAnswered -isnot [hashtable])' '.TotalSeconds -lt 30 })' -Through
    $Ctx = @{ Reloads = @(); ReloadsAt = [datetime]::MinValue; ReloadAnswered = @{}; ReloadSeen = @{} }
    $script:OverlayUnreadPending = @()
    $script:OverlayUnreadReads = 0
    $script:OverlayUnreadLog = $null
    # what the block calls, answered here: found before the tool's in this scope
    function Read-ChatReloadPending {
        $script:OverlayUnreadReads++
        if ($script:OverlayUnreadPending -is [string]) { throw 'the pending folder broke' }
        return @($script:OverlayUnreadPending)
    }
    function Write-ChatOverlayLog { param($Message) $script:OverlayUnreadLog = [string]$Message }
    $base = Get-NvOverlayUnreadBase
    $out = [System.Collections.Generic.List[object]]::new()
    foreach ($p in @($In.passes)) {
        $now = $base.AddSeconds([double]$p.atSec)
        if (Get-NvHas $p 'reloads') {
            if ($p.reloads -is [string]) { $script:OverlayUnreadPending = [string]$p.reloads }
            else { $script:OverlayUnreadPending = @(foreach ($r in @($p.reloads)) { if ($r) { ConvertTo-NvOverlayUnreadAsk $r } }) }
        }
        foreach ($a in @($p.answer)) { if ($a) { $Ctx.ReloadAnswered[[string]$a.key] = $now.AddSeconds(-[double]$a.agoSec) } }
        $reads = $script:OverlayUnreadReads
        $script:OverlayUnreadLog = $null
        . ([scriptblock]::Create($code))
        # the header's reload, as the cycle builds it
        $header = @($reloads | ForEach-Object {
                [pscustomobject]@{ pid = [int]$_.pid; window = [string]$_.window; id = [string]$_.id; state = [string]$_.state
                    say = [string]$_.say; text = [string]$_.text; count = [int]$_.count }
            })
        $notes = @(Get-ChatOverlayNotes ([pscustomobject]@{ usage = @([pscustomobject]@{ provider = 'Claude' }); usageWhy = $null; watcher = $null; next = $null
                    error = $null; memory = $null; leaks = @(); ask = $null; reload = $header }))
        $out.Add([ordered]@{
                read     = ($script:OverlayUnreadReads -ne $reads)
                reload   = $header
                notes    = $notes
                seen     = (Get-NvOverlayUnreadSorted @(foreach ($k in @($Ctx.ReloadSeen.Keys)) { "$k=$([int]($now - $Ctx.ReloadSeen[$k]).TotalSeconds)" }))
                answered = (Get-NvOverlayUnreadSorted @(foreach ($k in @($Ctx.ReloadAnswered.Keys)) { "$k=$([int]($now - $Ctx.ReloadAnswered[$k]).TotalSeconds)" }))
                log      = $script:OverlayUnreadLog
            })
    }
    return , $out.ToArray()
}

function Invoke-NvOverlayUnreadTabsDue($In) {
    $code = Get-NvOverlayUnreadBlock 'if ($Ctx.TabsAt -isnot [datetime]' 'foreach ($tb in @($Ctx.Tabs))'
    $Ctx = @{ Tabs = @(); TabsAt = [datetime]::MinValue }
    $script:OverlayUnreadReads = 0
    $script:OverlayUnreadFail = $false
    function Read-ChatOpenTabs {
        $script:OverlayUnreadReads++
        if ($script:OverlayUnreadFail) { throw 'the tabs folder broke' }
        return @()
    }
    # the windows are read in the same try; the tabs' read throws first
    function Read-ChatOpenWindows { return @() }
    $base = Get-NvOverlayUnreadBase
    $out = [System.Collections.Generic.List[object]]::new()
    foreach ($p in @($In.passes)) {
        $now = $base.AddSeconds([double]$p.atSec)
        $script:OverlayUnreadFail = [bool]$p.fail
        $reads = $script:OverlayUnreadReads
        $err = $null
        . ([scriptblock]::Create($code))
        $out.Add([ordered]@{ read = ($script:OverlayUnreadReads -ne $reads); error = $err })
    }
    return , $out.ToArray()
}

Register-NvVector -Name 'overlay-unread' -About "the overlay's unread marks (Update-ChatOverlayUnread, Get-ChatOverlayProcessChain, Test-ChatOverlayInFront), the VS Code host files (Read-ChatHostFiles through Read-ChatOpenTabs, Read-ChatOpenWindows and Read-ChatReloadPending), and the cycle's Reloads and TabsAt blocks, cut from Invoke-ChatOverlayCycle's text; times are seconds after $($script:OverlayUnreadBase), in Korea Standard Time" -Cases {
    # --- unread -------------------------------------------------------------
    $tP = { param($id, $par, $name, $start = $null) [ordered]@{ pid = $id; parent = $par; name = $name; start = $start } }
    $tree = @(
        (& $tP 71 72 'claude.exe'), (& $tP 72 73 'Code.exe'), (& $tP 73 74 'Code.exe'), (& $tP 74 4 'pwsh.exe'),
        (& $tP 81 82 'claude.exe'), (& $tP 82 83 'pwsh.exe'), (& $tP 83 84 'WindowsTerminal.exe'), (& $tP 84 4 'Explorer.EXE'),
        (& $tP 91 92 'claude.exe'), (& $tP 92 93 'node.exe'), (& $tP 93 94 'bash.exe'), (& $tP 94 95 'bash.exe'), (& $tP 95 96 'tmux.exe'),
        (& $tP 96 97 'wsl.exe'), (& $tP 97 4 'WindowsTerminal.exe'),
        (& $tP 101 102 'claude.exe' '2026-01-01T10:00:00Z'), (& $tP 102 4 'pwsh.exe' '2026-01-01T11:00:00Z'))
    $uE = { param($sid, $procId, $st, $ps = 1, $sa = $null) [ordered]@{ sessionId = $sid; pid = $procId; procStart = $ps; startedAt = $sa; status = $st } }
    $all4 = { param($v, $w, $x, $y) @((& $uE 'V' 71 $v), (& $uE 'W' 81 $w), (& $uE 'X' 91 $x), (& $uE 'Y' 101 $y)) }
    $pass = { param($live, $fg, $procs, $clear = @(), $tabs = $null, $mark = $null)
        $p = [ordered]@{ live = @($live); foreground = $fg; procs = $procs; clear = @($clear) }
        if ($null -ne $tabs) { $p.tabs = @($tabs) }
        if ($null -ne $mark) { $p.mark = @($mark) }
        $p
    }
    [ordered]@{ name = 'unread: the pinned tree - VS Code by its Code.exe, a terminal by what draws it, five hops up, a reused pid'; input = [ordered]@{ kind = 'unread'; passes = @(
                (& $pass (& $all4 'busy' 'busy' 'busy' 'busy') 73 $tree),
                (& $pass (& $all4 'idle' 'idle' 'idle' 'idle') 73 $tree),
                (& $pass (& $all4 'waiting' 'busy' 'busy' 'busy') 83 $tree),
                (& $pass (& $all4 'idle' 'idle' 'idle' 'idle') 83 $tree),
                (& $pass (& $all4 'idle' 'idle' 'busy' 'idle') 96 $tree),
                (& $pass (& $all4 'idle' 'idle' 'idle' 'idle') 96 $tree),
                (& $pass (& $all4 'busy' 'busy' 'busy' 'busy') 0 $tree),
                (& $pass (& $all4 'idle' 'idle' 'idle' 'idle') 0 $tree),
                (& $pass @((& $uE 'V' 71 'idle')) 0 $tree)) }
    }
    [ordered]@{ name = 'unread: a failed or empty listing keeps no chain, and is asked again; a pid not listed neither'; input = [ordered]@{ kind = 'unread'; passes = @(
                (& $pass @((& $uE 'V' 71 'busy'), (& $uE 'N' 55 'busy')) 73 $null),
                (& $pass @((& $uE 'V' 71 'idle'), (& $uE 'N' 55 'idle')) 73 $null),
                (& $pass @((& $uE 'V' 71 'busy')) 73 @()),
                (& $pass @((& $uE 'V' 71 'idle')) 73 @()),
                (& $pass @((& $uE 'V' 71 'busy'), (& $uE 'N' 55 'busy')) 73 $tree),
                (& $pass @((& $uE 'V' 71 'idle'), (& $uE 'N' 55 'idle')) 73 $tree),
                (& $pass @((& $uE 'V' 71 'busy'), (& $uE 'N' 55 'busy')) 73 $tree),
                (& $pass @((& $uE 'V' 71 'idle'), (& $uE 'N' 55 'idle')) 73 $tree)) }
    }
    [ordered]@{ name = 'unread: one chat in two windows - the more urgent state, the first on a tie, in front by either'; input = [ordered]@{ kind = 'unread'; passes = @(
                (& $pass @((& $uE 'a' 71 'busy'), (& $uE 'a' 81 'waiting'), (& $uE 'b' 91 'Busy'), (& $uE 'b' 101 'busy')) 83 $tree),
                (& $pass @((& $uE 'a' 71 'idle'), (& $uE 'a' 81 'idle'), (& $uE 'b' 91 'idle'), (& $uE 'b' 101 'busy')) 83 $tree),
                (& $pass @((& $uE 'a' 71 'busy'), (& $uE 'a' 81 'busy'), (& $uE 'b' 91 'idle'), (& $uE 'b' 101 'idle')) 73 $tree),
                (& $pass @((& $uE 'a' 71 'idle'), (& $uE 'a' 81 'idle'), (& $uE 'b' 91 'idle'), (& $uE 'b' 101 'idle')) 73 $tree)) }
    }
    [ordered]@{ name = 'unread: session ids and states in any case, a status of no kind idle, in front not clearing, an open clearing'; input = [ordered]@{ kind = 'unread'; passes = @(
                (& $pass @((& $uE 'AbC' 71 'Busy' 'x1a'), (& $uE 'abc' 81 'idle')) 0 $tree),
                (& $pass @((& $uE 'abc' 71 'IDLE' 'x1a'), (& $uE 'AbC' 81 'Idle')) 0 $tree),
                (& $pass @((& $uE 'ABC' 71 'WAITING' 'X1A')) 72 $tree),
                (& $pass @((& $uE 'ABC' 71 $null 'x1A')) 72 $tree @('aBc')),
                (& $pass @((& $uE 'abc' 71 'weird' 'x1a')) 0 $tree),
                (& $pass @((& $uE 'abc' 71 'BUSY' 'x1a')) 0 $tree),
                (& $pass @((& $uE 'abc' 71 'Waiting?' 'x1a')) 0 $tree)) }
    }
    $odd = @(
        (& $tP 201 202 'node.exe'), (& $tP 202 201 'node.exe'),
        (& $tP 301 302 'Code - Insiders.exe'), (& $tP 302 303 'node.exe'), (& $tP 303 0 'x.exe'),
        (& $tP 401 402 'claude.exe'), (& $tP 402 403 'explorer.exe'), (& $tP 403 0 'wininit.exe'),
        (& $tP 501 502 'claude.exe' '2026-01-01T10:00:00Z'), (& $tP 502 503 'Code.exe'), (& $tP 503 504 'CODE.EXE' '2026-01-01T12:00:00Z'), (& $tP 504 0 'code.exe' '2026-01-01T11:00:00Z'),
        (& $tP 601 602 'claude'), (& $tP 602 603 'Codex.exe'), (& $tP 603 0 'Code.exe'),
        (& $tP 701 701 'claude.exe'),
        (& $tP 801 802 'claude.exe'), (& $tP 802 803 'a.exe'), (& $tP 803 804 'b.exe'), (& $tP 804 805 'c.exe'), (& $tP 805 806 'd.exe'), (& $tP 806 807 'e.exe'), (& $tP 807 0 'f.exe'))
    $oddLive = { param($st) @((& $uE 'p0' 0 $st), (& $uE 'neg' -5 $st), (& $uE 'loop' 201 $st), (& $uE 'ins' 301 $st), (& $uE 'exp' 401 $st 7 1772323200000),
            (& $uE 'code' 501 $st), (& $uE 'codex' 601 $st), (& $uE 'self' 701 $st), (& $uE 'six' 801 $st), (& $uE '' 801 $st)) }
    [ordered]@{ name = 'unread: chains - pid 0 and below, a loop, Insiders, explorer in lower case, Code past Code only, a younger Code, a parent its own, five hops'; input = [ordered]@{ kind = 'unread'; passes = @(
                (& $pass (& $oddLive 'busy') 999 $odd),
                (& $pass (& $oddLive 'idle') 999 $odd),
                (& $pass (& $oddLive 'busy') 503 $odd),
                (& $pass (& $oddLive 'idle') 503 $odd)) }
    }
    [ordered]@{ name = 'unread: idle on first sight unmarked, waiting keeps the dot, a session gone takes it, nothing live clears all'; input = [ordered]@{ kind = 'unread'; passes = @(
                (& $pass @((& $uE 'g1' 71 'busy'), (& $uE 'g2' 81 'idle'), (& $uE 'g3' 91 'waiting')) 0 $tree),
                (& $pass @((& $uE 'g1' 71 'idle'), (& $uE 'g2' 81 'idle'), (& $uE 'g3' 91 'waiting')) 0 $tree),
                (& $pass @((& $uE 'g1' 71 'waiting'), (& $uE 'g3' 91 'idle')) 0 $tree),
                (& $pass @((& $uE 'g3' 91 'idle')) 0 $tree),
                (& $pass @((& $uE 'g3' 91 'busy')) 0 $tree),
                (& $pass @((& $uE 'g3' 91 'idle')) 0 $tree),
                (& $pass @() 0 $tree)) }
    }
    $tb = { param($sid, $f) [ordered]@{ sessionId = $sid; front = $f } }
    $vw = { param($v, $w) @((& $uE 'V' 71 $v), (& $uE 'W' 81 $w)) }
    [ordered]@{ name = 'unread: a chat with a VS Code tab by its tab - another tab of its VS Code in front leaves it unseen, its tab coming to the front clears, staying there does not, either of two tabs in front spares it, no tab the program again'; input = [ordered]@{ kind = 'unread'; passes = @(
                (& $pass (& $vw 'busy' 'busy') 73 $tree @() @((& $tb 'v' $false))),
                (& $pass (& $vw 'idle' 'idle') 73 $tree @() @((& $tb 'v' $false))),
                (& $pass (& $vw 'idle' 'idle') 73 $tree @() @((& $tb 'v' $true))),
                (& $pass (& $vw 'idle' 'idle') 73 $tree @() @((& $tb 'v' $true)) @('V')),
                (& $pass (& $vw 'idle' 'idle') 73 $tree @() @((& $tb 'v' $true))),
                (& $pass (& $vw 'busy' 'idle') 0 $tree @() @((& $tb 'v' $false), (& $tb 'V' $true))),
                (& $pass (& $vw 'idle' 'idle') 0 $tree @() @((& $tb 'v' $false), (& $tb 'V' $true))),
                (& $pass (& $vw 'idle' 'idle') 73 $tree @() @()),
                (& $pass (& $vw 'busy' 'idle') 73 $tree @() @()),
                (& $pass (& $vw 'idle' 'idle') 73 $tree @() @())) }
    }
    [ordered]@{ name = 'unread: a dot set by hand on a chat only a tab holds stays while the tab does, in front or not, and goes with it'; input = [ordered]@{ kind = 'unread'; passes = @(
                (& $pass @() 0 $tree @() @((& $tb 't' $false)) @('t')),
                (& $pass @() 0 $tree @() @((& $tb 't' $false))),
                (& $pass @() 0 $tree @() @((& $tb 't' $true))),
                (& $pass @() 0 $tree @() @((& $tb 't' $true)) @('t')),
                (& $pass @() 0 $tree @() @((& $tb 't' $true))),
                (& $pass @() 0 $tree @() @())) }
    }

    # a tab whose label another open chat's has (shared) does not say what is in front: the chat's
    # program does; beside a sure tab, that tab; a dot set by hand stays while the shared tab does
    $th = { param($sid) [ordered]@{ sessionId = $sid; front = $false; shared = $true } }
    [ordered]@{ name = 'unread: a chat whose tab shares its label goes by its program - in front spares it, another does not; beside a sure tab, by that; a dot by hand stays while the tab does'; input = [ordered]@{ kind = 'unread'; passes = @(
                (& $pass (& $vw 'busy' 'busy') 73 $tree @() @((& $th 'v'), (& $th 'w'))),
                (& $pass (& $vw 'idle' 'idle') 73 $tree @() @((& $th 'v'), (& $th 'w'))),
                (& $pass (& $vw 'busy' 'idle') 73 $tree @() @((& $th 'v'), (& $tb 'v' $false))),
                (& $pass (& $vw 'idle' 'idle') 73 $tree @() @((& $th 'v'), (& $tb 'v' $false))),
                (& $pass @() 0 $tree @() @((& $th 't')) @('t')),
                (& $pass @() 0 $tree @() @((& $th 't'))),
                (& $pass @() 0 $tree @() @())) }
    }

    # --- hostfiles ----------------------------------------------------------
    $s1 = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c01'
    $s2 = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c02'
    $s3 = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c03'
    $s4 = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c04'
    $s5 = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c05'
    $s6 = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c06'
    $hs = 1772300000000
    $host1 = { param($id, $ms = $hs) [ordered]@{ pid = $id; startMs = $ms } }
    $wr = { param($n, $t) [ordered]@{ name = $n; text = $t } }
    $bom = ConvertTo-NvHex ([byte[]](@(0xEF, 0xBB, 0xBF, 0xEF, 0xBB, 0xBF) + @($script:NvUtf8.GetBytes("{`"window`":`"BOM`",`"tabs`":{`"sessionId`":`"$s3`",`"cwd`":`"c`",`"label`":`"single object`"}}"))))
    $u16 = ConvertTo-NvHex ([byte[]](@(0xFF, 0xFE) + @([Text.Encoding]::Unicode.GetBytes("{`"started`":$hs,`"window`":`"UTF-16`",`"tabs`":[{`"sessionId`":`"$s4`",`"label`":`"wide`"}]}"))))
    [ordered]@{ name = 'open tabs: one a session id, the first kept; BOMs; a gone window removed; mid-write skipped; only <digits>.json'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 2000), (& $host1 40), (& $host1 50), (& $host1 51), (& $host1 60), (& $host1 7), (& $host1 8), (& $host1 9), (& $host1 0))
                    write = @(
                        (& $wr '100.json' "{`"v`":1,`"pid`":100,`"started`":$hs,`"window`":`"Hospital beds`",`"tabs`":[{`"sessionId`":`"$s1`",`"cwd`":`"D:\\a`",`"label`":`"one`"},{`"sessionId`":`"$s1`",`"cwd`":`"x`",`"label`":`"dup in file`"},{`"sessionId`":`"not-a-sid`",`"label`":`"bad`"}]}"),
                        (& $wr '2000.json' "{`"started`":$hs,`"window`":`"Second`",`"tabs`":[{`"sessionId`":`"$($s1.ToUpperInvariant())`",`"label`":`"dup in case`"},{`"sessionId`":`"$s2`",`"cwd`":`"D:\\b`",`"label`":`"two`"}]}"),
                        (& $wr '30.json' "{`"window`":`"gone`",`"tabs`":[{`"sessionId`":`"$s6`"}]}"),
                        (& $wr '40.json' "{`"v`":1,`"tabs`":["),
                        [ordered]@{ name = '50.json'; hex = $bom },
                        [ordered]@{ name = '51.json'; hex = $u16 },
                        (& $wr '60.json' "{`"tabs`":[{`"sessionId`":`"$s5\n`",`"label`":`"a newline after`"},{`"sessionId`":`"------------------------------------`",`"label`":`"dashes`"},{`"sessionId`":`"$s5 `",`"label`":`"a space after`"}]}"),
                        (& $wr '7.JSON' '{"window":"","tabs":null}'),
                        (& $wr '8.json' "{`"window`":5,`"tabs`":[]}"),
                        (& $wr '9.json' "{`"window`":[1,2],`"tabs`":[[{`"sessionId`":`"$s6`"}],{`"sessionId`":`"$s6`",`"cwd`":12.5,`"label`":true}]}"),
                        (& $wr '0.json' "{`"tabs`":[{`"sessionId`":`"$s2`",`"label`":`"pid 0, second`"}]}"),
                        (& $wr 'NOTES.json' "{`"tabs`":[{`"sessionId`":`"$s6`"}]}"),
                        (& $wr 'x7.json' "{`"tabs`":[{`"sessionId`":`"$s6`"}]}"),
                        (& $wr '12.txt' "{`"tabs`":[{`"sessionId`":`"$s6`"}]}")) }) }
    }
    $askOf = { param($n) "{`"started`":$hs,`"window`":`"w$n`",`"asks`":[{`"id`":`"a$n`",`"state`":`"offered`",`"say`":`"`",`"text`":`"t`"}]}" }
    $askStarted = { param($n, $started) "{`"started`":$started,`"window`":`"w$n`",`"asks`":[{`"id`":`"a$n`"}]}" }
    [ordered]@{ name = 'reload asks: a pid reused at 299, 300 and 301 s apart, before and after; started 0, missing, text, huge, true, a fraction; a start unreadable, reused unless started is no number'; input = [ordered]@{ kind = 'hostfiles'; mode = 'reloads'; folder = $true; looks = @(
                [ordered]@{ atSec = 0
                    hosts = @((& $host1 11 ($hs + 299000)), (& $host1 12 ($hs + 300000)), (& $host1 13 ($hs + 301000)), (& $host1 14 ($hs - 301000)), (& $host1 15 ($hs + 9999999)),
                        (& $host1 16 ($hs + 9999999)), (& $host1 17 ($hs + 9999999)), (& $host1 18 ($hs + 301000)), (& $host1 19 ($hs + 9999999)), (& $host1 20 $null), (& $host1 21), (& $host1 22 ($hs + 300000)), (& $host1 23 ($hs + 300001)), (& $host1 24 $null))
                    write = @((& $wr '11.json' (& $askOf 11)), (& $wr '12.json' (& $askOf 12)), (& $wr '13.json' (& $askOf 13)), (& $wr '14.json' (& $askOf 14)),
                        (& $wr '15.json' (& $askStarted 15 0)), (& $wr '16.json' "{`"window`":`"w16`",`"asks`":[{`"id`":`"a16`"}]}"), (& $wr '17.json' (& $askStarted 17 '"abc"')),
                        (& $wr '18.json' (& $askStarted 18 "`"$hs`"")), (& $wr '19.json' (& $askStarted 19 '1e20')), (& $wr '20.json' (& $askOf 20)), (& $wr '21.json' (& $askStarted 21 'true')),
                        (& $wr '22.json' (& $askStarted 22 "$hs.6")), (& $wr '23.json' (& $askStarted 23 "$hs.4")), (& $wr '24.json' (& $askStarted 24 '"abc"'))) }) }
    }
    [ordered]@{ name = 'reload asks: one entry a window, its newest ask with an id, counted; asks as one object, empty, null or missing'; input = [ordered]@{ kind = 'hostfiles'; mode = 'reloads'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200), (& $host1 300), (& $host1 400), (& $host1 500), (& $host1 600), (& $host1 700))
                    write = @(
                        (& $wr '100.json' "{`"v`":1,`"pid`":100,`"started`":$hs,`"window`":`"Hospital beds`",`"asks`":[{`"id`":`"100-1-a`",`"state`":`"offered`",`"say`":`"it would stop 2 working chats`",`"text`":`"Reload now?`",`"at`":1},{`"id`":`"100-2-b`",`"state`":`"anyway`",`"say`":`"`",`"text`":`"Reload anyway?`"}]}"),
                        (& $wr '200.json' '{"asks":[{"state":"offered"},{"id":0},{"id":""},{"id":"0","state":"s0"},{"id":7,"say":3,"text":null},null,"str",[{"id":"inner"}]]}'),
                        (& $wr '300.json' '{"window":"one","asks":{"id":"single","state":"offered"}}'),
                        (& $wr '400.json' '{"window":"none","asks":[]}'),
                        (& $wr '500.json' '{"window":"null","asks":null}'),
                        (& $wr '600.json' '{"window":"missing"}'),
                        (& $wr '700.json' '{"window":null,"asks":[{"id":"x"}]}'),
                        (& $wr '800.json' '{"window":"dead","asks":[{"id":"y"}]}')) }) }
    }
    $tab1 = { param($label) "{`"started`":$hs,`"window`":`"W`",`"tabs`":[{`"sessionId`":`"$s1`",`"label`":`"$label`"}]}" }
    [ordered]@{ name = 'open tabs: a window looked for once in 10 s - gone at 9 s still listed, at 10 s removed'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100)); write = @((& $wr '100.json' (& $tab1 'one'))) },
                [ordered]@{ atSec = 9; hosts = @() },
                [ordered]@{ atSec = 10 }) }
    }
    [ordered]@{ name = 'open tabs: a text changed is parsed again and its window looked for at once'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200)); write = @((& $wr '100.json' (& $tab1 'one')), (& $wr '200.json' "{`"tabs`":[{`"sessionId`":`"$s2`"}]}")) },
                [ordered]@{ atSec = 1; write = @((& $wr '200.json' "{`"tabs`":[{`"sessionId`":`"$s2`",`"label`":`"renamed`"}]}")) },
                [ordered]@{ atSec = 2; hosts = @((& $host1 200)); write = @((& $wr '100.json' (& $tab1 'two'))) }) }
    }
    [ordered]@{ name = 'open tabs: the clock gone back looks again'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 20; hosts = @((& $host1 100)); write = @((& $wr '100.json' (& $tab1 'one'))) },
                [ordered]@{ atSec = 25; hosts = @() },
                [ordered]@{ atSec = 5 }) }
    }
    [ordered]@{ name = 'open tabs: mid-write, then whole - the next look has it; a gone window caught mid-write removed'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100)); write = @((& $wr '100.json' '{"tabs":['), (& $wr '300.json' '{"tabs":[')) },
                [ordered]@{ atSec = 1; write = @((& $wr '100.json' (& $tab1 'whole'))) },
                [ordered]@{ atSec = 2; hosts = @() },
                [ordered]@{ atSec = 3; write = @((& $wr '100.json' '')) },
                [ordered]@{ atSec = 4; write = @((& $wr '100.json' 'null')) }) }
    }
    [ordered]@{ name = 'open tabs: a name past an Int32 throws, after what came before it'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100)); write = @((& $wr '100.json' (& $tab1 'one')), (& $wr '30.json' (& $tab1 'gone')), (& $wr '99999999999.json' (& $tab1 'big'))) },
                [ordered]@{ atSec = 1; hosts = @() }) }
    }
    [ordered]@{ name = 'open tabs: no folder at all'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $false; looks = @([ordered]@{ atSec = 0 }) } }
    [ordered]@{ name = 'open tabs: front - true, false, missing, a string; a chat in two windows in front where its second tab is'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200))
                    write = @((& $wr '100.json' "{`"window`":`"A`",`"tabs`":[{`"sessionId`":`"$s1`",`"front`":false},{`"sessionId`":`"$s2`",`"front`":true},{`"sessionId`":`"$s3`"},{`"sessionId`":`"$s4`",`"front`":`"false`"}]}"),
                        (& $wr '200.json' "{`"window`":`"B`",`"tabs`":[{`"sessionId`":`"$($s1.ToUpperInvariant())`",`"front`":true},{`"sessionId`":`"$s2`",`"front`":false}]}")) }) }
    }
    # a job's watch tab (extension.js watchTabChats): provider, job, state, title and endedAt carried
    # through, each empty where the entry has none, endedAt only for a whole number; the first
    # entry of a session id keeps its own fields, a later watch tab of it adds none
    [ordered]@{ name = 'open tabs: a watch tab carries provider, job, state, title and endedAt; a string, a fraction, a bool or a null endedAt is none; a number as job; a Claude tab has none; the first of a session id keeps its fields'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200))
                    write = @((& $wr '100.json' "{`"window`":`"A`",`"tabs`":[{`"sessionId`":`"$s1`",`"cwd`":`"D:\\a`",`"label`":`"codex`",`"provider`":`"codex`",`"job`":`"j1`",`"state`":`"done`",`"title`":`"A title`",`"endedAt`":1772300000123},{`"sessionId`":`"$s2`",`"provider`":`"claude`",`"job`":`"j2`",`"state`":`"failed`",`"title`":`"`",`"endedAt`":`"1772300000123`"},{`"sessionId`":`"$s3`",`"provider`":`"codex`",`"job`":7,`"state`":`"cancelled`",`"endedAt`":12.5},{`"sessionId`":`"$s4`",`"provider`":`"codex`",`"job`":`"j4`",`"endedAt`":true},{`"sessionId`":`"$s5`",`"provider`":`"codex`",`"job`":`"j5`",`"state`":`"needs-input`",`"endedAt`":null},{`"sessionId`":`"$s6`",`"cwd`":`"D:\\six`",`"label`":`"plain Claude`"}]}"),
                        (& $wr '200.json' "{`"window`":`"B`",`"tabs`":[{`"sessionId`":`"$s6`",`"provider`":`"codex`",`"job`":`"j6`",`"state`":`"done`",`"title`":`"second`",`"endedAt`":5},{`"sessionId`":`"$s1`",`"provider`":`"codex`",`"job`":`"j7`",`"state`":`"failed`",`"title`":`"other`",`"endedAt`":6,`"front`":true}]}")) }) }
    }
    # a tab with no job takes the place of another window's watch tab of the chat, read first or
    # second, in front where either is; of two watch tabs the first stays
    [ordered]@{ name = 'open tabs: a plain tab over another window''s ended-job watch tab, read first or second, in front where either is; two watch tabs keep the first'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200))
                    write = @((& $wr '100.json' "{`"window`":`"A`",`"tabs`":[{`"sessionId`":`"$s1`",`"provider`":`"codex`",`"job`":`"j1`",`"state`":`"done`",`"endedAt`":5,`"front`":true},{`"sessionId`":`"$s2`",`"cwd`":`"D:\\two`",`"label`":`"plain first`"},{`"sessionId`":`"$s3`",`"provider`":`"codex`",`"job`":`"j3`",`"state`":`"done`"}]}"),
                        (& $wr '200.json' "{`"window`":`"B`",`"tabs`":[{`"sessionId`":`"$($s1.ToUpperInvariant())`",`"cwd`":`"D:\\one`",`"label`":`"plain second`"},{`"sessionId`":`"$s2`",`"provider`":`"codex`",`"job`":`"j2`",`"state`":`"failed`",`"endedAt`":6,`"front`":true},{`"sessionId`":`"$s3`",`"provider`":`"codex`",`"job`":`"j9`",`"state`":`"failed`"}]}")) }) }
    }
    [ordered]@{ name = 'open tabs: shared - true, false, missing; a chat in two windows is shared only where both say so'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200))
                    write = @((& $wr '100.json' "{`"window`":`"A`",`"tabs`":[{`"sessionId`":`"$s1`",`"shared`":true},{`"sessionId`":`"$s2`",`"shared`":true},{`"sessionId`":`"$s3`",`"shared`":false},{`"sessionId`":`"$s4`",`"shared`":true}]}"),
                        (& $wr '200.json' "{`"window`":`"B`",`"tabs`":[{`"sessionId`":`"$s1`",`"front`":true},{`"sessionId`":`"$s2`",`"shared`":true}]}")) }) }
    }
    [ordered]@{ name = 'open tabs: a file of a list, an empty list, a null; a comment and a trailing comma'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200), (& $host1 300), (& $host1 400), (& $host1 500), (& $host1 600))
                    write = @((& $wr '100.json' "[{`"window`":`"list`",`"tabs`":[{`"sessionId`":`"$s1`"}]}]"), (& $wr '200.json' '[]'), (& $wr '300.json' 'null'),
                        (& $wr '400.json' "{`"window`":`"commented`", // a comment`n`"tabs`":[{`"sessionId`":`"$s4`"}]}"),
                        (& $wr '500.json' "{`"window`":`"trailing`",`"tabs`":[{`"sessionId`":`"$s5`"},]}"),
                        (& $wr '600.json' "[{`"window`":`"two`",`"tabs`":[{`"sessionId`":`"$s6`"}]},2]")) }) }
    }
    # pwsh 7 makes a [datetime] of an ISO string, both of an escaped \/Date(ms)\/;
    # [string] then writes MM/dd/yyyy HH:mm:ss, and one out of range throws the read
    [ordered]@{ name = 'open tabs: dates as window, label and cwd; one out of range skips its file'; input = [ordered]@{ kind = 'hostfiles'; mode = 'tabs'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200), (& $host1 300))
                    write = @((& $wr '100.json' "{`"window`":`"2026-01-01T10:00:00`",`"tabs`":[{`"sessionId`":`"$s1`",`"label`":`"2026-07-01T12:00:00+00:00`",`"cwd`":`"\/Date(1772300000000)\/`"},{`"sessionId`":`"$s2`",`"label`":`"2026-07-01T12:00:00Z`",`"cwd`":`"/Date(0)/`"}]}"),
                        (& $wr '200.json' "{`"window`":`"9999-12-31T23:59:59-01:00`",`"tabs`":[{`"sessionId`":`"$s3`"}]}"),
                        (& $wr '300.json' "{`"window`":`"\/Date(999999999999999)\/`",`"tabs`":[{`"sessionId`":`"$s4`"}]}")) }) }
    }
    # the folders of a window (Read-ChatOpenWindows): the same files, read as the tabs are
    [ordered]@{ name = 'open windows: a file with no tabs gives its folders in order; a file with tabs and folders both; a gone window left out'; input = [ordered]@{ kind = 'hostfiles'; mode = 'windows'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200))
                    write = @(
                        (& $wr '100.json' "{`"v`":1,`"pid`":100,`"started`":$hs,`"window`":`"Empty`",`"folders`":[`"D:\\proj\\b`",`"D:\\proj\\a`"],`"tabs`":[]}"),
                        (& $wr '200.json' "{`"v`":1,`"pid`":200,`"started`":$hs,`"window`":`"Busy`",`"folders`":[`"E:\\c`"],`"tabs`":[{`"sessionId`":`"$s1`",`"cwd`":`"E:\\c`",`"label`":`"one`"}]}"),
                        (& $wr '300.json' "{`"window`":`"gone`",`"folders`":[`"F:\\gone`"],`"tabs`":[]}")) }) }
    }
    [ordered]@{ name = 'open windows: folders missing, null, empty or not a list give none; a list''s non-strings and empty strings are skipped'; input = [ordered]@{ kind = 'hostfiles'; mode = 'windows'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200), (& $host1 300), (& $host1 400), (& $host1 500), (& $host1 600), (& $host1 700), (& $host1 800), (& $host1 900))
                    write = @(
                        (& $wr '100.json' '{"window":"missing","tabs":[]}'),
                        (& $wr '200.json' '{"window":"null","folders":null,"tabs":[]}'),
                        (& $wr '300.json' '{"window":"string","folders":"D:\\one","tabs":[]}'),
                        (& $wr '400.json' '{"window":"object","folders":{"fsPath":"D:\\two"},"tabs":[]}'),
                        (& $wr '500.json' '{"window":"number","folders":5,"tabs":[]}'),
                        (& $wr '600.json' '{"window":"empty","folders":[],"tabs":[]}'),
                        (& $wr '700.json' '{"window":"mixed","folders":[5,null,"",{"a":1},["D:\\nested"],true,"D:\\kept","/","\\\\"],"tabs":[]}'),
                        (& $wr '800.json' '{"window":"one","folders":["D:\\solo"]}'),
                        (& $wr '900.json' '{"window":5,"folders":["D:\\five"]}')) }) }
    }
    [ordered]@{ name = 'open windows: a folder twice - slashes, case, a trailing slash - is one, the first file''s; within a file too'; input = [ordered]@{ kind = 'hostfiles'; mode = 'windows'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200), (& $host1 300))
                    write = @(
                        (& $wr '100.json' '{"window":"First","folders":["D:\\Proj\\App","D:/proj/app/","E:\\Other"],"tabs":[]}'),
                        (& $wr '200.json' '{"window":"Second","folders":["d:\\PROJ\\app\\\\","E:/other","\\\\srv\\Share\\X","//SRV/share/x/","\u00dcn\u00ef\\\u00c4","\u00fcn\u00ef/\u00e4","\u00c9COLE","\u00e9cole"],"tabs":[]}'),
                        (& $wr '300.json' '{"window":"Third","folders":["D:\\Proj\\App\\Sub","d:\\proj\\app"]}')) }) }
    }
    [ordered]@{ name = 'open windows: a window gone is left out once its look is due, the folder it held goes with it'; input = [ordered]@{ kind = 'hostfiles'; mode = 'windows'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200)); write = @((& $wr '100.json' '{"window":"A","folders":["D:\\x"]}'), (& $wr '200.json' '{"window":"B","folders":["D:\\x","D:\\y"]}')) },
                [ordered]@{ atSec = 9; hosts = @((& $host1 200)) },
                [ordered]@{ atSec = 10 }) }
    }
    [ordered]@{ name = 'open windows: no folder at all'; input = [ordered]@{ kind = 'hostfiles'; mode = 'windows'; folder = $false; looks = @([ordered]@{ atSec = 0 }) } }
    [ordered]@{ name = 'open windows: a name past an Int32 throws, after what came before it'; input = [ordered]@{ kind = 'hostfiles'; mode = 'windows'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100)); write = @((& $wr '100.json' '{"window":"A","folders":["D:\\x"]}'), (& $wr '99999999999.json' '{"window":"B","folders":["D:\\y"]}')) }) }
    }
    # pwsh 7 makes a [datetime] of an ISO string: [string] writes it MM/dd/yyyy HH:mm:ss
    [ordered]@{ name = 'open windows: dates as window and folder'; input = [ordered]@{ kind = 'hostfiles'; mode = 'windows'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100), (& $host1 200))
                    write = @((& $wr '100.json' '{"window":"2026-01-01T10:00:00","folders":["2026-07-01T12:00:00Z","\/Date(0)\/"]}'),
                        (& $wr '200.json' '{"window":"B","folders":["9999-12-31T23:59:59-01:00"]}')) }) }
    }
    [ordered]@{ name = 'reload asks: dates as window, id and say'; input = [ordered]@{ kind = 'hostfiles'; mode = 'reloads'; folder = $true; looks = @(
                [ordered]@{ atSec = 0; hosts = @((& $host1 100))
                    write = @((& $wr '100.json' "{`"window`":`"2026-01-01T10:00:00`",`"asks`":[{`"id`":`"2026-02-01T00:00:00Z`",`"state`":`"offered`",`"say`":`"\/Date(0)\/`",`"text`":`"2026-02-01T09:30:00.5+09:00`"}]}")) }) }
    }

    # --- reloads ------------------------------------------------------------
    $ra = { param($id, $procId = 4321, $win = 'Hospital beds', $say = 'it would stop 2 working chats') [ordered]@{ pid = $procId; window = $win; id = $id; state = 'offered'; say = $say; text = 'Reload?'; count = 1 } }
    [ordered]@{ name = 'reloads: read every 2 s; an ask shown 30 s from the pass that first had it; a new id its own 30 s; gone, forgotten'; input = [ordered]@{ kind = 'reloads'; passes = @(
                [ordered]@{ atSec = 0; reloads = @((& $ra 'k1')) },
                [ordered]@{ atSec = 1; reloads = @((& $ra 'k1'), (& $ra 'b1' 99 'Other' '')) },
                [ordered]@{ atSec = 2 },
                [ordered]@{ atSec = 29 },
                [ordered]@{ atSec = 30 },
                [ordered]@{ atSec = 31; reloads = @((& $ra 'b1' 99 'Other' ''), (& $ra 'k2')) },
                [ordered]@{ atSec = 33; reloads = @() },
                [ordered]@{ atSec = 35; reloads = @((& $ra 'k2')) }) }
    }
    [ordered]@{ name = 'reloads: answered here, left out 30 s, by a key in any case; one answered in the future kept'; input = [ordered]@{ kind = 'reloads'; passes = @(
                [ordered]@{ atSec = 0; reloads = @((& $ra 'k1')) },
                [ordered]@{ atSec = 4; answer = @([ordered]@{ key = '4321:K1'; agoSec = 0 }) },
                [ordered]@{ atSec = 10 },
                [ordered]@{ atSec = 20; reloads = @((& $ra 'k2')); answer = @([ordered]@{ key = '4321:k2'; agoSec = 29 }, [ordered]@{ key = '9:z'; agoSec = -100 }) },
                [ordered]@{ atSec = 21 },
                [ordered]@{ atSec = 34 }) }
    }
    [ordered]@{ name = 'reloads: the clock gone back reads again and sees anew'; input = [ordered]@{ kind = 'reloads'; passes = @(
                [ordered]@{ atSec = 100; reloads = @((& $ra 'k1')) },
                [ordered]@{ atSec = 50 },
                [ordered]@{ atSec = 51 },
                [ordered]@{ atSec = 79 },
                [ordered]@{ atSec = 80 }) }
    }
    [ordered]@{ name = 'reloads: a read that throws empties them and is logged'; input = [ordered]@{ kind = 'reloads'; passes = @(
                [ordered]@{ atSec = 0; reloads = @((& $ra 'k1')) },
                [ordered]@{ atSec = 2; reloads = 'throw' },
                [ordered]@{ atSec = 4; reloads = @((& $ra 'k1')) }) }
    }
    [ordered]@{ name = 'reloads: the notes'' words - no window, no why; keys one in two cases'; input = [ordered]@{ kind = 'reloads'; passes = @(
                [ordered]@{ atSec = 0; reloads = @((& $ra 'a' 1 '' ''), (& $ra 'b' 2 'W' ''), (& $ra 'c' 3 '' 'why'), (& $ra 'K1' 4), (& $ra 'k1' 4 'again' 'x')) },
                [ordered]@{ atSec = 2; reloads = @((& $ra 'k1' 4 'again' 'x')) }) }
    }

    # --- tabsDue ------------------------------------------------------------
    [ordered]@{ name = 'tabs: read every 2 s, again when the clock goes back, an error kept as open tabs'; input = [ordered]@{ kind = 'tabsDue'; passes = @(
                [ordered]@{ atSec = 0 }, [ordered]@{ atSec = 1 }, [ordered]@{ atSec = 2 }, [ordered]@{ atSec = 3.9 }, [ordered]@{ atSec = 4 },
                [ordered]@{ atSec = 1 }, [ordered]@{ atSec = 2; fail = $true }, [ordered]@{ atSec = 3; fail = $true }, [ordered]@{ atSec = 5 }) }
    }
} -Expect {
    param($In, $Name)
    $r = $null
    Use-NvTimeZone 'Korea Standard Time' {
        switch ([string]$In.kind) {
            'unread' { $script:OverlayUnreadOut = Invoke-NvOverlayUnreadMarks $In }
            'hostfiles' { $script:OverlayUnreadOut = Invoke-NvOverlayUnreadHostFiles $In $Name }
            'reloads' { $script:OverlayUnreadOut = Invoke-NvOverlayUnreadReloads $In }
            'tabsDue' { $script:OverlayUnreadOut = Invoke-NvOverlayUnreadTabsDue $In }
            default { throw "no kind '$($In.kind)'" }
        }
    }
    $r = $script:OverlayUnreadOut
    $script:OverlayUnreadOut = $null
    return , @($r)
}
