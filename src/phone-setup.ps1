# Cyberdeck Mk.5, src/phone-setup.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region phone setup: starting the window ---------------------------------------
# chatnotify -Setup opens the phone alerts pages: the Join key, the device,
# replies from the phone and which events reach it, in one window rather than
# a handful of switches to remember. The window is the native Settings window
# of the overlay's exe, chatq-overlay.exe --settings phone
# (native/overlay/src/settings/), in a process of its own, so the shell that
# asked is free at once. What the phone pages do goes through
# src/phone-setup-ops.ps1, one op per process: the ops and the pure rules they
# call are below (docs/phone-setup-slint-spec.md). A save goes through
# Set-ChatqNotifyConfig, the same path chatnotify takes, so the two never
# disagree about the file. There is no other window: the WPF one this replaced
# was removed in 1.5.7, and without the exe the same settings are chatnotify's
# switches (chatnotify -?).

# held by the Settings window, on any page, from the moment its window is made
$script:ChatqPhoneSetupLockPath = Join-Path $script:ChatqData 'setup\window.up'
# tests only: a scriptblock that stands in for launching the window's process
$script:ChatqPhoneSetupSpawn = $null
# how long chatnotify -Setup waits to see the window take its lock before it
# says what went wrong instead
$script:ChatqPhoneSetupWaitSec = 6
# how long the tests' stand-in for the window keeps trying for that lock:
# chatnotify -Setup looks at the same file ten times a second while it waits,
# and one of those looks can hold it for the instant the stand-in asks
$script:ChatqPhoneSetupLockRetryMs = 1000

function Start-ChatqPhoneSetup {
    <#
    The phone alerts pages of the Settings window, in a process of its own:
    chatq-overlay.exe --settings phone --root <the data folder's parent>, the
    exe Get-ChatOverlayPanelExe finds (the one staged under
    bin/<script version>/). Windows only. One window at a time - the open one
    holds data/setup/window.up - and a second ask still starts the exe, which
    turns that window to Phone alerts, brings it back and ends. Waits a few
    seconds to see that lock taken before it says the window opened: a process
    that fails while it starts has no console, and "opens in its own window"
    followed by nothing is the worst answer. Prints one line; the extension
    reads it (extension.js phoneAlerts): "opens in its own window", "is still
    starting" and "already open" are the three that are not a failure.
    There is no other window to fall back on. Without the exe - an install
    whose download failed - it says so and names the chatnotify switches. It
    reads and writes no log: what failed it tells from the process's exit
    code (69: it could make no window), and data/logs/setup.log, which the
    process writes itself, says why.
    #>
    Set-StrictMode -Off
    if (-not $script:ChatqIsWindows) {
        Write-Host '  the setup dialog is Windows-only - chatnotify -? lists the same settings as switches' -ForegroundColor Yellow
        return
    }
    $held = Test-ChatqLockHeld $script:ChatqPhoneSetupLockPath
    $exe = ''
    if (Get-Command Get-ChatOverlayPanelExe -CommandType Function -EA SilentlyContinue) { $exe = [string](Get-ChatOverlayPanelExe) }
    if (-not $exe) {
        Write-Host '  phone setup did not open: chatq-overlay.exe is missing - chatnotify -? lists the same settings as switches' -ForegroundColor Yellow
        return
    }
    # the root quoted, as -ArgumentList joins its items with spaces; a drive's
    # own backslash doubled, or it would take the closing quote with it
    $root = (Split-Path -Parent $script:ChatqData) -replace '\\$', '\\'
    $launch = [pscustomobject]@{ Exe = $exe; Args = @('--settings', 'phone', '--root', ('"' + $root + '"')) }
    $proc = $null
    try {
        if ($script:ChatqPhoneSetupSpawn) { $proc = & $script:ChatqPhoneSetupSpawn $launch }   # tests: no real process
        # no -WindowStyle Hidden: SW_HIDE is honoured by a GUI exe's first ShowWindow
        else { $proc = Start-Process -FilePath $launch.Exe -ArgumentList $launch.Args -WorkingDirectory ([Environment]::GetFolderPath('UserProfile')) -PassThru }
    }
    catch {
        Write-Host "  cannot open phone setup: $($_.Exception.Message) - chatnotify -? lists the same settings as switches" -ForegroundColor Yellow
        return
    }
    if ($held) {
        Write-Host '  phone setup is already open - brought back' -ForegroundColor DarkGray
        return
    }
    if (-not ($proc -is [System.Diagnostics.Process])) { $proc = $null }
    $until = (Get-Date).AddSeconds([double]$script:ChatqPhoneSetupWaitSec)
    while ((Get-Date) -lt $until) {
        if (Test-ChatqLockHeld $script:ChatqPhoneSetupLockPath) {
            Write-Host '  phone setup opens in its own window' -ForegroundColor DarkGray
            return
        }
        if ($proc -and $proc.HasExited) {
            # 0: it handed the ask to a window still starting
            if ($proc.ExitCode -eq 0) { Write-Host '  phone setup is already open' -ForegroundColor DarkGray }
            elseif ($proc.ExitCode -eq 69) { Write-Host '  phone setup did not open: it could not make its window (exit 69) - data/logs/setup.log says why; chatnotify -? lists the same settings as switches' -ForegroundColor Yellow }
            else { Write-Host "  phone setup did not open - its process ended (exit $($proc.ExitCode)) - data/logs/setup.log may say why" -ForegroundColor Yellow }
            return
        }
        Start-Sleep -Milliseconds 100
    }
    Write-Host '  phone setup is still starting - if no window comes, data/logs/setup.log says why' -ForegroundColor DarkGray
}

