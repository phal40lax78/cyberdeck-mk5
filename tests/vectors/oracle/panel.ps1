# tests/vectors/oracle/panel.ps1: the WPF panel's pure functions that the
# overlay-panel vector pins, FROZEN here when C5 (docs/console-slint-spec.md 9)
# removed src/overlay-windows.ps1, the window kit of the WPF panel, the WPF
# console and the WPF phone window, once the console was the last of them.
# Each function is a verbatim copy of src/overlay-windows.ps1 as v1.5.7
# shipped it, the comment lines above it kept, with the palettes
# table and the three tile-mark sizes they read. They are the oracle of the
# live kinds of native/vectors/overlay-panel.json
# (tests/vectors/overlay-panel.ps1); the Slint panel answers them in
# native/overlay/src/model.rs and its neighbours.
#
# The dark palette in it is also what native/overlay/src/look.rs's test
# `dark_is_the_wpf_dark_palette` and tests/overlay-mac-check.js hold the
# native look and the Mac's colours to: they read it from here.
#
# Dot-sourced by the generator after the tool is loaded; not edited (see
# tests/vectors/oracle/console.ps1 for why). tests/sections/find-delete.ps1
# checks that every function the generators call is defined here or in src/.


$script:ChatOverlayPalettes = @{
    dark  = @{
        waiting = '#F0B537'; 'needs-input' = '#F0B537'; busy = '#1DED83'; running = '#4EA1FF'; idle = '#6E7283'; queued = '#B48CFF'; cutoff = '#F75049'; recent = '#6E697C'
        text = '#E2DCCF'; dim = '#9A95A3'; faint = '#6E697C'; project = '#5EF6FF'; frame = '#F20E0E17'; edge = '#555EF6FF'
        unlocked = '#F75049'; track = '#2EE2DCCF'; normal = '#5EF6FF'; warning = '#F0B537'; critical = '#F75049'
        warn = '#F0B537'; error = '#F75049'; panel = '#F7120F19'; hover = '#2E5EF6FF'; accent = '#5EF6FF'; onAccent = '#0E0E17'
        window = '#FF08080D'; input = '#FF050508'; inputEdge = '#705EF6FF'; select = '#245EF6FF'
        ghost = '#17E2DCCF'; washNeed = 0.22; washWork = 0.10
        trim = '#5EF6FF'; trayRing = '#5EF6FF'
        serif = 'Bahnschrift, Segoe UI, Malgun Gothic, Microsoft YaHei UI'
    }
    light = @{
        waiting = '#C98A00'; 'needs-input' = '#C98A00'; busy = '#1A8F4C'; running = '#1F6FEB'; idle = '#8C959F'; queued = '#8250DF'; cutoff = '#CF222E'; recent = '#8C959F'
        text = '#1F2328'; dim = '#57606A'; faint = '#8C959F'; project = '#0969DA'; frame = '#F2FAFAFB'; edge = '#26000000'
        unlocked = '#0969DA'; track = '#1F000000'; normal = '#0969DA'; warning = '#BF8700'; critical = '#CF222E'
        warn = '#9A6700'; error = '#CF222E'; panel = '#FAFFFFFF'; hover = '#1A000000'; accent = '#0969DA'; onAccent = '#FFFFFF'
        window = '#FFF6F8FA'; input = '#FFFFFFFF'; inputEdge = '#40000000'; select = '#290969DA'
        ghost = '#0E000000'; washNeed = 0.15; washWork = 0.08
        trim = '#26000000'; trayRing = '#130A1E'
        serif = ''
    }
}

$script:ChatOverlayMarkWidth = 34
$script:ChatOverlayMarkHeight = 20
$script:ChatOverlayMarkMargin = 2

$script:ChatOverlayColors = $script:ChatOverlayPalettes.dark

