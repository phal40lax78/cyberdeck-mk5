# tests/vectors/overlay-panel.ps1: native/vectors/overlay-panel.json, the
# WPF overlay's rules that the Slint panel ports (native/overlay/src/model.rs
# answer reads it): what a row's chip offers and when it shows, where the
# chip, the card and the bar of buttons go, how a drag of an edge counts
# rows, a marker's and the folded line's words, a row's clock, the hotkey's
# parse and the window an open brings forward. input.kind names the
# function; the answer is what it answers, in the shape model.rs writes it.
# Times are epoch ms, said in UTC. The function that draws
# (Add-ChatOverlayNotice) is stood in for in the Expect block, so what its
# callers hand it is pinned, not WPF.
# The kinds in -Frozen (the chip's target, bookkeeping and press, its layout,
# when the bar of buttons shows, the full screen's states, the card's side,
# place, rows and words, the folded line, the unlocked hint) lost their
# PowerShell with the WPF panel: their cases stay in the file as they are,
# for model.rs, and no case here makes them.

# The oracle: the WPF panel's pure functions, frozen when src/overlay-windows.ps1 went (C5)
. (Join-Path $PSScriptRoot 'oracle\panel.ps1')

function Get-NvOverlayPanelMs([string]$At) {
    return [DateTimeOffset]::Parse($At, $script:NvInv).ToUnixTimeMilliseconds()
}

function ConvertTo-NvOverlayPanelTime($Ms) {
    # an epoch ms as the UTC [datetime] the chip's functions take
    if ($null -eq $Ms) { return $null }
    return [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$Ms).UtcDateTime
}

function ConvertFrom-NvOverlayPanelTime($When) {
    if ($null -eq $When) { return $null }
    return [int64]([datetime]$When - [datetime]::new(1970, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)).TotalMilliseconds
}

function ConvertTo-NvOverlayPanelPair($P) {
    # a chip part's offset in its window, or null
    if ($null -eq $P) { return $null }
    return , @([int]$P[0], [int]$P[1])
}

function Join-NvOverlayPanelFields($Base, $Fields) {
    # $Base's keys, then $Fields' over them, as a new [ordered]
    $o = [ordered]@{}
    foreach ($k in @($Base.Keys)) { $o[$k] = $Base[$k] }
    if ($Fields) { foreach ($k in @($Fields.Keys)) { $o[$k] = $Fields[$k] } }
    return $o
}

function New-NvOverlayPanelCase([string]$Kind, [string]$Label, $Fields) {
    return [ordered]@{ name = "$Kind $Label"; input = (Join-NvOverlayPanelFields ([ordered]@{ kind = $Kind }) $Fields) }
}