function Open-ChatqPhoneSetupLock {
    <#
    data/setup/window.up, held with no sharing as the Settings window holds it
    for its life: the OS lets go of it even when the process dies hard, so a
    crash never leaves it "open". $null when another holder has it. Tried for
    a second before that is believed: chatnotify -Setup opens the same file
    ten times a second to see whether the window is up yet, and a look that
    lands on the very instant this one asks is not another window. The native
    window claims it in Rust (native/overlay/src/settings/shell.rs, once its
    window is made); nothing here calls this but the tests, which take the
    lock with it as the window's stand-in.
    #>
    New-ChatqDir (Split-Path -Parent $script:ChatqPhoneSetupLockPath)
    $until = (Get-Date).AddMilliseconds([double]$script:ChatqPhoneSetupLockRetryMs)
    while ($true) {
        try { return [System.IO.File]::Open($script:ChatqPhoneSetupLockPath, 'OpenOrCreate', 'ReadWrite', 'None') }
        catch {
            if ((Get-Date) -ge $until) { break }
            Start-Sleep -Milliseconds 50
        }
    }
    return $null
}

function Write-ChatqPhoneSetupLog {
    # data/logs/phone-setup.log: the phone ops' lines - neither the window's
    # process nor an op has a console to say anything in
    param([string]$Text)
    try {
        New-ChatqDir $script:ChatqLogDir
        [System.IO.File]::AppendAllText((Join-Path $script:ChatqLogDir 'phone-setup.log'), "$((Get-Date).ToString('o'))  $Text`n", (New-Object System.Text.UTF8Encoding $false))
    }
    catch {}
}

#endregion

#region the rules the window and its ops share (the vector phone-setup.json holds them; src/phone-setup-ops.ps1 runs one op per process)

function Get-ChatqPhoneSetupGroups {
    # Join's fixed groups, as a lookup lists them: offered before any lookup,
    # so group.phone is one pick away even with no network
    return @((ConvertFrom-ChatqJoinDevices '{"success":true,"records":[]}').Devices)
}

function Format-ChatqPhoneSetupDevice {
    # a device as the list shows it: its name and, when it adds anything, the model
    param($Device)
    $name = [string]$Device.Name
    $id = [string]$Device.Id
    if ($id -like 'group.*') { return "$name  ($id)" }
    if (-not $name) { return $id }
    $model = [string]$Device.Model
    if ($model -and $model -ne $name) { return "$name  $($script:ChatqDot)  $model" }
    return $name
}

function Split-ChatqJoinDevice {
    # join.device as its parts: one target, or a comma list of up to 5
    param([string]$Device)
    return @(($Device -split ',') | ForEach-Object { $_.Trim() } | Where-Object { $_ })
}

function Test-ChatqPhoneSetupSameDevice {
    # Are these ticks the saved devices? Each by id, or by name: chatnotify
    # -Device takes a name, and once a lookup lists that device the list
    # holds it under its id - the same device, so neither unsaved nor a
    # change.
    param($U, $Picked)
    $saved = @(Split-ChatqJoinDevice $U.Device)
    $Picked = @($Picked)
    if ($Picked.Count -ne $saved.Count) { return $false }
    foreach ($s in $saved) {
        if (-not @($Picked | Where-Object { [string]$_.Id -eq $s -or ($_.Name -and [string]$_.Name -eq $s) }).Count) { return $false }
    }
    return $true
}

function Test-ChatqPhoneSetupReplyChanged {
    # The replies box against the file: -Ticked the box, -On what the file
    # says, -Fresh replies never chosen, -Link a way to carry the pairing link.
    # On a first setup (replies never chosen) the box starts ticked, and that
    # default alone is clean while there is no way to the phone yet: nothing to
    # pair over, so nothing to save. With one saved - Join set up, never paired
    # - ticked is a change, since Save pairs it. Unticked is always a change
    # there: Save records the choice, off, so the default does not come back.
    param([bool]$Ticked, [bool]$On, [bool]$Fresh, [bool]$Link)
    if ($Fresh) {
        if (-not $Ticked) { return $true }
        return $Link
    }
    return ($Ticked -ne $On)
}