function Add-ChatOverlayAsk {
    <#
    The banner saying the limit is over and how many chats it cut off can
    continue (the snapshot's header.ask), last in the header - in place of
    the ask's note, which the Windows panel skips. A marker in the cut-off
    colour (Add-ChatOverlayNotice); its card says it - "limit over at
    13:00", "VS Code restarted", or both (Format-ChatqAskHead), how many
    can continue, and their titles. Tagged like a row, kind ask, so the
    chip rests on it with the two answers (Get-ChatOverlayChipActions),
    their words outside the panel; the tag carries the keys the answer acts
    on - what the user saw. No row count takes it for a row.
    #>
    param($H, $Panel, $Ask)
    $n = [int](Get-ChatField $Ask 'count')
    $keys = @(@(Get-ChatField $Ask 'keys') | Where-Object { $_ })
    $titles = @(@(Get-ChatField $Ask 'titles') | Where-Object { $_ })
    $left = @(@(Get-ChatField $Ask 'left') | Where-Object { $_ })
    $tip = @($titles) + @($left)
    $text = (@("$(Format-ChatqAskHead $Ask) $($script:ChatqDot) $(Format-ChatqAskCount $Ask) can continue") + $tip) -join "`n"
    $row = [pscustomobject]@{ key = 'ask'; kind = 'ask'; provider = ''; sessionId = ''; cwd = ''; count = $n; keys = $keys; titles = $titles
        restart = [int](Get-ChatField $Ask 'restart'); tone = 'cutoff'; word = 'CONTINUE?'; text = $text
    }
    # the N the watcher runs with, where it is more than one: the chip's tip says how they go
    $sl = [int](Get-ChatField $Ask 'slots')
    if ($sl -gt 1) { $row | Add-Member -NotePropertyName slots -NotePropertyValue $sl }
    $wrap = Add-ChatOverlayNotice $Panel $row
    if ($tip.Count) { $wrap.ToolTip = $tip -join "`n" }
}

function Add-ChatOverlayHeadNotices {
    # The header's markers, after the usage gauges: each note
    # (Get-ChatOverlayNoteNotice) - the ask's and a reload's skipped, which
    # are banners here - then the ask's banner; a reload's goes at the foot
    # (Add-ChatOverlayReloads). The panel's and the folded one's
    # (Update-ChatOverlayView). Returns whether any was drawn.
    param($H, $Panel, $Snap)
    $any = $false
    # each kind counted apart, so a leak's key holds while memory comes and goes
    $seen = @{}
    foreach ($n in @($Snap.header.notes)) {
        $k = [string](Get-ChatField $n 'kind')
        if (-not $n -or $k -in 'ask', 'reload') { continue }
        $i = [int]$seen[$k]
        $seen[$k] = $i + 1
        [void](Add-ChatOverlayNotice $Panel (Get-ChatOverlayNoteNotice $n $i))
        $any = $true
    }
    $ask = Get-ChatField $Snap.header 'ask'
    if ($ask) { Add-ChatOverlayAsk $H $Panel $ask; $any = $true }
    return $any
}

function Add-ChatOverlayNotice {
    <#
    A notice on the panel - a header note (Get-ChatOverlayNoteNotice), a
    banner (Add-ChatOverlayAsk, Add-ChatOverlayReload), the chip's said
    line (Add-ChatOverlayOpenSay), the unlocked hint - as a marker: a short
    tile in its tone's colour, washed in as a tile that needs you is
    (Get-ChatOverlayTileWash) unless it only says (dim), holding its glyph
    (New-ChatOverlayNoticeGlyph) and no words. Its words are on its hover
    card, which a rest on it brings up, as on
    a usage gauge. -Notice is its tag - key, kind, tone, word, text - for
    the chip's row rects; no row count takes it for a row
    (Test-ChatOverlayOpenRowElement). Returns the marker's row.
    #>
    param($Panel, $Notice)
    $tone = [string]$Notice.tone
    $c = Get-ChatOverlayBrush $tone
    $wrap = [System.Windows.Controls.DockPanel]::new()
    $wrap.LastChildFill = $false
    $m = $script:ChatOverlayMarkMargin
    $wrap.Margin = [System.Windows.Thickness]::new(0, $m, 0, $m)
    $wrap.Tag = $Notice
    $box = [System.Windows.Controls.Border]::new()
    $box.Width = $script:ChatOverlayMarkWidth
    $box.Height = $script:ChatOverlayMarkHeight
    $box.CornerRadius = [System.Windows.CornerRadius]::new(5)
    $box.BorderBrush = $c
    $box.BorderThickness = [System.Windows.Thickness]::new(1.5)
    $a = if ($tone -in 'dim', 'faint') { 0 } else { $script:ChatOverlayColors.washNeed }
    $hex = [string]$script:ChatOverlayColors[$tone]
    if ($a -and $hex.Length -ge 7) { $box.Background = Get-ChatOverlayBrush ('#{0:X2}{1}' -f [int][Math]::Round(255 * [double]$a), $hex.Substring($hex.Length - 6)) }
    $box.Child = New-ChatOverlayNoticeGlyph $tone $c
    $box.Tag = 'mark'
    $box.HorizontalAlignment = [System.Windows.HorizontalAlignment]::Left
    [System.Windows.Controls.DockPanel]::SetDock($box, [System.Windows.Controls.Dock]::Left)
    [void]$wrap.Children.Add($box)
    [void]$Panel.Children.Add($wrap)
    return $wrap
}

function Add-ChatOverlayReload {
    <#
    The banner saying a VS Code window asks to reload (one of the snapshot's
    header.reload, Read-ChatReloadPending) - in place of its note, which the
    Windows panel skips. Its notice there slides into the notification
    centre in seconds; this stays until it is answered, there or here, or
    for 30 s (Invoke-ChatOverlayCycle). A marker at the panel's foot
    (Add-ChatOverlayReloads), dim - news, not a warning - its card saying
    "<window> needs a reload - <why>" and the notice's own words; tagged
    kind reload so the chip rests on it with reload and later
    (Get-ChatOverlayChipActions), on the panel beside it. The tag carries
    the window's host pid and the ask's id, which the answer names
    (Write-ChatReloadAnswer).
    #>
    param($H, $Panel, $Reload)
    $hostPid = [int](Get-ChatField $Reload 'pid')
    $id = [string](Get-ChatField $Reload 'id')
    $state = [string](Get-ChatField $Reload 'state')
    # the notice's own words, the working chats' names among them
    $tip = [string](Get-ChatField $Reload 'text')
    $text = (@(Format-ChatOverlayReloadText $Reload) + @($tip | Where-Object { $_ })) -join "`n"
    $wrap = Add-ChatOverlayNotice $Panel ([pscustomobject]@{ key = "reload:$hostPid"; kind = 'reload'; provider = ''; sessionId = ''; cwd = ''
            pid = $hostPid; id = $id; state = $state; window = [string](Get-ChatField $Reload 'window'); tone = 'dim'; word = 'RELOAD?'; text = $text })
    if ($tip) { $wrap.ToolTip = $tip }
}

function Get-ChatOverlayBrush {
    param([string]$Name)
    $hex = if ($Name.StartsWith('#')) { $Name } else { $script:ChatOverlayColors[$Name] }
    if (-not $hex) { $hex = $script:ChatOverlayColors.text }
    $b = $script:ChatOverlayBrushes[$hex]
    if (-not $b) {
        $b = [System.Windows.Media.SolidColorBrush]::new([System.Windows.Media.ColorConverter]::ConvertFromString($hex))
        $b.Freeze()
        $script:ChatOverlayBrushes[$hex] = $b
    }
    return $b
}

function Get-ChatOverlayChipActions {
    <#
    What the chip offers for a row, left to right, each an Id, a Label and
    a Tip: the banner about the chats the limit cut off its two answers;
    a cut-off row auto-continue's chip by its state (the row's auto,
    src/auto-continue.ps1) - don't continue on a continue that waits,
    continue on a cut-off nothing will continue, none on one running, held
    by a terminal or cut off by a 529 - then open, where the row can be
    opened: watch while a job of the chat runs, the same open under another
    word. A cut-off row with no folder still gets its auto chip. Anything
    else nothing, and gets no chip. The auto chips' tooltips carry what the
    row says in full, since the chips may cover it. Pure.
    #>
    param($Row)
    if (-not $Row) { return @() }
    # a VS Code window's reload ask (Add-ChatOverlayReload): the notice's own
    # answer - Reload anyway, where it would stop a chat - and later
    if ([string](Get-ChatField $Row 'kind') -eq 'reload') {
        $w = [string](Get-ChatField $Row 'window')
        if (-not $w) { $w = 'the VS Code window' }
        $anyway = [string](Get-ChatField $Row 'state') -eq 'anyway'
        return @(
            [pscustomobject]@{ Id = 'reload-go'; Label = $(if ($anyway) { 'reload anyway' } else { 'reload' })
                Tip = $(if ($anyway) { "Reload $w now, as its Reload anyway does - a chat working there stops." } else { "Reload $w now, as its notice's Reload does." })
            }
            [pscustomobject]@{ Id = 'reload-later'; Label = 'later'; Tip = "Take this off the overlay - the notice stays in $w, to answer there." }
        )
    }
    if ([string](Get-ChatField $Row 'kind') -eq 'ask') {
        $n = [int](Get-ChatField $Row 'count')
        $r = [int](Get-ChatField $Row 'restart')
        $titles = @(Get-ChatField $Row 'titles') | Where-Object { $_ }
        # a chat a VS Code window's restart cut off is told what the restart
        # ended with it (Get-ChatqRestartPrompt), not only to continue
        $go = if ($r -le 0) { "Queue ""Continue from where you left off."" for each of the $n chats the limit cut off" }
        elseif ($r -ge $n) { "Queue a continue for each of the $n chats a VS Code restart cut off, saying what it ended" }
        else { "Queue a continue for each of the $n chats the limit or a VS Code restart cut off" }
        return @(
            [pscustomobject]@{ Id = 'ask-go'; Label = "continue $n"; Tip = "$go, to go $(Format-ChatqGoWords ([int](Get-ChatField $Row 'slots')) $n $n): $(@($titles) -join ', ')" }
            [pscustomobject]@{ Id = 'ask-leave'; Label = 'leave them'; Tip = (Format-ChatqAskLeaveTip @{ Count = $n; Restart = $r }) }
        )
    }
    $out = @()
    $a = Get-ChatField $Row 'auto'
    $st = if ($a) { [string](Get-ChatField $a 'state') } else { '' }
    $long = if ($a) { [string](Get-ChatField $a 'long') } else { '' }
    $title = Format-ChatqAutoTitle ([string](Get-ChatField $Row 'title')) 40
    # a 529's cut-off has no reset: Claude being back is what it waits for
    $ov = $a -and [string](Get-ChatField $a 'cutWhy') -eq 'overloaded'
    if ($st -in 'armed', 'due') {
        $out += [pscustomobject]@{ Id = 'dont'; Label = "don't continue"
            Tip = $(if ($ov) { "$(if ($long) { "$long. " })Don't send ""continue"" to this chat for this 529. The next time it is cut off, it is continued again - chatq '$title' -AutoContinue never stops that." }
                else { "$(if ($long) { "$long. " })Don't send ""continue"" to this chat after this reset. The next time the limit cuts it off, it is continued again - chatq '$title' -AutoContinue never stops that." })
        }
    }
    elseif ($st -in 'off', 'never', 'declined', 'failed', 'stopped', 'far', 'late', 'ready') {
        $out += [pscustomobject]@{ Id = 'continue'; Label = 'continue'
            Tip = "$(if ($long) { "$long. " })Queue ""Continue from where you left off."" for this chat - it goes when $(if ($ov) { 'Claude is back' } else { 'the limit is over' })."
        }
    }
    if (Test-ChatOverlayRowOpenable $Row) {
        # A job of the chat's running: the same open, which Show-ChatFresh
        # turns into the run's live view in VS Code - so it says watch
        $j = Get-ChatField $Row 'job'
        $out += if ($j -and [string](Get-ChatField $j 'state') -eq 'running') {
            [pscustomobject]@{ Id = 'open'; Label = 'watch'; Tip = 'A queued prompt is running in this chat - watch it live in its VS Code window.' }
        }
        else {
            [pscustomobject]@{ Id = 'open'; Label = 'open'; Tip = 'Open this chat as a tab in its VS Code window - or bring forward the tab already showing it.' }
        }
        # always beside open, so the chip keeps one width as the chat's
        # state changes; greyed, taking no click, where it cannot delete
        $out += if (Test-ChatOverlayRowDeletable $Row) {
            [pscustomobject]@{ Id = 'delete'; Label = 'delete'; Disabled = $false; Tip = 'Delete this chat for good, as chatrm does - click once more to be sure.' }
        }
        else {
            [pscustomobject]@{ Id = 'delete'; Label = 'delete'; Disabled = $true; Tip = 'Not while this chat works or waits on you, or while a terminal or a queued prompt has it open.' }
        }
    }
    return $out
}

