# tests/vectors/oracle/console.ps1: the WPF console's pure functions that the
# console vectors pin, FROZEN here when C5 (docs/console-slint-spec.md 9)
# removed src/console.ps1 with the WPF console. Each function is a verbatim
# copy of src/console.ps1 as v1.5.7 shipped it, the comment lines
# above it kept. They are the oracle of native/vectors/overlay-console.json
# (tests/vectors/overlay-console.ps1) and, for ConvertFrom-ChatConsoleWhen,
# of the When cases of native/vectors/jobs-create.json
# (tests/vectors/jobs-create.ps1); the Slint console answers them in
# native/overlay/src/console/model/ and chatq-core's `when`.
#
# This file is dot-sourced by the generators, after the tool is loaded. It
# is not edited: a change to a rule the Slint console follows is made in the
# Rust, and its case is a new case in the generator that pins it, answered
# by the Rust side alone (as 0.12.0 left the panel's -Frozen kinds). What
# they call outside this file is the tool's own code that stays (queue.ps1,
# overlay-data.ps1, auto-continue.ps1 and others); tests/sections/find-delete.ps1
# checks that this file defines every console function the generators call and
# that no src/ part defines one of them again.
#
# Save-ChatConsoleDraft and Restore-ChatConsoleDraft are here for
# tests/m9/console-loopback.ps1, not for a vector: the Slint console's state
# file and draft folder are held to what the WPF console wrote (a draft the
# last WPF console saved is still the next Slint console's to restore). Its
# loopback takes both from here by their syntax tree, with a stand-in $H
# whose mode is not 'console', so the branch of Save-ChatConsoleDraft that
# asks the WPF window's size (Get-ChatOverlayScale, [ChatOverlayNative], both
# gone with src/overlay-windows.ps1) is never taken.