function Get-ChatqPhoneSetupDeviceList {
    <#
    The device list as rows and ticks, no window: what a lookup found (-Found),
    Join's groups after it (-Groups), and any saved device at the top that the
    lookup has not named - so what is in force always shows. @{ Rows; Ticks }:
    Rows are @{ Id; Name; Model; Type }, Ticks the indexes of the rows to tick:
    -Want (one target or a comma list) when given, else -Ticked (the ids that
    were), else the only real device when there is exactly one. -Saved and
    -SavedNames are join.device and join.deviceName split; a saved device's
    name is taken by index only when both have the same count.
    #>
    param([object[]]$Found, [string[]]$Saved, [string[]]$SavedNames, [string]$Want, [string[]]$Ticked, [object[]]$Groups)
    $list = [System.Collections.Generic.List[object]]::new()
    foreach ($d in @($Found)) {
        if (-not $d -or -not $d.Id) { continue }
        $list.Add([pscustomobject]@{ Id = [string]$d.Id; Name = [string]$d.Name; Model = [string]$d.Model; Type = [string]$d.Type })
    }
    foreach ($g in @($Groups)) {
        if (-not @($list | Where-Object { $_.Id -eq $g.Id }).Count) { $list.Add([pscustomobject]@{ Id = [string]$g.Id; Name = [string]$g.Name; Model = ''; Type = 'group' }) }
    }
    $wants = @(Split-ChatqJoinDevice $Want)
    $savedIds = @($Saved)
    $savedNames = @($SavedNames)
    $at = 0
    foreach ($w in $wants) {
        if (@($list | Where-Object { $_.Id -eq $w -or $_.Name -eq $w }).Count) { continue }
        $i = [array]::IndexOf($savedIds, $w)
        $name = if ($i -ge 0 -and $savedNames.Count -eq $savedIds.Count) { $savedNames[$i] } else { '' }
        $list.Insert($at, [pscustomobject]@{ Id = $w; Name = $name; Model = ''; Type = '' })
        $at++
    }
    $real = @($list | Where-Object { $_.Id -notlike 'group.*' -and $_.Name })
    $pick = @()
    if ($wants.Count) { $pick = $wants }
    elseif (@($Ticked).Count) { $pick = @(Split-ChatqJoinDevice (@($Ticked) -join ',')) }
    elseif (@($Found).Count -and $real.Count -eq 1) { $pick = @($real[0].Id) }
    # ticks these and only these, each by id or by name; none of them in the
    # list ticks nothing
    $ticks = @()
    if ($pick.Count) {
        for ($i = 0; $i -lt $list.Count; $i++) {
            $row = $list[$i]
            if (@($pick | Where-Object { $row.Id -eq $_ -or ($row.Name -and $row.Name -eq $_) }).Count) { $ticks += $i }
        }
    }
    return [pscustomobject]@{ Rows = $list.ToArray(); Ticks = @($ticks) }
}

function Get-ChatqPhoneSetupTicks {
    <#
    A tick in the device list, held to what Join takes, no window: a group
    goes alone - it reaches its devices already - so ticking one clears the
    rest and ticking a device clears the groups; and up to 5 devices, a sixth
    refused with a word why. -Rows the list (@{ Id }), -Ticked the indexes
    ticked before the click, -Clicked the row's index, -On what the click made
    it. @{ Ticks; Note }: the indexes ticked after, and the note or $null.
    #>
    param([object[]]$Rows, [int[]]$Ticked, [int]$Clicked, [bool]$On)
    $rows = @($Rows)
    $keep = [System.Collections.Generic.List[int]]::new()
    foreach ($i in @($Ticked)) { if ($i -ne $Clicked -and -not $keep.Contains([int]$i)) { $keep.Add([int]$i) } }
    $note = $null
    if ($On) {
        $isGroup = ([string]$rows[$Clicked].Id) -like 'group.*'
        $kept = [System.Collections.Generic.List[int]]::new()
        foreach ($i in $keep) { if (-not ($isGroup -or ([string]$rows[$i].Id) -like 'group.*')) { $kept.Add($i) } }
        $keep = $kept
        $keep.Add($Clicked)
        if ($keep.Count -gt 5) { $keep.Remove($Clicked) | Out-Null; $note = 'Up to 5 devices, or one group - untick one first.' }
    }
    return [pscustomobject]@{ Ticks = @($keep | Sort-Object); Note = $note }
}

function ConvertTo-ChatqPhoneSetupMap {
    # a form as a hashtable: a parsed JSON object, or one already
    param($O)
    if ($O -is [hashtable]) { return $O }
    if ($O -is [System.Collections.IDictionary]) { $d = @{}; foreach ($k in $O.Keys) { $d[[string]$k] = $O[$k] }; return $d }
    $h = @{}
    if ($null -ne $O) { foreach ($p in $O.PSObject.Properties) { $h[$p.Name] = $p.Value } }
    return $h
}