# Deferred: DEFERRED.md "The settings box on a screen too short for it"
function Get-ChatOverlayControlsPlacement {
    <#
    Where the controls window goes, all in screen pixels (-Panel a rect,
    x y width height; -Size just width and height). The bar of buttons
    (-Bar tall) is always in the panel's top strip, -Inset under its top
    edge, its right end -Indent in from the panel's right; nothing moves it
    off the strip, and it is not kept on the screen side to side - it is
    the panel's. A box wider than the panel sticks out to its left, or,
    where that would run past the screen's left edge, to its right: Align
    Left, the window starting -Indent in from the panel's left, where the
    bar - as wide as the panel less -Indent each side - starts too. The settings box, open (-Box tall, its own height), goes above
    the panel, its foot -Gap over the panel's top edge, where it fits on
    the screen, else below the bar, -Gap under it, over the rows - on the
    side -Prefer names while it fits there: the side it is on while it is
    open, above otherwise. So a drag short of the screen's edge never moves
    an open box from under the pointer. Where it fits neither side, on a
    short screen, the side with more room, so the least of it runs off:
    the bar holds the window to the panel's strip, so nothing clamps it.
    Shut, -Box 0. Pure, for the tests.
    #>
    param([int[]]$Panel, [int[]]$Size, $Screen, [int]$Gap = 4, [string]$Prefer = 'above', [int]$Bar = 0, [int]$Box = 0, [int]$Inset = 4, [int]$Indent = 8)
    $top = $Panel[1] + $Inset
    $roomAbove = $Panel[1] - $Gap - $Screen.Y
    $roomBelow = $Screen.Y + $Screen.Height - ($top + $Bar + $Gap)
    $fitsAbove = $roomAbove -ge $Box
    $fitsBelow = $roomBelow -ge $Box
    $side = if (-not $fitsAbove -and -not $fitsBelow) { if ($roomBelow -gt $roomAbove) { 'below' } else { 'above' } }
    elseif ($Prefer -eq 'below') { if ($fitsBelow) { 'below' } else { 'above' } }
    else { if ($fitsAbove) { 'above' } else { 'below' } }
    # above, the window starts at the box's top, the bar at its foot
    $y = if ($side -eq 'above' -and $Box -gt 0) { $Panel[1] - $Gap - $Box } else { $top }
    $x = $Panel[0] + $Panel[2] - $Indent - $Size[0]
    $align = 'Right'
    if ($x -lt $Screen.X) { $x = $Panel[0] + $Indent; $align = 'Left' }
    return [pscustomobject]@{ X = [int]$x; Y = [int]$y; Side = $side; Align = $align }
}