function ConvertFrom-ChatConsoleWhen {
    <#
    The When choice to what a job holds. next: the front of the queue - not
    beside a run in progress: the watcher runs one job at a time (up to N,
    one per chat, with state.json's slots) - and a
    chat busy in VS Code looked at every 30 s. Called Now until 0.10.2,
    which read as the word "now" sent; 'now' is still read as next, from a
    draft kept then. turn: behind what is queued. at / in: -Value, as
    chatq -At 13:00 or -In 2h reads it. Send's alone: Continue and Continue
    all go ahead of the prompts waiting (Get-ChatqJobs). Pure.
    #>
    param([string]$When, [string]$Value)
    $ok = { param($nb, $first, $now) [pscustomobject]@{ Error = $null; NotBefore = $nb; First = $first; SendNow = $now } }
    switch ($When) {
        { $_ -in 'next', 'now' } { return & $ok $null $true $true }
        'turn' { return & $ok $null $false $false }
    }
    $v = ([string]$Value).Trim()
    $example = if ($When -eq 'at') { '13:00' } else { '90m, 2h or 1d' }
    if (-not $v) { return [pscustomobject]@{ Error = "give a time - $example"; NotBefore = $null; First = $false; SendNow = $false } }
    $t = try { if ($When -eq 'at') { ConvertFrom-ChatqWhen -At $v } else { ConvertFrom-ChatqWhen -In $v } } catch { $null }
    if (-not $t) { return [pscustomobject]@{ Error = "'$v' is not a time - $example"; NotBefore = $null; First = $false; SendNow = $false } }
    return & $ok $t $false $false
}

function Get-ChatConsoleBlockFrom {
    # Get-ChatConsoleBlock's reading, from what it was handed: the watcher's
    # blocks (a hashtable), the snapshot's usage, the collector's cut-off
    # chats and the clock. Pure, for the Slint console (vector kind block).
    param($Blocks, $Usage, $CutOff, [string]$Provider, [datetime]$Now)
    $p = if ($Provider) { $Provider } else { 'claude' }
    $now = $Now
    $b = $Blocks
    if ($b -and $b.Count) {
        foreach ($k in @($b.Keys)) {
            # Why: what the watcher kept of it - for a refused login, the CLI's words
            if (($k -eq $p -or $k -like "$p|*") -and $b[$k].Until) { return [pscustomobject]@{ Until = $b[$k].Until; Type = [string]$b[$k].Type; Why = [string]$b[$k].Source } }
        }
    }
    $name = if ($p -eq 'codex') { 'Codex' } elseif ($p -eq 'antigravity') { 'Antigravity' } else { 'Claude' }
    $u = @($Usage | Where-Object { $_ -and $_.provider -eq $name })[0]
    foreach ($w in @($u.windows)) {
        if (-not $w -or -not $w.limited -or -not $w.resetsAt) { continue }
        $until = [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$w.resetsAt).LocalDateTime
        if ($until -gt $now) { return [pscustomobject]@{ Until = $until; Type = [string]$w.label } }
    }
    if ($p -eq 'claude') {
        # one account, one limit: the chats it stopped wait for its latest reset
        $cut = @($CutOff | Where-Object { $_.Why -eq 'limit' -and $_.ResetsAt -and $_.ResetsAt -gt $now } | Sort-Object ResetsAt -Descending)[0]
        if ($cut) { return [pscustomobject]@{ Until = $cut.ResetsAt; Type = 'limit' } }
    }
    return $null
}

function Get-ChatConsoleChatList {
    # Get-ChatConsoleChatItems's reading, from what it was handed: the
    # snapshot's rows, the reset ask's chats (read only with the rows off),
    # the index's chats as the pool the wrapper sorted (@{ Row; When; Hay }
    # newest first, Hay the lowered title), the search and the collector's
    # per-chat text (-Text, by session id: where a row's file is when it
    # carries no path). Pure but for Get-ChatAge, which reads the clock. For
    # the Slint console (vector kind chatItems).
    param($Rows, $AskItems, [bool]$RowsOff, $Pool, [string]$Search, $Text)
    $cut = [System.Collections.Generic.List[object]]::new()
    $open = [System.Collections.Generic.List[object]]::new()
    $seen = @{}
    foreach ($r in @($Rows)) {
        if (-not $r -or $r.kind -notin 'session', 'cutoff' -or -not $r.sessionId) { continue }
        $path = if ($r.PSObject.Properties['path'] -and $r.path) { [string]$r.path } elseif ($Text[[string]$r.sessionId]) { [string]$Text[[string]$r.sessionId].Path } else { $null }
        $item = [pscustomobject]@{
            Key = "$($r.kind):$($r.sessionId)"; Kind = $(if ($r.status -eq 'cutoff') { 'cutoff' } else { 'open' }); Provider = 'claude'; Id = [string]$r.sessionId
            Title = [string]$r.title; Project = [string]$r.project; Cwd = [string]$r.cwd; Path = $path; State = [string]$r.stateText
            Status = [string]$r.status; Live = $(if ($r.kind -eq 'session') { [string]$r.chat } else { $null }); Row = $r
        }
        $seen[$item.Id] = $true
        if ($item.Kind -eq 'cutoff') { $cut.Add($item) } else { $open.Add($item) }
    }
    # The reset ask runs with overlay.cutOff off too, and its balloon says
    # "Click to see them" and opens this: with the rows off, its chats come
    # from the ask itself - else the list, its Leave them and Continue all,
    # would be empty. With them on, the ask's chats are rows already.
    foreach ($askItem in @(if ($RowsOff) { @($AskItems) })) {
        $id = [string](Get-ChatField $askItem 'Id')
        if (-not $id -or $seen[$id]) { continue }
        $words = try { Format-ChatOverlayCutOff $askItem } catch { 'cut off' }
        $cwd = [string](Get-ChatField $askItem 'Cwd')
        $leaf = if ($cwd) { Split-Path $cwd.TrimEnd('\', '/') -Leaf } else { '' }
        $title = Format-ChatTitle ([string](Get-ChatField $askItem 'Title')) 80
        $row = [pscustomobject]@{
            key = "c:$id"; kind = 'cutoff'; provider = 'claude'; status = 'cutoff'; chat = 'cutoff'; rank = 0.5; project = $leaf; title = $title
            prompt = $null; promptKind = $null; detail = $words; since = (ConvertTo-ChatOverlayMs (Get-ChatField $askItem 'At')); sessionId = $id; pids = @(); cwd = $cwd
            job = $null; order = 0; stateText = $words; path = [string](Get-ChatField $askItem 'Path'); where = ''; unread = $false
            resetsAt = (Get-ChatOverlayCutOffReset $askItem)
        }
        $cut.Add([pscustomobject]@{
                Key = "cutoff:$id"; Kind = 'cutoff'; Provider = 'claude'; Id = $id; Title = $title; Project = $leaf; Cwd = $cwd; Path = $row.path
                State = $words; Status = 'cutoff'; Live = $null; Row = $row
            })
        $seen[$id] = $true
    }
    # Each pass takes only the first 30 (50 when searching) of the pool that
    # are not listed above and that the search matches.
    $words = @(([string]$Search).ToLowerInvariant() -split '\s+' | Where-Object { $_ })
    $max = if ($words) { 50 } else { 30 }
    $recent = [System.Collections.Generic.List[object]]::new()
    foreach ($x in $Pool) {
        if ($recent.Count -ge $max) { break }
        $r = $x.Row
        if ($seen[[string]$r.Id]) { continue }
        $all = $true
        foreach ($w in $words) { if (-not $x.Hay.Contains($w)) { $all = $false; break } }
        if (-not $all) { continue }
        $state = "$($r.Provider)$(if ($x.When) { " $($script:ChatqDot) $(Get-ChatAge $x.When)" })"
        # the shape the panel's Recent rows have (Update-ChatOverlayRecent):
        # kind and status recent, so the builder draws it faint and compact
        $row = [pscustomobject]@{
            key = "recent:$($r.Id)"; kind = 'recent'; provider = [string]$r.Provider; status = 'recent'; rank = $null
            project = ''; title = [string]$r.Title; sessionId = [string]$r.Id; stateText = $state; prompt = $null
        }
        $recent.Add([pscustomobject]@{
                Key = "recent:$($r.Id)"; Kind = 'recent'; Provider = [string]$r.Provider; Id = [string]$r.Id; Title = [string]$r.Title
                Project = ''; Cwd = $null; Path = [string]$r.Path; State = $state; Status = 'recent'; Live = $null; Row = $row
            })
    }
    return [pscustomobject]@{ CutOff = $cut.ToArray(); Open = $open.ToArray(); Recent = $recent.ToArray() }
}

function Get-ChatConsoleHeaderText {
    # the header's line, from the snapshot's usage and counts: pure, so the
    # Slint console says it the same (vector kind header)
    param($Usage, $Counts)
    $bits = @()
    foreach ($u in @($Usage)) {
        if (-not $u) { continue }
        $bits += "$($u.provider) " + ((@($u.windows) | ForEach-Object { "$($_.label) $($_.percent)%" }) -join " $($script:ChatqDot) ")
    }
    # $n, not $c: PowerShell's names ignore case
    $n = $Counts
    if ($n) {
        $q = @()
        if ([int]$n.queued) { $q += "$([int]$n.queued) queued" }
        if ([int]$n.running) { $q += "$([int]$n.running) running" }
        if ($n.PSObject.Properties['cutOff'] -and [int]$n.cutOff) { $q += "$([int]$n.cutOff) cut off" }
        if ($q) { $bits += ($q -join ', ') }
    }
    return ($bits -join "    $($script:ChatqDot)    ")
}

function Get-ChatConsoleJobStatus {
    # a job's words at the right of the console's queue, and their colour
    param($Job, [string]$Eta, [datetime]$Now = (Get-Date))
    $at = { param($s) $d = ConvertTo-ChatqDate $s; if ($d) { Format-ChatOverlayWhen $d $Now } else { '' } }
    $why = if ($Job.result -and $Job.result.reason) { " - $($Job.result.reason)" } else { '' }
    switch ([string]$Job.state) {
        'queued' {
            $t = if (-not $Eta) { 'queued' } elseif ($Eta -match '^(\d|[A-Z][a-z]{2} \d)') { "sends $Eta" } else { $Eta }
            # the continue auto-continue queued says so (src/auto-continue.ps1)
            if (Get-ChatField $Job 'auto') { $t = "auto-continues $(if ($Eta) { $Eta } else { 'after the reset' })" }
            # held back by the watcher for a reason of its own: that reason,
            # in the panel's words - the details pane has no ETA to go by
            $wait = Format-ChatOverlayDeferral $Job $Now
            if ($wait) { $t = $wait }
            return [pscustomobject]@{ Text = $t; Tone = 'queued' }
        }
        'running' {
            # started with Ultracode, or at a session-only level, as the chat
            # had them (Format-ChatqRunCarry)
            $c = Format-ChatqRunCarry $Job
            $uc = if ($c) { ", $c" } else { '' }
            return [pscustomobject]@{ Text = "running since $(& $at $Job.startedAt)$uc"; Tone = 'running' }
        }
        'needs-input' { return [pscustomobject]@{ Text = "needs you$why"; Tone = 'waiting' } }
        'done' { return [pscustomobject]@{ Text = "done $(& $at $Job.endedAt)"; Tone = 'busy' } }
        'failed' { return [pscustomobject]@{ Text = "failed$why"; Tone = 'error' } }
        'skipped' { return [pscustomobject]@{ Text = "skipped$why"; Tone = 'faint' } }
    }
    return [pscustomobject]@{ Text = [string]$Job.state; Tone = 'dim' }
}

# Deferred: DEFERRED.md "A place of its own for the console"
function Get-ChatConsolePlacement {
    <#
    Where the console goes, all in screen pixels: grown from the panel's
    top-right corner (-Panel x y width height), its right edge and top held,
    at the size it was last left (-Saved w and h: in units, turned into this
    screen's pixels by -Scale, when Saved.units says so, else pixels as an
    older console-state.json kept them) or else -Width by -Height, never
    under -MinWidth by -MinHeight, and kept on -Area, the working area of
    the panel's screen - no bigger than it, and pushed left, or up, where
    it would run off. The minimum is the window's own, in this screen's
    pixels: an older size in pixels, saved on a screen at a lower scale,
    can be under it here, and the window, made bigger by Windows from its
    left edge, would no longer end at the panel's right. Pure.
    #>
    param([int[]]$Panel, $Saved, $Area, [double]$Width = 980, [double]$Height = 680, [double]$MinWidth = 0, [double]$MinHeight = 0, [double]$Scale = 1.0)
    $w = $Width
    $h = $Height
    if ($Saved -and [double]$Saved.w -ge 400 -and [double]$Saved.h -ge 300) {
        $k = if (Get-ChatField $Saved 'units') { $Scale } else { 1.0 }
        $w = [double]$Saved.w * $k; $h = [double]$Saved.h * $k
    }
    $w = [Math]::Max($w, $MinWidth)
    $h = [Math]::Max($h, $MinHeight)
    $w = [Math]::Min($w, [double]$Area.Width)
    $h = [Math]::Min($h, [double]$Area.Height)
    $x = [Math]::Max([double]$Area.X, [Math]::Min($Panel[0] + $Panel[2] - $w, $Area.X + $Area.Width - $w))
    $y = [Math]::Max([double]$Area.Y, [Math]::Min([double]$Panel[1], $Area.Y + $Area.Height - $h))
    return [pscustomobject]@{ X = [int][Math]::Round($x); Y = [int][Math]::Round($y); W = [int][Math]::Round($w); H = [int][Math]::Round($h) }
}

function Get-ChatConsoleRemoveStep {
    <#
    What a click on a job's Remove does, from -Since, the ms from the ask
    it answers to the click, both as the mouse had them - -1 for none:
    ask, a first click; double, the second half of a double-click, under
    0.4 s - no answer; remove, a later click while "sure?" shows; stale,
    an ask older than -Keep ms that no tick has put back yet (the window
    was busy): asked again, and said so. Pure.
    #>
    param([int64]$Since, [int64]$Keep = 5000)
    if ($Since -lt 0) { return 'ask' }
    if ($Since -lt 400) { return 'double' }
    if ($Since -gt $Keep + 2000) { return 'stale' }
    return 'remove'
}

function Get-ChatConsoleSendPreview {
    <#
    What Send will do, said before it is pressed. -Target: @{ Kind = chat |
    new; Live = busy | waiting | idle, or $null when no window has it;
    Provider = claude | codex, claude when missing }.
    -Plan: ConvertFrom-ChatConsoleWhen's answer. -Block: its provider's
    limit, @{ Until; Type }. -Ahead: jobs queued in front of it. -Running:
    the number of the job running now, 0 for none - the watcher runs one at
    a time, so even Next waits for it to end; with -Slots above 1 (the N the
    watcher runs with) it is the job the send waits for: the one running in
    its own chat, else the first once every slot is taken
    (Update-ChatConsolePreview). Pure.
    #>
    param($Target, $Plan, $Block, [int]$Ahead, [bool]$Watcher, [datetime]$Now = (Get-Date), [int]$Running = 0, [int]$Slots = 1)
    if (-not $Target) { return 'pick a chat on the left, or + New chat' }
    if ($Plan.Error) { return $Plan.Error }
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $bits = @()
    if ($Plan.NotBefore) { $bits += "sends $(Format-ChatOverlayWhen ([datetime]$Plan.NotBefore) $Now) at the earliest" }
    # a Codex outage waits on no status page, only on tries after 1, 2, 5,
    # 10, then every 15 minutes (Test-ChatqOutageOver)
    elseif ($Block -and $Block.Type -eq 'overloaded' -and [string](Get-ChatField $Target 'Provider') -eq 'codex') { $bits += 'Codex is overloaded - sends once a try gets through, after 1, 2, 5, 10, then every 15 min' }
    elseif ($Block -and $Block.Type -eq 'overloaded') { $bits += 'Claude is overloaded - sends once status.claude.com has it back' }
    # a refused login and a probe that failed hold the queue too, but no limit
    # is over at their time - the watcher only looks again then
    elseif ($Block -and $Block.Type -eq 'login needed') {
        $said = if ($Block.PSObject.Properties['Why'] -and $Block.Why -and $Block.Why -notin 'probe', 'run') { [string]$Block.Why } else { 'login refused' }
        $bits += "$said - log in or check the subscription; sends once the login works again, looked at every 15 min"
    }
    elseif ($Block -and $Block.Type -eq 'probe failed' -and $Block.Until) { $bits += "the limit could not be checked - looked at again $($Block.Until.ToString('HH:mm', $inv))" }
    elseif ($Block -and $Block.Until -and $Block.Until -gt $Now) { $bits += "limited until $($Block.Until.ToString('HH:mm', $inv)) - sends $($Block.Until.AddMinutes(1).ToString('HH:mm', $inv))" }
    elseif (-not $Plan.First -and $Ahead -gt 0) { $bits += "after the $Ahead queued ahead of it" }
    elseif ($Running) { $bits += "sends once #$Running, running now, ends - $(if ($Slots -ge 999) { 'one job per chat runs at a time' } elseif ($Slots -gt 1) { "up to $Slots jobs run at once, one per chat" } else { 'one job runs at a time' })" }
    else { $bits += 'sends within a few seconds' }
    if ($Target.Kind -eq 'new') { $bits += 'a new chat - a VS Code window on that folder is offered a reload to pick it up' }
    elseif ($Target.Live -in 'busy', 'waiting') { $bits += "that chat is working in VS Code - it goes once the chat is idle$(if ($Plan.SendNow) { ', looked at every 30 s' })" }
    elseif ($Target.Live -eq 'idle' -or $Target.Live -eq 'cutoff') { $bits += 'open in VS Code - reload that window to see the reply' }
    if (-not $Watcher) { $bits += 'the watcher starts for it' }
    return ($bits -join ' - ')
}

function Get-ChatConsoleSince {
    # ms from one tick count to a later one - the clock a mouse event's
    # Timestamp is on - across its wrap every 49.7 days. Pure.
    param([int64]$From, [int64]$To)
    $d = $To - $From
    if ($d -lt 0) { $d += 4294967296 }
    return $d
}

function Get-ChatConsoleWatchWord {
    # the watcher line's word: a start asked for, a watcher up, jobs waiting
    # with none, or nothing to do. Pure, for the Slint console (vector kind
    # watcher).
    param([bool]$Requesting, [bool]$Watcher, [bool]$Queued)
    if ($Requesting) { return 'starting the watcher...' }
    if ($Watcher) { return 'watcher running' }
    if ($Queued) { return 'watcher stopped - jobs wait' }
    return 'watcher idle'
}

# Deferred: DEFERRED.md "A place of its own for the console"
function Read-ChatConsoleState {
    # console-state.json: its size and the draft (`max` is always written false)
    # - what was being written, to which chat, with which files - so a
    # restart keeps it. Where it was is an older console's, a window of its
    # own: where it goes comes from the panel now. units: w and h are in
    # WPF's units (Save-ChatConsoleDraft); an older file, without it, has
    # them in pixels, and they are taken as pixels until it is saved again.
    $s = Read-ChatqJson $script:ChatConsoleStatePath
    if (-not $s) { $s = [pscustomobject]@{} }
    foreach ($k in 'x', 'y') { if ($s.PSObject.Properties[$k]) { $s.PSObject.Properties.Remove($k) } }
    foreach ($k in 'w', 'h', 'draft') { if (-not $s.PSObject.Properties[$k]) { Set-ChatqProp $s $k $null } }
    foreach ($k in 'max', 'units') { Set-ChatqProp $s $k ([bool]$(if ($s.PSObject.Properties[$k]) { $s.$k })) }
    foreach ($k in @(@('left', 300), @('queue', 230))) { if (-not $s.PSObject.Properties[$k[0]]) { Set-ChatqProp $s $k[0] $k[1] } }
    if (-not $s.PSObject.Properties['folders']) { Set-ChatqProp $s 'folders' @() }
    return $s
}

function Select-ChatConsoleChats {
    # every word typed, anywhere in the title or the project, in any case
    param([object[]]$Chats, [string]$Search, [int]$Max = 0)
    $words = @(([string]$Search).ToLowerInvariant() -split '\s+' | Where-Object { $_ })
    $out = @(foreach ($c in @($Chats)) {
            if (-not $c) { continue }
            $hay = "$($c.Title) $($c.Project)".ToLowerInvariant()
            $all = $true
            foreach ($w in $words) { if (-not $hay.Contains($w)) { $all = $false; break } }
            if ($all) { $c }
        })
    if ($Max -gt 0) { $out = @($out | Select-Object -First $Max) }
    return $out
}

function Save-ChatConsoleDraft {
    # its size and what is being written, for the next time it opens -
    # after a restart too
    param($H)
    $C = $H.Con
    if (-not $C) { return }
    try {
        $s = $C.State
        # Its size in WPF's units, while it shows and is not minimized or
        # maximized by Windows - either keeps the last. Always saved as not
        # maximized: it has no Maximize, and a file saved maximized opens
        # at its size (Enter-ChatOverlayConsoleMode). Units, not pixels: a console sized on a 150% screen holds
        # as much on a 100% one (Get-ChatConsolePlacement). Not where it is:
        # it grows from the panel's corner each time.
        if ($H.Mode -eq 'console') {
            $s.max = $false
            if ($C.Win.WindowState -eq [System.Windows.WindowState]::Normal) {
                $r = [ChatOverlayNative]::GetRect($C.Hwnd)
                if ($r -and $r[2] -gt 0 -and $r[3] -gt 0) {
                    $px = Get-ChatOverlayScale $H $r -Device
                    $s.w = [Math]::Round($r[2] / $px)
                    $s.h = [Math]::Round($r[3] / $px)
                    $s.units = $true
                }
            }
        }
        if ($C.LeftCol -and $C.LeftCol.ActualWidth -gt 0) { $s.left = [Math]::Round($C.LeftCol.ActualWidth) }
        if ($C.QueueRow -and $C.QueueRow.ActualHeight -gt 0) { $s.queue = [Math]::Round($C.QueueRow.ActualHeight) }
        $t = $C.Target
        $s.draft = [pscustomobject]@{
            target = $(if ($t) { [pscustomobject]@{ Kind = $t.Kind; Id = $t.Id; Provider = $t.Provider; Title = $t.Title; Project = $t.Project; Cwd = $t.Cwd; Path = $t.Path } } else { $null })
            text = $(if ($C.Prompt) { $C.Prompt.Text } else { $C.Text })
            files = @($C.Staged | Where-Object { -not $_.Error -and -not $_.Task } | ForEach-Object { [pscustomobject]@{ Name = $_.Name; Path = $_.Path; Dir = $_.Dir; Size = $_.Size } })
            when = $C.When; whenValue = $(if ($C.WhenBox) { $C.WhenBox.Text } else { $C.WhenValue }); mode = $C.Mode; model = $C.Model; sandbox = $C.Sandbox
            newCwd = $(if ($C.FolderBox) { $C.FolderBox.Text } else { $C.NewCwd }); newName = $(if ($C.NameBox) { $C.NameBox.Text } else { $C.NewName })
        }
        New-ChatqDir $script:ChatqData
        Save-ChatqJson $script:ChatConsoleStatePath $s
        $C.Dirty = $null
    }
    catch { Write-ChatOverlayLog "console state: $($_.Exception.Message)" }
}

function Restore-ChatConsoleDraft {
    # the draft console-state.json kept; staged files it no longer names -
    # left by a crash, or sent - are swept from data/console/draft
    param($H)
    $C = $H.Con
    $d = $C.State.draft
    $keep = @{}
    if ($d) {
        if ($d.target) { $C.Target = @{ Kind = $d.target.Kind; Id = $d.target.Id; Provider = $d.target.Provider; Title = $d.target.Title; Project = $d.target.Project; Cwd = $d.target.Cwd; Path = $d.target.Path; Live = $null } }
        $C.Text = [string]$d.text
        foreach ($f in @($d.files)) {
            if ($f -and $f.Path -and (Test-Path -LiteralPath $f.Path)) {
                $C.Staged.Add(@{ Name = $f.Name; Path = $f.Path; Dir = $f.Dir; Size = [int64]$f.Size; Task = $null; Error = $null })
                $keep[([string]$f.Dir).ToLowerInvariant()] = $true
            }
        }
        # 'now' is a draft from before Next had its name
        if ($d.when) { $C.When = if ([string]$d.when -eq 'now') { 'next' } else { [string]$d.when } }
        $C.WhenValue = [string]$d.whenValue
        $C.Mode = [string]$d.mode
        $C.Model = [string]$d.model
        # a draft from before the Sandbox chips has none
        $C.Sandbox = [string](Get-ChatField $d 'sandbox')
        $C.NewCwd = [string]$d.newCwd
        $C.NewName = [string]$d.newName
    }
    if (Test-Path -LiteralPath $script:ChatConsoleDraftDir) {
        foreach ($x in @(Get-ChildItem -LiteralPath $script:ChatConsoleDraftDir -Directory -EA SilentlyContinue)) {
            if (-not $keep[$x.FullName.ToLowerInvariant()]) { Remove-Item -LiteralPath $x.FullName -Recurse -Force -EA SilentlyContinue }
        }
    }
}

# --- the helpers the loopback takes beside them -------------------------------
# src/ parts removed with the PowerShell engine: each body as it was at
# cfb62ea7, under the part named above it.

# src/live-chats.ps1
function Get-ChatField {
    # a property that may be missing, read without tripping StrictMode
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $null }
    if ($Object -is [System.Collections.IDictionary]) { return $Object[$Name] }
    $p = $Object.PSObject.Properties[$Name]
    if ($p) { return $p.Value }
    return $null
}

# src/alerts.ps1
function Set-ChatqProp {
    # ConvertFrom-Json objects only take assignment to properties they have
    param($Object, [string]$Name, $Value)
    if ($Object.PSObject.Properties[$Name]) { $Object.$Name = $Value }
    else { $Object | Add-Member -NotePropertyName $Name -NotePropertyValue $Value -Force }
}

# src/queue.ps1
function New-ChatqDir {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { New-Item -ItemType Directory -Path $Path -Force | Out-Null }
}

# src/queue.ps1
function Read-ChatqJson {
    param([string]$Path)
    for ($try = 1; $try -le 3; $try++) {
        try {
            if (-not (Test-Path -LiteralPath $Path)) { return $null }
            return (Get-Content -LiteralPath $Path -Raw -Encoding UTF8 | ConvertFrom-Json)
        }
        catch { Start-Sleep -Milliseconds 100 }
    }
    return $null
}

# src/queue.ps1
function Save-ChatqText {
    # UTF-8 without a BOM, written aside and swapped in, so a reader - the
    # watcher, the board preview - never sees half a file. -Private, for a
    # file that holds a key or a topic: off Windows the copy aside is made the
    # owner's alone before a byte goes in (fsx::save_private, chatq-core)
    param([string]$Path, [string]$Text, [switch]$Private)
    New-ChatqDir (Split-Path $Path -Parent)
    $tmp = "$Path.tmp"
    $enc = New-Object System.Text.UTF8Encoding $false
    for ($try = 1; $try -le 5; $try++) {
        try {
            if ($Private -and -not $script:ChatqIsWindows) {
                if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force }
                [System.IO.File]::Create($tmp).Dispose()
                try { & chmod 600 $tmp } catch {}
            }
            [System.IO.File]::WriteAllText($tmp, $Text, $enc)
            # [NullString]::Value, not $null: PowerShell hands $null to a .NET
            # string parameter as "", and "" is not a legal backup path
            if (Test-Path -LiteralPath $Path) { [System.IO.File]::Replace($tmp, $Path, [NullString]::Value) }
            else { [System.IO.File]::Move($tmp, $Path) }
            return
        }
        catch {
            if ($try -eq 5) { throw }
            Start-Sleep -Milliseconds (100 * $try)
        }
    }
}

# src/queue.ps1
function Save-ChatqJson {
    param([string]$Path, $Object, [switch]$Private)
    Save-ChatqText $Path ($Object | ConvertTo-Json -Depth 8) -Private:$Private
}