function Get-ChatqPhoneSetupChangeSet {
    <#
    What a save hands Set-ChatqNotifyConfig: only what differs from the file,
    keyed like chatnotify's own switches, from plain values. -Form the
    controls now and -Was what the file had, as the setup op's
    `read` gives them (4.4: hasKey, device, deviceName, devices, events,
    quiet, present, live, toast, replyOn, replyFresh, trustJoin, permit,
    permitChats, ask,
    hasTopic, server, command, commandLinks, and the board's and the extras'),
    -Form adding what was typed (key, topic, token), `devices` rows with
    `ticked`, and for the extras' Urgent and Say the ones that can be ticked
    now (urgentUsable, sayUsable, sayEnabled - see Add-ChatqExtrasChangeSet).
    The board's and the extras' parts are added only when the form has them
    (full, usage). -Paired: a phone is paired, as the file said when the form
    was read. @{ Changes; Error; Code; Pair; PairDefault }: the first refusal
    - need-device, need-event, bad-quiet, ntfy-no-topic, ntfy-https,
    bad-usage, bad-quiet-hours - saves nothing.
    #>
    param($Form, $Was, [bool]$Paired)
    $F = ConvertTo-ChatqPhoneSetupMap $Form
    $W = ConvertTo-ChatqPhoneSetupMap $Was
    $refuse = { param($code, $text) @{ Changes = @{}; Error = $text; Code = $code; Pair = $false; PairDefault = $false } }
    $order = @($script:ChatqPhoneEvents)
    $c = @{}
    $key = ([string]$F.key).Trim()
    if ($key) { $c.ApiKey = $key }
    # the ticked devices, as one comma list; their names beside them, for
    # the list's next opening before a lookup - all or none, so each name
    # stays with its device
    $d = @(@($F.devices) | Where-Object { $_ -and $_.ticked -and $_.id })
    $ids = @($d | ForEach-Object { [string]$_.id }) -join ','
    $names = if (@($d | Where-Object { -not $_.name -or ([string]$_.name).Contains(',') }).Count) { '' } else { @($d | ForEach-Object { [string]$_.name }) -join ',' }
    $saved = [string]$W.device
    # none ticked would save nothing while the old device kept getting alerts
    if (-not $d.Count -and $saved) { return (& $refuse 'need-device' 'Tick at least one device.') }
    if ($d.Count -and -not (Test-ChatqPhoneSetupSameDevice ([pscustomobject]@{ Device = $saved }) $d)) {
        $c.Device = $ids
        # '' forgets the old names rather than leave them on new devices
        $c.DeviceName = $names
    }
    elseif ($d.Count -and $ids -eq $saved -and $names -and $names -ne [string]$W.deviceName) { $c.DeviceName = $names }
    $pair = $false
    $on = [bool]$F.replyOn
    $wasOn = [bool]$W.replyOn
    if ($on -and -not $wasOn) {
        if ($Paired) { $c.Reply = 'on' } else { $pair = $true }
    }
    elseif (-not $on -and ($wasOn -or [bool]$W.replyFresh)) { $c.Reply = 'off' }
    $ev = @($order | Where-Object { @($F.events) -contains $_ })
    if (($ev -join ',') -ne ((@($order | Where-Object { @($W.events) -contains $_ })) -join ',')) {
        # none is refused rather than saved: Set-ChatqNotifyConfig reads an
        # empty list as every event, the opposite of what the boxes say
        if (-not $ev.Count) { return (& $refuse 'need-event' 'Tick at least one event.') }
        # every one ticked is no filter at all, so events added later go too
        $c.Events = if ($ev.Count -eq $order.Count) { @('all') } else { [string[]]$ev }
    }
    $qm = 0
    if (-not [int]::TryParse(([string]$F.quiet).Trim(), [ref]$qm) -or $qm -lt 0 -or $qm -gt 1440) {
        return (& $refuse 'bad-quiet' 'Quiet minutes: a whole number from 0 to 1440.')
    }
    $qw = 0
    [void][int]::TryParse(([string]$W.quiet).Trim(), [ref]$qw)
    if ($qm -ne $qw) { $c.QuietMinutes = $qm }
    $present = [bool]$F.present
    if ($present -ne [bool]$W.present) { $c.WhilePresent = $present }
    $live = [bool]$F.live
    if ($live -ne [bool]$W.live) { $c.LiveAlerts = $live }
    $tj = [bool]$F.trustJoin
    if ($tj -ne [bool]$W.trustJoin) { $c.TrustJoin = $tj }
    $permit = [bool]$F.permit
    if ($permit -ne [bool]$W.permit) { $c.Permit = if ($permit) { 'on' } else { 'off' } }
    # approvals in your own chats; a window of an older build sends no box,
    # which is not the box cleared
    if ($F.ContainsKey('permitChats')) {
        $chats = [bool]$F.permitChats
        if ($chats -ne [bool]$W.permitChats) { $c.PermitChats = if ($chats) { 'on' } else { 'off' } }
    }
    # Ask: Save takes it out again and runs it in the background, the install
    # being several claude plugin commands (the window runs it as the ask op)
    $ask = [bool]$F.ask
    if ($ask -ne [bool]$W.ask) { $c.Ask = if ($ask) { 'on' } else { 'off' } }
    $toast = [bool]$F.toast
    if ($toast -ne [bool]$W.toast) { $c.Toast = if ($toast) { 'on' } else { 'off' } }
    $topic = ([string]$F.topic).Trim()
    if ($topic) { $c.Ntfy = $topic }
    $server = ([string]$F.server).Trim().TrimEnd('/')
    $serverWas = [string]$W.server
    $token = ([string]$F.token).Trim()
    if (($server -and $server -ne $serverWas) -or $token) {
        # a server or token alone would make an ntfy channel with no topic,
        # which then fails on every alert
        if (-not $topic -and -not [bool]$F.hasTopic) { return (& $refuse 'ntfy-no-topic' 'ntfy: a server or token needs the topic too.') }
        if ($server -and $server -ne $serverWas) {
            # https only: over plain http the alert, its reply link and the
            # token cross the network for anyone on the way to read
            if ($server -notmatch '^https://[^/\s]') { return (& $refuse 'ntfy-https' 'ntfy server: https only, like https://ntfy.sh') }
            $c.NtfyServer = $server
        }
        if ($token) { $c.NtfyToken = $token }
    }
    elseif (-not $server -and $serverWas) { $c.NtfyServer = 'https://ntfy.sh' }
    if ([string]$F.command -ne [string]$W.command) { $c.Command = [string]$F.command }
    $links = [bool]$F.commandLinks
    if ($links -ne [bool]$W.commandLinks) { $c.CommandLinks = if ($links) { 'on' } else { 'off' } }
    if ($F.ContainsKey('full')) { Add-ChatqBoardChangeSet $F $W $c }
    if ($F.ContainsKey('usage')) {
        $xe = Add-ChatqExtrasChangeSet $F $W $c
        if ($xe) { return (& $refuse $xe.Code $xe.Error) }
    }
    return @{ Changes = $c; Error = $null; Code = $null; Pair = $pair; PairDefault = [bool]($pair -and [bool]$W.replyFresh) }
}