function Get-ChatOverlayEdgesRect {
    # the edges' window: the panel's rect (-Panel, x y width height, screen
    # pixels) and -Out pixels more on every side. Pure, for the tests.
    param([int[]]$Panel, [int]$Out)
    if (-not $Panel -or $Panel.Count -lt 4) { return $null }
    return @(($Panel[0] - $Out), ($Panel[1] - $Out), ($Panel[2] + 2 * $Out), ($Panel[3] + 2 * $Out))
}

function Get-ChatOverlayHeightCap {
    <#
    The panel's MaxHeight in WPF units: from its top edge (-Top, screen
    pixels) down to the bottom of its screen's working area (-Area, screen
    pixels), at -Scale pixels a unit. The whole area's height let a panel
    half way down the screen run off its foot, the rows under the edge
    never counted on the "+N more" line. Never under -Floor, about one row:
    a panel dragged to the screen's foot, or below it, still draws a row -
    clipped, where the screen is shorter still. -Bottom, screen pixels:
    the panel's top edge is being dragged, its bottom held there, so the
    room is from there up to the area's top instead. Pure, for the tests.
    #>
    param([int]$Top, $Area, [double]$Scale = 1, [double]$Floor = 0, $Bottom = $null)
    if ($Scale -le 0) { $Scale = 1 }
    $room = if ($null -ne $Bottom) { [Math]::Floor(([double]$Bottom - [double]$Area.Y) / $Scale) }
    else { [Math]::Floor(([double]$Area.Y + [double]$Area.Height - $Top) / $Scale) }
    return [double][Math]::Max([Math]::Ceiling($Floor), $room)
}