Register-NvVector -Name 'overlay-panel' -About "The WPF overlay's panel rules the Slint panel ports (native/overlay/src/model.rs): the chip's actions, target and bookkeeping, where the chip, the card and the bar of buttons go, a drag's rows, the head's markers, the folded line, a row's clock and words, the hotkey's parse, the window an open raises; input.kind names the function, times are epoch ms in UTC" -Cases {
    $now = Get-NvOverlayPanelMs '2026-10-15T03:00:00Z'
    $guid = '0b9c6a7e-1f2d-4c3b-8a9e-5d6f7a8b9c0d'
    $scr = [ordered]@{ X = 0; Y = 0; Width = 1920; Height = 1040 }
    $sep = " $([char]0x00B7) "
    $vsc = 'Visual Studio Code'
    # --- words --------------------------------------------------------------
    New-NvOverlayPanelCase 'title' 'empty' ([ordered]@{ text = ''; width = 60 })
    New-NvOverlayPanelCase 'title' 'white space folded' ([ordered]@{ text = "  fix`tthe   build  "; width = 60 })
    New-NvOverlayPanelCase 'title' 'cut at the width' ([ordered]@{ text = 'abcdefghij'; width = 5 })
    New-NvOverlayPanelCase 'title' 'cut, its end trimmed' ([ordered]@{ text = 'abcd efgh'; width = 5 })
    New-NvOverlayPanelCase 'title' 'the width exactly' ([ordered]@{ text = 'abcde'; width = 5 })
    $smile = [string][char]0xD83D + [string][char]0xDE00
    New-NvOverlayPanelCase 'limit' 'short enough' ([ordered]@{ text = 'abc'; max = 5; ellipsis = $false })
    New-NvOverlayPanelCase 'limit' 'cut' ([ordered]@{ text = 'abcdef'; max = 4; ellipsis = $false })
    New-NvOverlayPanelCase 'limit' 'cut with an ellipsis' ([ordered]@{ text = 'abc def'; max = 5; ellipsis = $true })
    New-NvOverlayPanelCase 'limit' 'max 1 with an ellipsis' ([ordered]@{ text = 'abc'; max = 1; ellipsis = $true })
    New-NvOverlayPanelCase 'limit' 'max 0 with an ellipsis' ([ordered]@{ text = 'abc'; max = 0; ellipsis = $true })
    New-NvOverlayPanelCase 'limit' 'never between an emoji''s halves' ([ordered]@{ text = "ab$($smile)cd"; max = 3; ellipsis = $false })
    New-NvOverlayPanelCase 'limit' 'an emoji whole before the ellipsis' ([ordered]@{ text = "ab$($smile)cd"; max = 5; ellipsis = $true })
    New-NvOverlayPanelCase 'autoTitle' 'short enough' ([ordered]@{ text = 'fix the build'; max = 40 })
    New-NvOverlayPanelCase 'autoTitle' 'cut to 40' ([ordered]@{ text = ('x' * 45); max = 40 })
    New-NvOverlayPanelCase 'autoTitle' '40 exactly' ([ordered]@{ text = ('y' * 40); max = 40 })
    # --- the reset ask and a reload's ---------------------------------------
    foreach ($p in @(
            @('the limit, no time', [ordered]@{ count = 2; restart = 0 }),
            @('the limit at a time today', [ordered]@{ count = 2; restart = 0; resetsAt = ($now + 7200000) }),
            @('the limit on another day', [ordered]@{ count = 1; restart = 0; resetsAt = ($now + 172800000) }),
            @('the limit, its time passed', [ordered]@{ count = 1; restart = 0; resetsAt = ($now - 3600000) }),
            @('a reset of 0 says no time', [ordered]@{ count = 1; resetsAt = 0 }),
            @('a restart alone', [ordered]@{ count = 2; restart = 2; cause = 'oom' }),
            @('a restart, no cause', [ordered]@{ count = 1; restart = 1 }),
            @('both, a crash', [ordered]@{ count = 3; restart = 1; cause = 'crash'; resetsAt = ($now + 3600000) }),
            @('counts as strings', [ordered]@{ count = '2'; restart = '1'; cause = 'OOM' }))) {
        New-NvOverlayPanelCase 'askHead' $p[0] ([ordered]@{ ask = $p[1]; now = $now })
    }
    foreach ($p in @(@('one', [ordered]@{ count = 1 }), @('three, one a restart', [ordered]@{ count = 3; restart = 1 }), @('two restarts', [ordered]@{ count = 2; restart = 2 }))) {
        New-NvOverlayPanelCase 'askCount' $p[0] ([ordered]@{ ask = $p[1] })
        New-NvOverlayPanelCase 'askLeave' $p[0] ([ordered]@{ ask = $p[1] })
    }
    New-NvOverlayPanelCase 'reloadText' 'a window and why' ([ordered]@{ reload = [ordered]@{ window = 'proj'; say = 'an extension changed' } })
    New-NvOverlayPanelCase 'reloadText' 'neither' ([ordered]@{ reload = [ordered]@{ pid = 5 } })
    # --- the chip -----------------------------------------------------------
    $open = [ordered]@{ kind = 'session'; provider = 'claude'; sessionId = $guid; cwd = 'C:\work\proj'; status = 'idle'; where = 'vscode'; title = 'fix the build' }
    foreach ($p in @(
            @('a reload ask', [ordered]@{ kind = 'reload'; window = 'proj'; state = 'ask'; pid = 7 }),
            @('a reload that stops a chat', [ordered]@{ kind = 'reload'; state = 'anyway' }),
            @('the limit''s ask', [ordered]@{ kind = 'ask'; count = 2; restart = 0; titles = @('fix the build', 'write the docs') }),
            @('a restart''s ask', [ordered]@{ kind = 'ask'; count = 1; restart = 1; titles = @('fix the build') }),
            @('an ask of both, no titles', [ordered]@{ kind = 'ask'; count = 3; restart = 1; titles = @() }),
            @('the limit''s ask, three slots, two chats: both at once', [ordered]@{ kind = 'ask'; count = 2; restart = 0; titles = @('fix the build', 'write the docs'); slots = 3 }),
            @('the limit''s ask, three slots, five chats: three at a time', [ordered]@{ kind = 'ask'; count = 5; restart = 0; titles = @('a', 'b', 'c', 'd', 'e'); slots = 3 }),
            @('a restart''s ask, eight slots, one chat: one at a time', [ordered]@{ kind = 'ask'; count = 1; restart = 1; titles = @('fix the build'); slots = 8 }),
            @('an ask with slots 1: as it was', [ordered]@{ kind = 'ask'; count = 2; restart = 0; titles = @('fix the build', 'write the docs'); slots = 1 }),
            @('an open chat', $open),
            @('a chat at work', (Join-NvOverlayPanelFields $open ([ordered]@{ status = 'busy' }))),
            @('a chat in a terminal', (Join-NvOverlayPanelFields $open ([ordered]@{ where = 'terminal' }))),
            @('a chat whose job runs', (Join-NvOverlayPanelFields $open ([ordered]@{ job = [ordered]@{ state = 'running' } }))),
            @('a job queued, not running', (Join-NvOverlayPanelFields $open ([ordered]@{ job = [ordered]@{ state = 'queued' } }))),
            @('a cut-off armed to continue', (Join-NvOverlayPanelFields $open ([ordered]@{ kind = 'cutoff'; status = 'cutoff'; auto = [ordered]@{ state = 'armed'; long = 'Continues at 13:00' } }))),
            @('a 529 due, no folder', [ordered]@{ kind = 'cutoff'; provider = 'claude'; sessionId = $guid; title = ('z' * 50); auto = [ordered]@{ state = 'due'; cutWhy = 'overloaded' } }),
            @('a cut-off with auto off', (Join-NvOverlayPanelFields $open ([ordered]@{ kind = 'cutoff'; auto = [ordered]@{ state = 'off' } }))),
            @('a 529 ready', [ordered]@{ kind = 'cutoff'; title = 'x'; auto = [ordered]@{ state = 'Ready'; cutWhy = 'overloaded'; long = 'Claude was overloaded' } }),
            @('a continue running', (Join-NvOverlayPanelFields $open ([ordered]@{ kind = 'cutoff'; auto = [ordered]@{ state = 'running' } }))),
            @('a Codex chat', (Join-NvOverlayPanelFields $open ([ordered]@{ provider = 'codex' }))),
            @('an id that is not one', (Join-NvOverlayPanelFields $open ([ordered]@{ sessionId = 'abc' }))),
            @('no row', $null))) {
        New-NvOverlayPanelCase 'chipActions' $p[0] ([ordered]@{ row = $p[1] })
    }
    New-NvOverlayPanelCase 'openable' 'an upper-case id, Claude' ([ordered]@{ row = (Join-NvOverlayPanelFields $open ([ordered]@{ provider = 'Claude'; sessionId = $guid.ToUpperInvariant() })) })
    New-NvOverlayPanelCase 'openable' 'no folder' ([ordered]@{ row = (Join-NvOverlayPanelFields $open ([ordered]@{ cwd = '' })) })
    New-NvOverlayPanelCase 'openable' 'an id in braces' ([ordered]@{ row = (Join-NvOverlayPanelFields $open ([ordered]@{ sessionId = "{$guid}" })) })
    New-NvOverlayPanelCase 'openable' 'a Codex chat''s ended job, by its watch tab' ([ordered]@{ row = [ordered]@{ kind = 'session'; provider = 'codex'; sessionId = $guid; cwd = 'C:\work\proj'; watchJob = 'j1' } })
    New-NvOverlayPanelCase 'openable' 'a Codex chat with no watch job' ([ordered]@{ row = [ordered]@{ kind = 'session'; provider = 'codex'; sessionId = $guid; cwd = 'C:\work\proj'; watchJob = '' } })
    foreach ($p in @(
            @('a Codex chat at rest', [ordered]@{ kind = 'session'; provider = 'codex'; status = 'idle'; where = 'vscode' }),
            @('a Claude chat at rest', [ordered]@{ kind = 'session'; provider = 'claude'; status = 'idle'; where = 'vscode' }),
            @('waiting', [ordered]@{ kind = 'session'; status = 'waiting' }),
            @('a queued prompt''s run', [ordered]@{ kind = 'session'; status = 'idle'; where = 'run' }),
            @('a job', [ordered]@{ kind = 'job'; status = 'busy' }),
            @('idle in VS Code', [ordered]@{ kind = 'Session'; status = 'Idle'; where = 'vscode' }),
            @('busy, any case', [ordered]@{ kind = 'session'; status = 'BUSY' }))) {
        New-NvOverlayPanelCase 'deletable' $p[0] ([ordered]@{ row = $p[1] })
    }
    foreach ($p in @(
            @('the second click', 's:1', ($now - 1000), 's:1'),
            @('4 s on', 's:1', ($now - 4000), 's:1'),
            @('another row', 's:1', ($now - 1000), 's:2'),
            @('never armed', 's:1', $null, 's:1'),
            @('no key armed', '', ($now - 1000), ''),
            @('a key in another case', 'S:1', ($now - 1000), 's:1'))) {
        New-NvOverlayPanelCase 'deleteArmed' $p[0] ([ordered]@{ armedKey = $p[1]; armedAt = $p[2]; key = $p[3]; now = $now })
    }
    # --- where the bar goes -------------------------------------------------
    $short = [ordered]@{ X = 0; Y = 0; Width = 1920; Height = 400 }
    $ctl = [ordered]@{ panel = @(1500, 100, 300, 600); size = @(200, 30); screen = $scr; gap = 4; prefer = 'above'; bar = 22; box = 0; inset = 4; indent = 8 }
    foreach ($p in @(
            @('the box shut', [ordered]@{}),
            @('the box above', [ordered]@{ panel = @(1500, 400, 300, 600); box = 200 }),
            @('no room above: below', [ordered]@{ box = 200 }),
            @('below, as it was', [ordered]@{ panel = @(1500, 400, 300, 600); box = 200; prefer = 'below' }),
            @('below wanted, no room', [ordered]@{ panel = @(1500, 900, 300, 100); box = 300; prefer = 'below' }),
            @('room on neither side: the more', [ordered]@{ panel = @(1500, 150, 300, 200); box = 300; screen = $short }),
            @('room on neither side: above', [ordered]@{ panel = @(1500, 250, 300, 100); box = 300; screen = $short }),
            @('wider than the room to the left', [ordered]@{ panel = @(0, 100, 150, 600); size = @(250, 30) }),
            @('a screen left of the main', [ordered]@{ panel = @(-1700, 300, 300, 600); size = @(260, 30); box = 150; screen = [ordered]@{ X = -1920; Y = 0; Width = 1920; Height = 1040 } }))) {
        New-NvOverlayPanelCase 'controlsPlace' $p[0] (Join-NvOverlayPanelFields $ctl $p[1])
    }
    # --- a drag of an edge, the height cap, the panel's place ----------------
    $drag = [ordered]@{ rows = 1; dy = 0; rowHeight = 0; scale = 1; collapsed = $false; kept = 0; edge = 's'; open = 30
        recentDrawn = 0; recentPool = 0; recentKept = -1; recentHeight = 0; headHeight = 0
    }
    foreach ($p in @(
            @('the foot down two rows', [ordered]@{ rows = 3; dy = 90; rowHeight = 42; open = 10 }),
            @('the top up two rows', [ordered]@{ rows = 3; dy = -90; rowHeight = 42; open = 10; edge = 'n' }),
            @('the top down takes them', [ordered]@{ rows = 4; dy = 90; rowHeight = 42; open = 10; edge = 'n' }),
            @('within the first row', [ordered]@{ rows = 3; dy = 30; rowHeight = 42; open = 10 }),
            @('no travel keeps the saved', [ordered]@{ rows = 3; dy = 10; rowHeight = 42; kept = 8; open = 3 }),
            @('outward never under the saved', [ordered]@{ rows = 3; dy = 90; rowHeight = 42; kept = 8; open = 4 }),
            @('inward from the saved', [ordered]@{ rows = 3; dy = -50; rowHeight = 42; kept = 8; open = 3 }),
            @('past the open rows into Recent', [ordered]@{ rows = 3; dy = 130; rowHeight = 42; open = 3; recentPool = 5; recentHeight = 20; headHeight = 18 }),
            @('Recent as far as there is', [ordered]@{ rows = 3; dy = 900; rowHeight = 42; open = 3; recentDrawn = 2; recentPool = 4; recentHeight = 20; headHeight = 18 }),
            @('inward takes Recent first', [ordered]@{ rows = 3; dy = -50; rowHeight = 42; open = 5; recentDrawn = 3; recentHeight = 20; headHeight = 18 }),
            @('inward past Recent into rows', [ordered]@{ rows = 4; dy = -150; rowHeight = 42; open = 5; recentDrawn = 2; recentHeight = 20; headHeight = 18 }),
            @('collapsed: nothing', [ordered]@{ rows = 3; dy = 300; rowHeight = 42; collapsed = $true; open = 10 }),
            @('at 1.5 x', [ordered]@{ rows = 2; dy = 130; rowHeight = 63; scale = 1.5 }),
            @('no row height known', [ordered]@{ rows = 2; dy = 110; scale = 1.25 }),
            @('a grow with a fraction', [ordered]@{ rows = 2; dy = 110; rowHeight = 51; scale = 1.25 }),
            @('Recent kept with no line moved', [ordered]@{ rows = 2; dy = 5; rowHeight = 42; open = 2; recentDrawn = 2; recentPool = 6; recentKept = 4 }),
            @('Recent outward never under its saved', [ordered]@{ rows = 2; dy = 25; rowHeight = 42; open = 2; recentDrawn = 2; recentPool = 6; recentKept = 5; recentHeight = 20 }),
            @('no open row to take', [ordered]@{ rows = 8; dy = -100; rowHeight = 42; open = 0 }),
            @('never past 30', [ordered]@{ rows = 29; dy = 900; rowHeight = 42; open = 40 }),
            @('a scale of 0 is 1', [ordered]@{ rows = 2; dy = 84; rowHeight = 42; scale = 0 }))) {
        New-NvOverlayPanelCase 'resize' $p[0] (Join-NvOverlayPanelFields $drag $p[1])
    }
    $area = [ordered]@{ X = 0; Y = 40; Width = 1920; Height = 1000 }
    foreach ($p in @(
            @('down to the foot', 100, 1, 42, $null),
            @('at 1.5 x', 100, 1.5, 42, $null),
            @('never under the floor', 1030, 1, 41.5, $null),
            @('the foot held: up to the top', 100, 1.25, 42, 800),
            @('a scale of 0 is 1', 100, 0, 0, $null))) {
        New-NvOverlayPanelCase 'heightCap' $p[0] ([ordered]@{ top = $p[1]; area = $area; scale = $p[2]; floor = $p[3]; bottom = $p[4] })
    }
    $main = [ordered]@{ X = 0; Y = 0; Width = 1920; Height = 1040; Primary = $true }
    $side = [ordered]@{ X = 1920; Y = 0; Width = 1280; Height = 1000; Primary = $false }
    $west = [ordered]@{ X = -1280; Y = 0; Width = 1280; Height = 1000; Primary = $false }
    foreach ($p in @(
            @('where it was left', 100, 100, @($main)),
            @('off every screen', 3000, 100, @($main)),
            @('a 48 x 24 corner shows', 1872, 1016, @($main)),
            @('47 wide shows not', 1873, 100, @($main)),
            @('on the second screen', 2000, 50, @($main, $side)),
            @('no place kept', $null, $null, @($main, $side)),
            @('the main screen second', $null, $null, @($west, $main)),
            @('no main screen named', 5000, 5000, @($west)),
            @('no screens', 10, 10, @()))) {
        New-NvOverlayPanelCase 'placement' $p[0] ([ordered]@{ x = $p[1]; y = $p[2]; w = 300; h = 200; screens = $p[3] })
    }
    New-NvOverlayPanelCase 'edgesRect' 'six out' ([ordered]@{ panel = @(100, 200, 300, 400); out = 6 })
    New-NvOverlayPanelCase 'edgesRect' 'none out' ([ordered]@{ panel = @(-50, 0, 10, 10); out = 0 })
    # --- an open's window ---------------------------------------------------
    foreach ($c in 0, 10, 15, 16, 20, 21, 25, 26, 30, 40, 41, 42, 43, 50, 1) {
        New-NvOverlayPanelCase 'raisePlan' "code $c" ([ordered]@{ code = $c })
    }
    foreach ($p in @(
            @('a folder', "proj - $vsc", 'proj', @()),
            @('a file in it', "main.rs - proj - $vsc", 'proj', @()),
            @('Insiders', "proj - $vsc - Insiders", 'proj', @()),
            @('run as admin', "proj - $vsc [Administrator]", 'proj', @()),
            @('a profile', "proj - Work - $vsc", 'proj', @('Work')),
            @('a profile not known', "proj - Work - $vsc", 'proj', @()),
            @('a folder of a longer name', "projX - $vsc", 'proj', @()),
            @('any case', 'PROJ - visual studio code', 'proj', @()),
            @('no root', "proj - $vsc", '', @()),
            @('no name of VS Code', 'proj', 'proj', @()),
            @('a dash with no space', "proj-$vsc", 'proj', @()),
            @('a workspace', "Team (Workspace) - $vsc", 'Team (Workspace)', @()))) {
        New-NvOverlayPanelCase 'titleOn' $p[0] ([ordered]@{ title = $p[1]; root = $p[2]; profiles = $p[3] })
    }
    $w1 = [ordered]@{ Handle = 101; Title = "proj - $vsc" }
    $w2 = [ordered]@{ Handle = 202; Title = "other - $vsc" }
    foreach ($p in @(
            @('by its folder', 'C:\work\proj', @($w1, $w2), ''),
            @('a slash at the end', 'C:\work\proj\', @($w2, $w1), ''),
            @('forward slashes', 'D:/a/b/proj', @($w1, $w2), ''),
            @('two on a folder of that name', 'C:\work\proj', @($w1, [ordered]@{ Handle = 303; Title = "main.rs - proj - $vsc" }), ''),
            @('none on it', 'C:\work\gone', @($w1, $w2), ''),
            @('by the name its tab gives', 'C:\work\proj', @($w1, [ordered]@{ Handle = 404; Title = "Team (Workspace) - $vsc" }), 'Team'),
            @('a window with no handle', 'C:\work\proj', @([ordered]@{ Handle = 0; Title = "proj - $vsc" }, [ordered]@{ Handle = 505; Title = "proj - $vsc" }), ''),
            @('no folder', '', @($w1), ''))) {
        New-NvOverlayPanelCase 'selectWindow' $p[0] ([ordered]@{ cwd = $p[1]; windows = $p[2]; profiles = @(); name = $p[3] })
    }
    foreach ($p in @(
            @('exact: a folder', 'C:\work\proj', @("proj - $vsc"), @()),
            @('exact: a file in it', 'C:\work\proj', @("main.rs - proj - $vsc"), @()),
            @('exact: a slash at the end', 'C:\work\proj\', @("proj - $vsc"), @()),
            @('exact: a trailing forward slash', 'D:/a/b/proj/', @("proj - $vsc"), @()),
            @('exact: forward slashes', 'D:/a/b/proj', @("proj - $vsc"), @()),
            @('exact: a longer name is not it', 'C:\work\proj', @("projX - $vsc", "other - $vsc"), @()),
            @('exact: a sibling folder', 'C:\work\proj', @("proj-Mobile - $vsc"), @()),
            @('exact: no windows', 'C:\work\proj', @(), @()),
            @('exact: the second window', 'C:\work\proj', @("other - $vsc", "proj - $vsc"), @()),
            @('exact: a profile known', 'C:\work\proj', @("proj - Work - $vsc"), @('Work')),
            @('exact: a profile not known', 'C:\work\proj', @("proj - Work - $vsc"), @()),
            @('exact: a file with a profile', 'C:\work\proj', @("a.ps1 - proj - Work - $vsc"), @('Work')),
            @('exact: a workspace is not it', 'C:\work\proj', @("Team (Workspace) - $vsc"), @()),
            @('exact: spaces, dots and non-ASCII', 'C:\work\my proj.v2 ' + [char]0xD55C + [char]0xAE00, @("my proj.v2 " + [char]0xD55C + [char]0xAE00 + " - $vsc"), @()),
            @('exact: any case', 'C:\work\Proj', @('PROJ - visual studio code'), @()),
            @('exact: a drive root', 'C:\', @("C: - $vsc"), @()),
            @('exact: a drive root, no title on it', 'C:\', @("proj - $vsc"), @()),
            @('exact: a share root', '\\server\share\', @("share - $vsc"), @()),
            @('exact: a share root, the server', '\\server\share\', @("server - $vsc"), @()),
            @('exact: a share root, no trailing slash', '\\server\share', @("share - $vsc"), @()),
            @('exact: a server alone', '\\server\', @("server - $vsc"), @()),
            @('exact: a drive with no slash', 'C:', @("C: - $vsc"), @()),
            @('exact: a drive, forward slash', 'C:/', @("C: - $vsc"), @()),
            @('exact: a drive-relative folder', 'D:proj', @("proj - $vsc"), @()),
            @('exact: a share folder', '\\server\share\proj', @("proj - $vsc"), @()))) {
        New-NvOverlayPanelCase 'windowExact' $p[0] ([ordered]@{ cwd = $p[1]; titles = $p[2]; profiles = $p[3] })
    }
    foreach ($p in @(
            @('none set', ''), @('none said', 'None'), @('the default', 'Ctrl+Alt+Shift+O'), @('Win and a function key', 'Ctrl+Win+F9'),
            @('spaces and any case', ' control + Shift + 5 '), @('F24', 'Alt+F24'), @('F25 is not one', 'Alt+F25'), @('F01 is not one', 'Alt+F01'),
            @('no key', 'Ctrl+Alt'), @('no modifier', 'O'), @('the last key named', 'Ctrl+A+B'), @('an empty part', 'Ctrl++O'),
            @('Windows spelled out', 'windows+shift+z'))) {
        New-NvOverlayPanelCase 'hotkey' $p[0] ([ordered]@{ text = $p[1] })
    }
    # --- a row's clock and words --------------------------------------------
    foreach ($p in @(
            @('idle 5 min', [ordered]@{ status = 'idle'; since = ($now - 300000) }, $false),
            @('at work 12 h', [ordered]@{ status = 'busy'; since = ($now - 43200000) }, $false),
            @('live, under an hour', [ordered]@{ status = 'busy'; since = ($now - 125000) }, $true),
            @('live, past an hour', [ordered]@{ status = 'busy'; since = ($now - 3700000) }, $true),
            @('queued, sends in 90 s', [ordered]@{ status = 'queued'; since = ($now - 5000); sendAt = ($now + 90000) }, $false),
            @('queued, its time passed', [ordered]@{ status = 'queued'; since = ($now - 5000); sendAt = ($now - 1000) }, $false),
            @('cut off, the reset ahead', [ordered]@{ status = 'cutoff'; since = ($now - 600000); resetsAt = ($now + 10800000) }, $false),
            @('cut off, the reset passed', [ordered]@{ status = 'cutoff'; since = ($now - 600000); resetsAt = ($now - 1) }, $false),
            @('a minute and a bit to go', [ordered]@{ status = 'cutoff'; resetsAt = ($now + 60001) }, $false),
            @('a minute under a day: hours', [ordered]@{ status = 'idle'; since = ($now - 86340000) }, $false),
            @('a day: days', [ordered]@{ status = 'idle'; since = ($now - 86400000) }, $false),
            @('101 hours: days', [ordered]@{ status = 'idle'; since = ($now - 363600000) }, $false),
            @('300 days: held at 99', [ordered]@{ status = 'idle'; since = ($now - 25920000000) }, $false),
            @('no since', [ordered]@{ status = 'idle' }, $false),
            @('a since ahead', [ordered]@{ status = 'idle'; since = ($now + 5000) }, $false))) {
        New-NvOverlayPanelCase 'rowClock' $p[0] ([ordered]@{ row = $p[1]; live = $p[2]; now = $now })
    }
    foreach ($p in @(
            @('a Recent line says its age', [ordered]@{ kind = 'recent'; stateText = '5m ago'; stateWords = 'idle' }),
            @('idle alone says nothing', [ordered]@{ kind = 'session'; stateWords = 'idle' }),
            @('needs you, any case', [ordered]@{ kind = 'session'; stateWords = 'Needs You' }),
            @('a plain word after the dot', [ordered]@{ kind = 'session'; stateWords = "resets 13:00$($sep)working" }),
            @('a detail kept', [ordered]@{ kind = 'session'; stateWords = "2nd in the queue$($sep)queued" }),
            @('no words: the state text', [ordered]@{ kind = 'job'; stateText = 'sends 14:00' }),
            @('a dot first', [ordered]@{ kind = 'session'; stateWords = "$($sep)idle" }))) {
        New-NvOverlayPanelCase 'rowWords' $p[0] ([ordered]@{ row = $p[1] })
    }
    # --- the markers ----------------------------------------------------------
    $notes = @(
        [ordered]@{ kind = 'memory'; tone = 'warn'; text = 'memory: 90% used' },
        [ordered]@{ kind = 'leak'; tone = 'warn'; text = 'Code.exe grows' },
        [ordered]@{ kind = 'leak'; tone = 'error'; text = 'node.exe grows' },
        [ordered]@{ kind = 'ask'; tone = 'cutoff'; text = 'the ask' },
        [ordered]@{ kind = 'reload'; tone = 'dim'; text = 'a reload' },
        [ordered]@{ kind = 'usage'; tone = 'warn'; text = 'usage: Codex is not answering' },
        [ordered]@{ kind = 'watcher'; tone = 'error'; text = 'the watcher stopped - see its log' },
        [ordered]@{ kind = 'next'; tone = 'dim'; text = 'next queued prompt: 14:00' },
        [ordered]@{ kind = 'error'; tone = 'error'; text = 'the collector failed' },
        [ordered]@{ kind = 'note'; tone = 'dim'; text = 'something to say' },
        [ordered]@{ kind = 'note'; tone = 'warn'; text = 'Something else' })
    $ask = [ordered]@{ count = 2; resetsAt = ($now - 1800000); restart = 0; keys = @('s:1', 's:2'); titles = @('fix the build', 'write the docs')
        left = @('a chat - open in a terminal; its own claude continues it')
    }
    New-NvOverlayPanelCase 'headNotices' 'every kind of note, then the ask' ([ordered]@{ snap = [ordered]@{ header = [ordered]@{ notes = $notes; ask = $ask } }; now = $now })
    New-NvOverlayPanelCase 'headNotices' 'an ask that says three slots' ([ordered]@{ snap = [ordered]@{ header = [ordered]@{ notes = @(); ask = (Join-NvOverlayPanelFields $ask ([ordered]@{ slots = 3 })) } }; now = $now })
    New-NvOverlayPanelCase 'headNotices' 'an ask that says one slot' ([ordered]@{ snap = [ordered]@{ header = [ordered]@{ notes = @(); ask = (Join-NvOverlayPanelFields $ask ([ordered]@{ slots = 1 })) } }; now = $now })
    New-NvOverlayPanelCase 'headNotices' 'no notes, no ask' ([ordered]@{ snap = [ordered]@{ header = [ordered]@{ notes = @() } }; now = $now })
    New-NvOverlayPanelCase 'headNotices' 'one note, not in a list' ([ordered]@{ snap = [ordered]@{ header = [ordered]@{ notes = [ordered]@{ kind = 'leak'; tone = 'warn'; text = 'x grows' } } }; now = $now })
    New-NvOverlayPanelCase 'headNotices' 'an ask of restarts, no keys' ([ordered]@{ snap = [ordered]@{ header = [ordered]@{ ask = [ordered]@{ count = 1; restart = 1; cause = 'crash'; titles = @('fix the build') } } }; now = $now })
    New-NvOverlayPanelCase 'reloadNotice' 'with the notice''s words' ([ordered]@{ reload = [ordered]@{ pid = 4321; window = 'proj'; id = 'r1'; state = 'ask'; say = 'an extension changed'; text = 'fix the build is working there'; count = 1 } })
    New-NvOverlayPanelCase 'reloadNotice' 'bare' ([ordered]@{ reload = [ordered]@{ pid = 99 } })
    foreach ($p in @(@('busy', 'dim'), @('late', 'warn'), @('nostart', 'warn'), @('delete', 'dim'), @('delete', 'warn'), @('archive', 'dim'), @('archive', 'warn'), @('delete-tab', 'warn'), @('archive-tab', 'warn'), @('delete-tab', 'dim'), @('snooze', 'dim'), @('reload', 'dim'), @('done', 'dim'), @('done', 'warn'), @('Busy', 'WARN'))) {
        New-NvOverlayPanelCase 'sayWord' "$($p[0]) $($p[1])" ([ordered]@{ say = $p[0]; tone = $p[1] })
    }
    $usage = @([ordered]@{ provider = 'Claude'; windows = @() }, [ordered]@{ provider = 'codex'; windows = @() }, [ordered]@{ provider = 'Copilot'; windows = @() })
    New-NvOverlayPanelCase 'activeUsage' 'a provider a row is open for' ([ordered]@{ snap = [ordered]@{ rows = @([ordered]@{ provider = 'claude' }, [ordered]@{ provider = 'CODEX' }); header = [ordered]@{ usage = $usage } } })
    New-NvOverlayPanelCase 'activeUsage' 'no rows, none' ([ordered]@{ snap = [ordered]@{ rows = @(); header = [ordered]@{ usage = $usage } } })
    New-NvOverlayPanelCase 'activeUsage' 'Copilot alone' ([ordered]@{ snap = [ordered]@{ rows = @([ordered]@{ provider = 'copilot'; kind = 'job' }); header = [ordered]@{ usage = $usage } } })
    # usage spent elsewhere: spentAt within 5 h of the entry's own at keeps its gauge with no row open
    $at = 1792465200000
    $h = 3600000
    $spent = @([ordered]@{ provider = 'Claude'; at = $at; spentAt = ($at - 5 * $h); windows = @() }, [ordered]@{ provider = 'Codex'; at = $at; spentAt = ($at - 5 * $h - 1); windows = @() },
        [ordered]@{ provider = 'Copilot'; at = $at; spentAt = $null; windows = @() }, [ordered]@{ provider = 'Antigravity'; at = $at; spentAt = ($at - 1000); windows = @() })
    New-NvOverlayPanelCase 'activeUsage' 'no rows: spent within 5 h of the figure keeps a gauge, 5 h and a ms or none does not' ([ordered]@{ snap = [ordered]@{ rows = @(); header = [ordered]@{ usage = $spent } } })
    # the snapshot's own at is the "now": a figure left standing (not asked or read since) drops
    $later = @([ordered]@{ provider = 'Claude'; at = $at; spentAt = $at; windows = @() }, [ordered]@{ provider = 'Codex'; at = $at; spentAt = ($at + 2 * $h); windows = @() })
    New-NvOverlayPanelCase 'activeUsage' 'no rows, snapshot 6 h on: spent 6 h before it drops, 4 h before it stays' ([ordered]@{ snap = [ordered]@{ at = ($at + 6 * $h); rows = @(); header = [ordered]@{ usage = $later } } })
    New-NvOverlayPanelCase 'activeUsage' 'a row open and spent elsewhere: both keep one' ([ordered]@{ snap = [ordered]@{ rows = @([ordered]@{ provider = 'copilot'; kind = 'job' }); header = [ordered]@{ usage = $spent } } })
} -Expect {
    param($In, $Name)
    # what the drawing function is handed, kept instead of drawn
    $marks = New-Object System.Collections.Generic.List[object]
    function Add-ChatOverlayNotice {
        param($Panel, $Notice)
        [void]$marks.Add($Notice)
        return [pscustomobject]@{ ToolTip = $null; Margin = $null }
    }
    $panel = [pscustomobject]@{ Children = (New-Object System.Collections.Generic.List[object]) }
    $now = [int64]$In.now
    switch ([string]$In.kind) {
        'title' { Format-ChatTitle ([string]$In.text) ([int]$In.width) }
        'limit' { Limit-ChatqText ([string]$In.text) ([int]$In.max) -Ellipsis:([bool]$In.ellipsis) }
        'autoTitle' { Format-ChatqAutoTitle ([string]$In.text) ([int]$In.max) }
        'askHead' { Use-NvTimeZone 'UTC' { Format-ChatqAskHead $In.ask ([DateTimeOffset]::FromUnixTimeMilliseconds($now).LocalDateTime) } }
        'askCount' { Format-ChatqAskCount $In.ask }
        'askLeave' { Format-ChatqAskLeaveTip $In.ask }
        'reloadText' { Format-ChatOverlayReloadText $In.reload }
        'chipActions' {
            , @(@(Get-ChatOverlayChipActions $In.row) | Where-Object { $_ } | ForEach-Object {
                    [ordered]@{ id = [string]$_.Id; label = [string]$_.Label; tip = [string]$_.Tip; disabled = [bool]$_.Disabled }
                })
        }
        'openable' { [bool](Test-ChatOverlayRowOpenable $In.row) }
        'deletable' { [bool](Test-ChatOverlayRowDeletable $In.row) }
        'deleteArmed' { [bool](Test-ChatOverlayDeleteArmed ([string]$In.armedKey) (ConvertTo-NvOverlayPanelTime $In.armedAt) ([string]$In.key) (ConvertTo-NvOverlayPanelTime $now)) }
        'controlsPlace' {
            $r = Get-ChatOverlayControlsPlacement -Panel @($In.panel) -Size @($In.size) -Screen $In.screen -Gap ([int]$In.gap) -Prefer ([string]$In.prefer) -Bar ([int]$In.bar) -Box ([int]$In.box) -Inset ([int]$In.inset) -Indent ([int]$In.indent)
            [ordered]@{ X = [int]$r.X; Y = [int]$r.Y; Side = [string]$r.Side; Align = [string]$r.Align }
        }
        'resize' {
            $r = Get-ChatOverlayResize -Rows ([int]$In.rows) -Dy ([double]$In.dy) -RowHeight ([double]$In.rowHeight) -Scale ([double]$In.scale) -Collapsed:([bool]$In.collapsed) -Kept ([int]$In.kept) -Edge ([string]$In.edge) `
                -Open ([int]$In.open) -RecentDrawn ([int]$In.recentDrawn) -RecentPool ([int]$In.recentPool) -RecentKept ([int]$In.recentKept) -RecentHeight ([double]$In.recentHeight) -HeadHeight ([double]$In.headHeight)
            [ordered]@{ Rows = [int]$r.Rows; Recent = [int]$r.Recent; Steps = [int]$r.Steps; RecentSteps = [int]$r.RecentSteps; Grow = [double]$r.Grow }
        }
        'heightCap' { [double](Get-ChatOverlayHeightCap ([int]$In.top) $In.area ([double]$In.scale) ([double]$In.floor) $In.bottom) }
        'placement' {
            $r = Get-ChatOverlayPlacement $In.x $In.y ([int]$In.w) ([int]$In.h) @($In.screens)
            [ordered]@{ X = [int]$r.X; Y = [int]$r.Y; Moved = [bool]$r.Moved }
        }
        'edgesRect' { , @(Get-ChatOverlayEdgesRect @($In.panel) ([int]$In.out) | ForEach-Object { [int]$_ }) }
        'raisePlan' {
            $r = Get-ChatOverlayRaisePlan ([int]$In.code)
            if ($null -eq $r) { $null } else { [ordered]@{ By = [string]$r.By; Seconds = [int]$r.Seconds; Words = [int]$r.Words } }
        }
        'titleOn' { [bool](Test-ChatWindowTitleOn ([string]$In.title) ([string]$In.root) @($In.profiles)) }
        'windowExact' { [bool](Test-ChatWindowExact ([string]$In.cwd) @($In.titles) @($In.profiles)) }
        'selectWindow' {
            $w = Select-ChatCodeWindow -Cwd ([string]$In.cwd) -Windows @($In.windows) -Profiles @($In.profiles) -Name ([string]$In.name)
            if ($null -eq $w) { $null } else { [int64]$w.Handle }
        }
        'hotkey' {
            try {
                $h = ConvertFrom-ChatOverlayHotkey ([string]$In.text)
                if ($null -eq $h) { $null } else { [ordered]@{ Mods = [int]$h.Mods; Vk = [int]$h.Vk; Text = [string]$h.Text } }
            }
            catch { [ordered]@{ error = $_.Exception.Message } }
        }
        'rowClock' {
            $spec = Get-ChatOverlayRowClock $In.row
            $spec | Add-Member -NotePropertyName Live -NotePropertyValue ([bool]$In.live)
            Format-ChatOverlayRowClock $spec $now
        }
        'rowWords' { Get-ChatOverlayRowWords $In.row }
        'headNotices' {
            $stamp = [DateTimeOffset]::FromUnixTimeMilliseconds($now).ToString('o', $script:NvInv)
            Use-NvTimeZone 'UTC' { Use-NvClock $stamp { [void](Add-ChatOverlayHeadNotices $null $panel $In.snap) } }
            # not , @($marks): 5.1 throws 'Argument types do not match' on
            # @() round a List[object] local
            , $marks.ToArray()
        }
        'reloadNotice' {
            [void](Add-ChatOverlayReload $null $panel $In.reload)
            $marks[0]
        }
        'sayWord' { Get-ChatOverlaySayWord @{ Kind = [string]$In.say; Tone = [string]$In.tone } }
        'activeUsage' { , @(Select-ChatOverlayActiveUsage $In.snap | ForEach-Object { [string]$_.provider }) }
        'openBusy' { (Get-ChatOverlayOpenSay -Title ([string]$In.title) -State busy -Seconds ([int]$In.seconds)).Text }
        default { throw "a case of kind '$($In.kind)'" }
    }
} -Frozen 'chipTarget', 'step', 'chipLayout', 'controlsShown', 'fullScreen', 'cardRow', 'pressCounts', 'cardLeft', 'cardPlace', 'cardWords', 'compact', 'unlocked'