function Get-ChatqPhoneSetupReplyLine {
    <#
    The replies line and its colour, no window: @{ Text; Tone }. -Ticked the
    box, -On what the file says, -Paired a phone is, -Waiting a pairing is
    open and unanswered, -Link a way to carry the pairing link exists
    (Test-ChatqLinkChannel), -Status Get-ChatqPhoneStatusText's line. -Fresh
    (replies never chosen) does not change the line: the box's default is
    told apart by the dirty rule (Test-ChatqPhoneSetupReplyChanged), not here.
    What the window itself is doing - sending, confirming, a pairing alert
    that did not go out - comes before this, in its caller.
    #>
    param([bool]$Ticked, [bool]$On, [bool]$Fresh, [bool]$Paired, [bool]$Waiting, [bool]$Link, [string]$Status)
    $t = 'on'
    if ($Ticked -and -not $On) {
        $t = if ($Paired) { 'on once saved' }
        elseif ($Link) { 'not paired - taps on alerts open nothing; Save pairs it' }
        else { 'not paired - Save pairs it once Join is set' }
    }
    elseif (-not $Ticked -and $On) { $t = 'off once saved' }
    elseif (-not $On) { $t = 'off' }
    elseif ($Status -eq 'not paired' -and $Link) { $t = 'not paired - taps on alerts open nothing' }
    elseif ($Status) { $t = $Status }
    $tone = if ($Ticked -and -not $Paired -and -not $Waiting -and $Link) { 'warn' }
    elseif ($Ticked -ne $On -or -not $On) { 'dim' } elseif ($Paired) { 'ok' } else { 'warn' }
    return [pscustomobject]@{ Text = $t; Tone = $tone }
}

function Get-ChatqPhoneSetupCandidates {
    # The answers to the open pairing, from the backend: @{ Id; Label; Code;
    # At }, the code as the phone shows it ("123 456") and At as local
    # time. None when the backend cannot say - an older script, or
    # replies.json unreadable for a moment.
    param($U)
    $out = @()
    if (-not (Get-Command Get-ChatqPairCandidates -EA SilentlyContinue)) { return $out }
    $raw = @()
    try { $raw = @(Get-ChatqPairCandidates $U.Cfg) } catch { return $out }
    foreach ($c in $raw) {
        if (-not $c -or -not $c.Id) { continue }
        $code = ([string]$c.Code) -replace '\s', ''
        if ($code -match '^\d{6}$') { $code = $code.Substring(0, 3) + ' ' + $code.Substring(3) }
        # local already: a second ToLocalTime would shift a time with no
        # zone on it by the UTC offset
        $at = ConvertTo-ChatqDate $c.At
        $out += [pscustomobject]@{ Id = [string]$c.Id; Label = $(if ($c.Label) { [string]$c.Label } else { 'a phone' }); Code = $code; At = $at }
    }
    return $out
}

#endregion

#region the ops (src/phone-setup-ops.ps1 runs one per process)

function Get-ChatqPhoneSetupOpMessages {
    # Set-ChatqNotifyConfig's lines as the ops hand them out: @{ text; tone; code }
    param($Messages, [scriptblock]$Scrub)
    return @(@($Messages) | Where-Object { $_ -and $_.Text } | ForEach-Object {
            $tone = switch ([string]$_.Color) { 'Green' { 'ok' } 'Yellow' { 'warn' } default { 'dim' } }
            [ordered]@{ text = (& $Scrub ([string]$_.Text)); tone = $tone; code = $(if ($_.Code) { [string]$_.Code } else { $null }) }
        })
}