function Get-ChatOverlayNoteNotice {
    <#
    One of the header's notes (Get-ChatOverlayNotes) as its marker's tag:
    key notice:<id>, kind notice, its tone, its text, and the word its card
    leads with - memory, a leak (-Index, which one), usage, the watcher,
    the next queued prompt, the collector's error. Pure.
    #>
    param($Note, [int]$Index = 0)
    $text = [string](Get-ChatField $Note 'text')
    $tone = [string](Get-ChatField $Note 'tone')
    $kind = [string](Get-ChatField $Note 'kind')
    $id, $word = if ($kind -eq 'memory') { 'memory', 'MEMORY' }
    elseif ($kind -eq 'leak') { "leak:$Index", 'LEAK' }
    elseif ($text -like 'usage:*') { 'usage', 'USAGE' }
    elseif ($text -like '*watcher stopped*') { 'watcher', 'WATCHER' }
    elseif ($text -like 'next queued prompt:*') { 'next', 'NEXT' }
    elseif ($tone -eq 'error') { 'error', 'ERROR' }
    else { "note:$Index", 'NOTE' }
    return [pscustomobject]@{ key = "notice:$id"; kind = 'notice'; provider = ''; sessionId = ''; cwd = ''; tone = $tone; word = $word; text = $text }
}