function Get-ChatqPhoneSetupRead {
    <#
    The `read` op's payload, @{ form; reply }: every value the window's form
    shows, with its defaults, and what the replies line needs. A secret, the
    pairing link and a topic are never in it. Dates are ISO strings.
    #>
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $has = { param($o, $n) $o -and $o.PSObject.Properties[$n] -and $null -ne $o.$n -and '' -ne $o.$n }
    $join = if (& $has $Cfg 'join') { $Cfg.join } else { $null }
    $device = if (& $has $join 'device') { [string]$join.device } else { '' }
    $deviceName = if (& $has $join 'deviceName') { [string]$join.deviceName } else { '' }
    $rows = Get-ChatqPhoneSetupDeviceList -Found @() -Saved @(Split-ChatqJoinDevice $device) -SavedNames @(Split-ChatqJoinDevice $deviceName) -Want $device -Ticked @() -Groups @(Get-ChatqPhoneSetupGroups)
    $rc = Get-ChatqReplyConfig $Cfg
    $pe = if ($Cfg.PSObject.Properties['phoneEvents'] -and $null -ne $Cfg.phoneEvents) { @($Cfg.phoneEvents | ForEach-Object { [string]$_ }) } else { $null }
    $events = @($script:ChatqPhoneEvents)
    $pmc = Get-ChatqPermitConfig $Cfg
    $ntfy = if (& $has $Cfg 'ntfy') { $Cfg.ntfy } else { $null }
    $uc = Get-ChatqUsageAlertConfig $Cfg
    $tc = Get-ChatqTaskAlertConfig $Cfg
    $qh = Get-ChatqQuietHours $Cfg
    $urgent = if ($Cfg.PSObject.Properties['quietHours'] -and $Cfg.quietHours -and $Cfg.quietHours.PSObject.Properties['urgent'] -and $null -ne $Cfg.quietHours.urgent) { @(@($Cfg.quietHours.urgent) | ForEach-Object { [string]$_ }) } else { @('failed') }
    $say = if ($join -and $join.PSObject.Properties['say'] -and $null -ne $join.say) { @(@($join.say) | ForEach-Object { [string]$_ }) } else { @() }
    $form = [ordered]@{
        hasKey = [bool]((& $has $join 'apiKey') -and $join.apiKey.value)
        device = $device; deviceName = $deviceName
        devices = @($rows.Rows | ForEach-Object { [ordered]@{ id = [string]$_.Id; name = [string]$_.Name; model = [string]$_.Model; type = [string]$_.Type } })
        allEvents = $events
        events = @($events | Where-Object { $null -eq $pe -or $pe -contains $_ })
        quiet = [string][int](Get-ChatqQuietMinutes $Cfg)
        present = [bool](Test-ChatqPhoneWhilePresent $Cfg)
        live = [bool](-not ($Cfg.PSObject.Properties['liveAlerts'] -and $Cfg.liveAlerts -eq $false))
        toast = [bool](-not ($Cfg.PSObject.Properties['toast'] -and $Cfg.toast -eq $false))
        replyOn = [bool]$rc.Wanted; replyFresh = [bool](-not $rc.Chosen)
        trustJoin = [bool]$rc.TrustJoin
        permit = [bool]$pmc.On; permitWait = [int]$pmc.WaitMinutes; permitChats = [bool]$pmc.Chats
        ask = [bool](Get-ChatqAskConfig $Cfg).On
        full = [bool]$rc.Full; compose = [bool]$rc.Compose; listen = [bool]($rc.Listen -eq 'always'); tunnel = [string]$rc.Tunnel; relay = [string]$rc.Relay
        hasTopic = [bool]((& $has $ntfy 'topic') -and $ntfy.topic.value)
        hasToken = [bool]((& $has $ntfy 'token') -and $ntfy.token.value)
        server = $(if (& $has $ntfy 'server') { ([string]$ntfy.server).TrimEnd('/') } else { '' })
        command = $(if (& $has $Cfg 'command') { [string]$Cfg.command } else { '' })
        commandLinks = [bool]((& $has $Cfg 'commandLinks') -and $Cfg.commandLinks -eq $true)
        usage = [bool]$uc.Alerts; usageAt = (@($uc.At) -join ', '); reset = [bool]$uc.Reset
        tasks = [bool]$tc.Alerts; taskMin = [string]$tc.MinSeconds
        quietHours = [bool]$qh
        from = $(if ($qh) { $qh.Text.Split('-')[0] } else { '00:00' })
        to = $(if ($qh) { $qh.Text.Split('-')[1] } else { '07:00' })
        urgent = @($events | Where-Object { $urgent -contains $_ })
        say = @(($events + 'test') | Where-Object { $say -contains $_ })
        sayEvents = @($events + 'test')
    }
    $status = ''
    try { $status = [string](Get-ChatqPhoneStatusText $Cfg) } catch {}
    $cands = @(Get-ChatqPhoneSetupCandidates ([pscustomobject]@{ Cfg = $Cfg }) | ForEach-Object {
            [ordered]@{ id = [string]$_.Id; label = [string]$_.Label; code = [string]$_.Code; at = $(if ($_.At) { ([datetime]$_.At).ToString('o') } else { $null }) }
        })
    $reply = [ordered]@{
        linkChannel = [bool](Test-ChatqLinkChannel $Cfg -NoPush); phoneChannel = [bool](Test-ChatqPhoneChannel $Cfg)
        paired = [bool]$rc.Paired; pairId = $(if ($rc.PairId) { [string]$rc.PairId } else { $null })
        until = $(if ($rc.PairUntil) { ([datetime]$rc.PairUntil).ToString('o') } else { $null })
        trusted = [bool]$rc.PairTrusted; qr = [bool]$rc.PairQr
        status = $status; candidates = $cands
    }
    return @{ form = $form; reply = $reply }
}