function Get-ChatOverlayPlacement {
    <#
    Where the panel goes: where it was left, as long as a 48 x 24 corner of it
    still shows on some screen - a monitor unplugged or a resolution changed
    can leave it nowhere - and otherwise the main screen's top-right corner.
    Screens are working areas in physical pixels. Pure, for the tests.
    #>
    param($X, $Y, [int]$Width, [int]$Height, [object[]]$Screens)
    if ($null -ne $X -and $null -ne $Y) {
        foreach ($s in @($Screens)) {
            $vw = [Math]::Min([int]$X + $Width, $s.X + $s.Width) - [Math]::Max([int]$X, $s.X)
            $vh = [Math]::Min([int]$Y + $Height, $s.Y + $s.Height) - [Math]::Max([int]$Y, $s.Y)
            if ($vw -ge 48 -and $vh -ge 24) { return [pscustomobject]@{ X = [int]$X; Y = [int]$Y; Moved = $false } }
        }
    }
    $p = @($Screens | Where-Object { $_.Primary })[0]
    if (-not $p) { $p = @($Screens)[0] }
    if (-not $p) { return [pscustomobject]@{ X = 0; Y = 0; Moved = $true } }
    # as far from the top as from the right: the bar of buttons is in the
    # panel's own top strip, so needs no room above it
    return [pscustomobject]@{ X = [int]($p.X + $p.Width - $Width - 16); Y = [int]($p.Y + 16); Moved = $true }
}

# Deferred: DEFERRED.md "The top edge's cap a little generous"
function Get-ChatOverlayResize {
    <#
    What a drag of the panel's top or bottom edge comes to, from where it
    started: the panel's -Rows then, the pointer's travel down since
    (-Dy, screen pixels), one row's height (-RowHeight, screen pixels)
    and -Scale screen pixels to a WPF unit. -Edge is which, n or s, and
    the other stays where it is; the width is fixed
    (Get-ChatOverlayPanelWidth). The bottom (s) adds a row for each row's
    height of travel down, the top (n) for each up - then Recent lines,
    below - and back the other way takes them away; Steps says how many
    rows, 0 while the pointer is still within the first. Rows 1 to 30.
    -Collapsed: one line, so nothing changes. A row height
    not known (0) is taken as 42 units, a full row: its tile and margins.
    -Kept: the row count saved when the drag started, where -Rows is the
    rows drawn - fewer, with fewer chats open. Then no travel is Kept,
    and travel outward never comes to less than Kept: counted from the
    rows drawn, one row down had saved 4 over 8 with 3 chats open.
    Outward travel - the bottom down, the top up - first brings in the
    open rows not drawn: -Open is how many there are (30 when not given),
    so those past -Rows, left out by maxRows or cut by the screen's foot.
    Once every one shows, each -RecentHeight of travel (screen pixels; a
    compact line's 20 units when not known) adds a Recent line, from the
    -RecentDrawn drawn up to the -RecentPool there are to draw (the
    snapshot's recent and recentMore, 20 at most); past that, nothing, so
    the panel is never taller than what there is. Inward travel takes the
    Recent lines first, as they are at the bottom, then rows, down to one -
    none with no open row to take; Recent may go to none. -RecentKept, the Recent count saved, is to the
    lines what -Kept is to the rows: travel that moves no line keeps it,
    and outward never comes to less - lines the screen's foot cut, or
    fewer chats than it, count from those drawn. Steps and RecentSteps
    say how many rows and lines the travel came to, signed; Grow, in WPF
    units, how much taller what is drawn gets for them, with the Recent
    header's -HeadHeight (screen pixels) as the first line comes or the
    last goes - the top edge's height cap takes it (Move-ChatOverlaySizeDrag).
    Pure, for the tests.
    #>
    param([int]$Rows, [double]$Dy, [double]$RowHeight, [double]$Scale = 1, [switch]$Collapsed, [int]$Kept = 0,
        [string]$Edge = 's', [int]$Open = 30, [int]$RecentDrawn = 0, [int]$RecentPool = 0, [int]$RecentKept = -1,
        [double]$RecentHeight = 0, [double]$HeadHeight = 0)
    if ($Scale -le 0) { $Scale = 1 }
    $rh = if ($RowHeight -gt 0) { $RowHeight } else { 42 * $Scale }
    $lh = if ($RecentHeight -gt 0) { $RecentHeight } else { 20 * $Scale }
    $down = if ($Collapsed) { 0 } elseif ($Edge -eq 's') { $Dy } elseif ($Edge -eq 'n') { -$Dy } else { 0 }
    # the open rows not drawn, and the Recent lines there are past those drawn
    $hidden = [int][Math]::Max(0, [Math]::Min(30, $Open) - $Rows)
    $have = [int][Math]::Max(0, [Math]::Min(20, $RecentPool) - $RecentDrawn)
    $steps = 0
    $lines = 0
    if ($down -gt 0) {
        $steps = [int][Math]::Min($hidden, [Math]::Truncate($down / $rh))
        if ($steps -eq $hidden) { $lines = [int][Math]::Min($have, [Math]::Truncate(($down - $hidden * $rh) / $lh)) }
    }
    elseif ($down -lt 0) {
        $lines = - [int][Math]::Min($RecentDrawn, [Math]::Truncate(- $down / $lh))
        # rows only as far as there are open ones to take: with none open,
        # -Rows is maxRows, which no row shows, and travel past the Recent
        # lines had saved it down to 1 with nothing on the panel changing
        if (- $lines -eq $RecentDrawn) { $steps = - [int][Math]::Min([Math]::Max(0, [Math]::Min($Rows, $Open) - 1), [Math]::Truncate((- $down - $RecentDrawn * $lh) / $rh)) }
    }
    $n = [int][Math]::Max(1, [Math]::Min(30, $Rows + $steps))
    if ($Kept -gt 0) {
        if ($steps -eq 0) { $n = $Kept } elseif ($steps -gt 0) { $n = [Math]::Max($Kept, $n) }
    }
    $c = [int][Math]::Max(0, [Math]::Min(20, $RecentDrawn + $lines))
    if ($RecentKept -ge 0) {
        if ($lines -eq 0) { $c = $RecentKept } elseif ($lines -gt 0) { $c = [Math]::Max($RecentKept, $c) }
    }
    $head = if ($RecentDrawn -eq 0 -and $lines -gt 0) { $HeadHeight } elseif ($RecentDrawn -gt 0 -and $RecentDrawn + $lines -eq 0) { - $HeadHeight } else { 0 }
    return [pscustomobject]@{ Rows = $n; Recent = [int]$c; Steps = $steps; RecentSteps = $lines; Grow = ($steps * $rh + $lines * $lh + $head) / $Scale }
}

function Get-ChatOverlayRowWords {
    # What a row says past its tile - at the console list's line's right
    # end (Add-ChatOverlayRow), under a hover card's name
    # a Recent
    # line how long ago; any other only what its tile cannot. The tile's
    # colour already says idle, working, running or needs you, so those
    # words alone are not said, nor after a queued prompt's badge. A
    # cut-off's reset, a job's place in the queue and a chat's own detail
    # are. A row made without stateWords says its stateText. Pure.
    param($Row)
    if ([string](Get-ChatField $Row 'kind') -eq 'recent') { return [string]$Row.stateText }
    $w = [string](Get-ChatField $Row 'stateWords')
    if (-not $w) { $w = [string]$Row.stateText }
    $plain = 'idle', 'working', 'running', 'needs you'
    if ($w -in $plain) { return '' }
    $sep = " $($script:ChatqDot) "
    $i = $w.LastIndexOf($sep)
    if ($i -gt 0 -and $w.Substring($i + $sep.Length) -in $plain) { return $w.Substring(0, $i) }
    return $w
}

function Get-ChatOverlaySayWord {
    # the word a said line's card leads with (Add-ChatOverlayOpenSay), by
    # its Kind and Tone: an open under way or done, one that failed, a
    # delete or an archive done or not, a snooze, a reload's answer. Pure.
    param($Say)
    $warn = [string]$Say.Tone -eq 'warn'
    switch ([string]$Say.Kind) {
        'busy' { return 'OPENING' }
        'late' { return 'NO ANSWER' }
        'nostart' { return 'NOT OPENED' }
        'delete' { return $(if ($warn) { 'NOT DELETED' } else { 'DELETED' }) }
        'archive' { return $(if ($warn) { 'NOT ARCHIVED' } else { 'ARCHIVED' }) }
        'delete-tab' { return 'DELETED' }
        'archive-tab' { return 'ARCHIVED' }
        'snooze' { return 'SNOOZED' }
        'reload' { return 'RELOAD' }
    }
    # done: an exit code not 0 says why it did not open, in warn
    return $(if ($warn) { 'NOT OPENED' } else { 'OPENED' })
}

function New-ChatOverlayNoticeGlyph {
    # A marker's glyph, in -Brush, on a 12 x 12 canvas: a triangle with !
    # for a warning, a ring with a cross for an error, a ring with i for
    # what is only said (dim), an open padlock for the unlocked panel.
    # Tagged with which, for the tests.
    param([string]$Tone, $Brush)
    $which = if ($Tone -eq 'error') { 'error' } elseif ($Tone -in 'dim', 'faint') { 'info' } elseif ($Tone -eq 'unlocked') { 'unlocked' } else { 'warn' }
    $d = switch ($which) {
        'error' { 'M6,1 A5,5 0 1 1 5.99,1 Z M4.2,4.2 L7.8,7.8 M7.8,4.2 L4.2,7.8' }
        'info' { 'M6,1 A5,5 0 1 1 5.99,1 Z M6,5.4 V8.6 M6,3.5 V3.6' }
        'unlocked' { 'M2,5.5 H10 V10.8 H2 Z M3.8,5.5 V3.4 A2.2,2.2 0 0 1 8.2,3.4' }
        default { 'M6,1.2 L11.2,10.6 H0.8 Z M6,4.6 V7.1 M6,8.8 V8.9' }
    }
    $cv = [System.Windows.Controls.Canvas]::new()
    $cv.Width = 12
    $cv.Height = 12
    $cv.Tag = $which
    $p = [System.Windows.Shapes.Path]::new()
    $p.Data = [System.Windows.Media.Geometry]::Parse($d)
    $p.Stroke = $Brush
    $p.StrokeThickness = 1.3
    $p.StrokeStartLineCap = [System.Windows.Media.PenLineCap]::Round
    $p.StrokeEndLineCap = [System.Windows.Media.PenLineCap]::Round
    $p.StrokeLineJoin = [System.Windows.Media.PenLineJoin]::Round
    [void]$cv.Children.Add($p)
    return $cv
}

function Select-ChatOverlayActiveUsage {
    # The snapshot's usage (header.usage) the panel draws: a provider's while
    # a chat or job of it is among the rows - a Recent chat is not open, so
    # it keeps none up - or while its figure says usage was spent within 5 h
    # of it (spentAt, stamped by Set-ChatOverlayUsageSpent, near the entry's
    # own at): usage spent elsewhere - claude.ai on the web, the Antigravity
    # sidebar, another PC on the same account - shows too. A figure no one is
    # spending is a line to read past. The snapshot keeps every provider's:
    # overlay.json carries it to the next start (Restore-ChatOverlayUsage),
    # the phone and the alerts (Get-ChatqUsage). Pure.
    param($Snap)
    $open = @(@($Snap.rows) | Where-Object { $_ } | ForEach-Object { ([string](Get-ChatField $_ 'provider')).ToLowerInvariant() })
    $span = 5 * 3600000
    # "near" is measured from the snapshot's own at when it has one (else the
    # entry's): a figure no longer asked or read keeps its at and spentAt
    # for good, and measured against itself would hold its gauge up
    $snapAt = Get-ChatField $Snap 'at'
    return @(@($Snap.header.usage) | Where-Object {
            $from = if ($null -ne $snapAt) { [double]$snapAt } else { [double](Get-ChatField $_ 'at') }
            $_ -and ($open -contains ([string]$_.provider).ToLowerInvariant() -or
                ($null -ne (Get-ChatField $_ 'spentAt') -and ($from - [double](Get-ChatField $_ 'spentAt')) -le $span))
        })
}

function Test-ChatOverlayDeleteArmed {
    # whether a click on delete is the second one it asks for: the first,
    # on the same row, under -Ms ago. Pure.
    param([string]$ArmedKey, $ArmedAt, [string]$Key, [datetime]$Now, [int]$Ms = 4000)
    return ([bool]$ArmedKey -and $ArmedKey -eq $Key -and $ArmedAt -and ($Now - [datetime]$ArmedAt).TotalMilliseconds -lt $Ms)
}

function Test-ChatOverlayRowOpenable {
    # a row the open chip can show: a Claude chat, by its id, in a folder
    # its window can be found by; or a Codex or Antigravity chat's ended job,
    # whose watch tab is brought forward instead (watchJob), as the native
    # panel's row_openable does. Pure.
    param($Row)
    if (-not $Row) { return $false }
    $provider = [string](Get-ChatField $Row 'provider')
    $watch = ($provider -in 'codex', 'antigravity') -and [bool][string](Get-ChatField $Row 'watchJob')
    return (($provider -eq 'claude' -or $watch) -and
        [string](Get-ChatField $Row 'sessionId') -match '^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$' -and
        [bool][string](Get-ChatField $Row 'cwd'))
}