function Invoke-ChatqPhoneSetupOp {
    <#
    One op of the native setup window (docs/phone-setup-slint-spec.md 4): the
    object it sent, as a parsed JSON object or a hashtable, in; one hashtable
    out, ready for ConvertTo-Json: { ok; code; error; lines; ...the op's own
    fields }. The window asks chatqd for pairing's six ops and comes here for
    those only where chatqd does not take them (native/SPEC.md "The pair
    verb"). Never throws: a fault is { ok = $false; code = 'fault' }.
    Every error and message is scrubbed of apikey=<value> before it leaves,
    and an ok = $false is appended to data/logs/phone-setup.log as
    "<op>: <code> - <error>". Dates are ISO strings, never a DateTime.
    A backend that starts the watcher writes "cannot start the watcher: <why>"
    with Write-Host; the pairing ops take that line into `watcher`.
    #>
    param($In)
    Set-StrictMode -Off
    $op = ''
    # the Yellow message beside a refusal's short Error word (4.5): the window
    # shows the word, the log the words
    $why = ''
    $r = [ordered]@{ ok = $true; code = $null; error = $null; lines = @() }
    $scrub = { param($t) [regex]::Replace([string]$t, 'apikey=[^&\s''"]+', 'apikey=...') }
    $fail = { param($code, $err) $r.ok = $false; $r.code = [string]$code; $r.error = (& $scrub $err) }
    $iso = { param($d) if ($d) { ([datetime]$d).ToString('o') } else { $null } }
    # the call with Write-Host's lines taken out of the way; the one that says
    # the watcher would not start is what comes back as `watcher`
    $quietly = {
        param([scriptblock]$Do)
        $o = @(& $Do 6>&1)
        $hostLines = @($o | Where-Object { $_ -is [System.Management.Automation.InformationRecord] } | ForEach-Object { ([string]$_.MessageData).Trim() })
        $w = @($hostLines | Where-Object { $_ -like 'cannot start the watcher*' })[-1]
        if ($w) { $w = (& $scrub ($w -replace '^cannot start the watcher:?\s*', '')) }
        return @{ Out = @($o | Where-Object { $_ -isnot [System.Management.Automation.InformationRecord] }); Watcher = $(if ($w) { [string]$w } else { $null }) }
    }
    $report = { $r.lines = @($script:ChatqAlertReport | Where-Object { $_ } | ForEach-Object { & $scrub ([string]$_) }) }
    try {
        $i = ConvertTo-ChatqPhoneSetupMap $In
        $op = [string]$i.op
        switch ($op) {
            'read' {
                $x = Get-ChatqPhoneSetupRead
                $r.form = $x.form; $r.reply = $x.reply
            }
            'save' {
                $form = ConvertTo-ChatqPhoneSetupMap $i.form
                $was = ConvertTo-ChatqPhoneSetupMap $i.was
                $paired = $false
                try { $paired = [bool](Get-ChatqReplyConfig).Paired } catch {}
                $cs = Get-ChatqPhoneSetupChangeSet $form $was -Paired $paired
                $r.nothing = $false; $r.warn = $null; $r.next = [ordered]@{ pair = $false; ask = $null; askHeld = $false }
                if ($cs.Error) { & $fail $cs.Code $cs.Error; break }
                $pressed = [bool]$i.pair
                $pair = [bool]($pressed -or $cs.Pair)
                # the question hook is not among what Set-ChatqNotifyConfig gets here: its
                # install runs several claude plugin commands, so the window runs it
                # after the rest is saved, as `ask`
                $askWant = $null
                if ($cs.Changes.ContainsKey('Ask')) { $askWant = [string]$cs.Changes.Ask; $cs.Changes.Remove('Ask') }
                # a way to the phone: the one saved, or the one this Save saves; the
                # command given the link is one
                $cmdWay = [bool]$form.commandLinks -and ([string]$form.command).Trim()
                $noWay = $pair -and -not ([bool]$was.hasKey -or [bool]$was.hasTopic -or ([string]$form.key).Trim() -or ([string]$form.topic).Trim() -or $cmdWay)
                $holdAsk = $false
                # the tick is only the first-setup default and Pair phone was not pressed:
                # no warning, the rest saves
                if ($noWay -and $cs.PairDefault -and -not $pressed) { $noWay = $false; $pair = $false; $holdAsk = $true }
                if ($noWay) { $pair = $false; $cs.Changes.Remove('Reply') }
                # replies on goes into the file before the pairing starts, so the setting
                # stands whatever becomes of the push
                elseif ($pair -and -not [bool]$was.replyOn) { $cs.Changes.Reply = 'on' }
                if (-not $cs.Changes.Count -and -not $pair -and -not $noWay -and -not $askWant) { $r.nothing = $true; break }
                if ($cs.Changes.Count) {
                    $res = try { Set-ChatqNotifyConfig $cs.Changes 6>$null } catch { [pscustomobject]@{ Error = $_.Exception.Message; Messages = @() } }
                    $msgs = @(Get-ChatqPhoneSetupOpMessages $res.Messages $scrub)
                    $warn = @($msgs | Where-Object { $_.tone -eq 'warn' })
                    if ($res.Error) {
                        & $fail $(if ([string]$res.Error -eq 'config.json is busy') { 'config-busy' } else { 'refused' }) $res.Error
                        $r.messages = $msgs
                        $why = @($warn | ForEach-Object { $_.text }) -join '; '
                        break
                    }
                    if ($warn) { $r.warn = $warn[-1] }
                }
                $r.next = [ordered]@{ pair = $pair; ask = $askWant; askHeld = [bool]($askWant -and ($pair -or $noWay -or $holdAsk)) }
                $x = Get-ChatqPhoneSetupRead
                $r.read = $x
                if ($noWay) { & $fail 'no-way' 'Pairing needs Join or an ntfy topic first.' }
            }
            'devices' {
                $key = ''
                $typed = ([string]$i.key).Trim()
                if ($typed) { $key = [string](ConvertFrom-ChatqJoinPaste $typed).Key }
                else {
                    $cfg = Get-ChatqConfig
                    if ($cfg.PSObject.Properties['join'] -and $cfg.join -and $cfg.join.apiKey -and $cfg.join.apiKey.value) { $key = [string](Unprotect-ChatqSecret $cfg.join.apiKey) }
                }
                $d = Get-ChatqJoinDevices $key
                $r.devices = @()
                if ($d.Error) { & $fail $d.Code $d.Error; break }
                $r.devices = @(@($d.Devices) | ForEach-Object { [ordered]@{ id = [string]$_.Id; name = [string]$_.Name; model = [string]$_.Model; type = [string]$_.Type } })
            }
            'test' {
                $script:ChatqAlertReport = @()
                $script:ChatqLastAlertError = $null
                $ok = [bool](@(Send-ChatqAlert 'test' "chatq reaches this device $($script:ChatqDot) $([Environment]::MachineName)" 1 -Loud 6>$null)[-1])
                $r.sent = $ok
                if (-not $ok) {
                    $e = [string]$script:ChatqLastAlertError
                    & $fail $(if ($e -eq 'no phone channel set up') { 'no-channel' } else { 'not-sent' }) $e
                }
                & $report
            }
            'pair' {
                $script:ChatqAlertReport = @()
                $q = & $quietly { Start-ChatqReplyPairing }
                $p = @($q.Out)[-1]
                $r.sent = [bool]$p.Sent; $r.until = (& $iso $p.Until); $r.trusted = [bool]$p.Trusted; $r.watcher = $q.Watcher
                $r.paired = $false
                try { $r.paired = [bool](Get-ChatqReplyConfig).Paired } catch {}
                if ($p.Error) { & $fail $(if ($p.Code) { $p.Code } else { 'not-sent' }) $p.Error }
                & $report
            }
            'pairqr' {
                $r.until = $null; $r.qr = $null; $r.watcher = $null
                $plan = Get-ChatqPairQrPlan (Get-ChatqConfig)
                if (-not $plan.Version) { & $fail 'qr-too-long' 'the pairing link is too long for a QR code'; break }
                $script:ChatqAlertReport = @()
                $q = & $quietly { Start-ChatqReplyPairing -Qr }
                $p = @($q.Out)[-1]
                $r.watcher = $q.Watcher
                if ($p.Error) { & $fail $(if ($p.Code) { $p.Code } else { 'qr' }) $p.Error; break }
                $r.until = (& $iso $p.Until)
                # dark = 1, one string a row; the link itself never leaves
                $n = [int]$p.Qr.Size
                $m = $p.Qr.Modules
                $rows = @(for ($y = 0; $y -lt $n; $y++) { -join (0..($n - 1) | ForEach-Object { if ($m[$y * $n + $_]) { '1' } else { '0' } }) })
                $r.qr = [ordered]@{ version = [int]$p.Qr.Version; size = $n; rows = $rows }
                & $report
            }
            'confirm' {
                $script:ChatqAlertReport = @()
                $p = @(Confirm-ChatqPairCandidate -Id ([string]$i.id) 6>$null)[-1]
                $r.label = $null; $r.sent = $null
                if (-not $p) { & $fail 'no-answer' 'no answer from the pairing code' }
                elseif ($p.Error) { & $fail $(if ($p.Code) { $p.Code } else { 'refused' }) $p.Error }
                else { $r.label = [string]$p.Label; $r.sent = [bool]$p.Sent }
                & $report
            }
            'ask' {
                $on = [bool]$i.on
                $res = Set-ChatqNotifyConfig @{ Ask = $(if ($on) { 'on' } else { 'off' }) } 6>$null
                $r.messages = @(Get-ChatqPhoneSetupOpMessages $res.Messages $scrub)
                $r.on = $false
                try { $r.on = [bool](Get-ChatqAskConfig (Get-ChatqConfig)).On } catch {}
                if ($res.Error) {
                    & $fail $(if ([string]$res.Error -eq 'config.json is busy') { 'config-busy' } else { 'refused' }) $res.Error
                    $why = @($r.messages | Where-Object { $_.tone -eq 'warn' } | ForEach-Object { $_.text }) -join '; '
                }
            }
            'forget' {
                $p = Remove-ChatqReplyPhone
                $r.was = [bool]$p.Was
                if ($p.Error) { & $fail $(if ($p.Code) { $p.Code } else { 'refused' }) $p.Error }
            }
            'cancel' {
                $p = Stop-ChatqReplyPairing
                $r.was = [bool]$p.Was
                if ($p.Error) { & $fail $(if ($p.Code) { $p.Code } else { 'refused' }) $p.Error }
            }
            default { & $fail 'fault' "no such op: $op" }
        }
    }
    catch { & $fail 'fault' $_.Exception.Message }
    if (-not $r.ok) { Write-ChatqPhoneSetupLog "$($op): $($r.code) - $($r.error)$(if ($why) { " ($why)" })" }
    return $r
}

#endregion
