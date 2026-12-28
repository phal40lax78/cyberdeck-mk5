# Cyberdeck Mk.5, src/overlay-data.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region overlay: configuration -------------------------------------------------
# cyberdeck: a small always-on-top panel with usage live at the top, then
# every open Claude chat - project, title, newest prompt, and whether it is
# working, waiting on you or idle - the queue under them, and the newest
# chats not open under those. A collector with
# no UI builds a snapshot, and a renderer draws it: WPF on Windows, a JXA
# panel on macOS. Looking changes nothing - no chat, job or config; the
# files a pass writes are its own, below. What you answer does: the reset
# ask (Complete-ChatqResetAsk) queues continues and writes its markers in
# data/auto, and the settings box writes the config.

$script:ChatOverlayPath = Join-Path $script:ChatqData 'overlay.json'
$script:ChatOverlayStatePath = Join-Path $script:ChatqData 'overlay-state.json'
$script:ChatOverlayLockPath = Join-Path $script:ChatqData 'overlay.lock'
$script:ChatOverlayPidPath = Join-Path $script:ChatqData 'overlay.pid'
$script:ChatOverlayCmdPath = Join-Path $script:ChatqData 'overlay-cmd'
# overlay-cmd there and the last pass could not take it (Receive-ChatOverlayCommands)
$script:ChatOverlayCmdStuck = $false
$script:ChatOverlayMacJsPath = Join-Path $script:ChatqData 'overlay-mac.js'
# VS Code windows' Claude tabs with no process, one file a window
# (Read-ChatOpenTabs)
$script:ChatOverlayOpenTabsDir = Join-Path $script:ChatqData 'open-tabs'
# Claude's usage endpoint: what /usage and the panel's usage view ask
$script:ChatOverlayUsageUrl = 'https://api.anthropic.com/api/oauth/usage'
# how far back a first read of one transcript goes looking for its prompt
$script:ChatOverlayScanBudget = 16MB
# how long one pass may spend reading transcripts before it leaves the rest
# for the next: the Windows panel draws on the same thread
$script:ChatOverlaySliceMs = 250
$script:ChatOverlayStopWaitMs = 8000
# How long a Rust host's start is watched for it to take overlay.lock
# (Wait-ChatOverlayRustStart): the host tries the lock first (5 tries 200 ms
# apart), so longer is an exe that is not working; the margin is an antivirus
# scan on a first run
$script:ChatOverlayRustWatchMs = 15000
# How long a start waits for the exe's own launcher (Start-ChatOverlayLauncher):
# it ends as soon as the host holds the lock, and one that cannot do its work -
# a stale exe with no --launch, a missing DLL - ends well inside this
$script:ChatOverlayLauncherMs = 1000
# A row's prompt line while its chat runs a command not yet written down.
# Nothing on disk names it until it ends, so it is not guessed at.
# Deferred: DEFERRED.md "Naming a command while it runs"
$script:ChatOverlayPendingText = 'command running'
$script:ChatOverlayLogSeen = @{}
# tests: bytes the transcript reader took, a stand-in launch, a stand-in
# usage endpoint
$script:ChatOverlayBytesRead = 0
# tests: how many times a hover card read a transcript (Read-ChatOverlayCardTail)
$script:ChatOverlayCardReads = 0
$script:ChatOverlaySpawn = $null
# tests: a stand-in start of the Rust host's exe, given its exe and -Open;
# returns what stands for the process (HasExited, ExitCode, Id) or the
# message of a start that failed
$script:ChatOverlayRustSpawnSeam = $null
# tests: a stand-in for the exe's launcher, given its exe and -Open; returns
# Start-ChatOverlayLauncher's answer
$script:ChatOverlayLauncherSeam = $null
# set by every Start-ChatOverlayProcess: whether it started nothing for want of
# chatq-overlay.exe for this version (Start-ChatOverlayAuto says off, not failed)
$script:ChatOverlayNoExe = $false
$script:ChatOverlayUsageSeam = $null
# tests: a stand-in for gh's answer about Copilot
$script:ChatOverlayCopilotSeam = $null
# tests: a stand-in for codex app-server's answer about Codex's windows,
# given the Codex home it was asked under (Start-ChatqCodexUsageFetch)
$script:ChatOverlayCodexUsageSeam = $null
# tests: a stand-in for agy usage --json's answer (Start-ChatqAgyUsageFetch)
$script:ChatOverlayAgyUsageSeam = $null
# tests: the pid whose window is in front (Get-ChatForegroundPid)
$script:ChatForegroundSeam = $null
# tests: the processes the unread rule walks chats' parents in, shaped as
# Windows' list hands them back (Get-ChatProcessTable); $null out of it is
# a list that could not be had
$script:ChatProcessTableSeam = $null
# tests: whether a Recent chat's folder is there (Test-ChatOverlayFolder),
# and whether a drive letter is a network drive
$script:ChatOverlayFolderSeam = $null
$script:ChatOverlayNetDriveSeam = $null
# how long whether a Recent chat's folder is there is taken as known
$script:ChatOverlayFolderTtlSeconds = 180
# tests: when this sign-in began (Get-ChatqSignInAt)
$script:ChatqSignInSeam = $null
# tests: stand-ins for Windows' commit figures, @{ Limit; Free } in bytes
# or $null (Get-ChatMemoryCommit), for the programs holding the most
# memory (Get-ChatMemoryTop), and for each program's bytes summed by name
# with each of its processes', @{ <name> = @{ Bytes; Procs = @{ <pid> =
# bytes } } } (Get-ChatMemorySums), or under that for Windows' processes
# themselves, each with ProcessName, Id, PrivateMemorySize64 and Dispose
$script:ChatMemorySeam = $null
$script:ChatMemoryTopSeam = $null
$script:ChatMemorySumsSeam = $null
$script:ChatMemoryProcsSeam = $null

function Get-ChatOverlayConfig {
    # config.json -> overlay, with the defaults filled in and every number
    # held to a range the panel can draw. What the user chose lives here:
    # shell commands write it, and the panel's settings box its opacity and
    # theme. Where the panel sits is overlay-state.json.
    param($Cfg)
    if (-not $Cfg) { $Cfg = Get-ChatqConfig }
    $o = if ($Cfg.PSObject.Properties['overlay'] -and $Cfg.overlay) { $Cfg.overlay } else { [pscustomobject]@{} }
    $get = { param($n, $d) if ($o.PSObject.Properties[$n] -and $null -ne $o.$n) { $o.$n } else { $d } }
    $clamp = { param($v, $lo, $hi) [Math]::Max($lo, [Math]::Min($hi, $v)) }
    $theme = ([string](& $get 'theme' 'vscode')).ToLowerInvariant()
    $anim = ([string](& $get 'animations' 'on')).ToLowerInvariant()
    $lines = ([string](& $get 'panelLines' 'off')).ToLowerInvariant()
    $view = ([string](& $get 'usageView' 'lines')).ToLowerInvariant()
    $panel = ([string](& $get 'panel' '')).ToLowerInvariant()
    # not $host: that is PowerShell's own
    $hostDef = if ($script:ChatqIsWindows) { 'rust' } else { 'ps' }
    $hostWord = ([string](& $get 'host' $hostDef)).ToLowerInvariant()
    [pscustomobject]@{
        width        = [int](& $clamp ([int](& $get 'width' 380)) 260 800)
        maxRows      = [int](& $clamp ([int](& $get 'maxRows' 8)) 1 30)
        opacity      = [double](& $clamp ([double](& $get 'opacity' 0.94)) 0.3 1.0)
        # Character view's HUD size, %: the panel takes 50, 100, 150 or 200
        hudSize      = [int](& $clamp ([int](& $get 'hudSize' 150)) 50 200)
        # Character view's character size, %: the stage and its bar, as hudSize
        characterSize = [int](& $clamp ([int](& $get 'characterSize' 150)) 50 200)
        # the native panel's motion: on, off, or windows - Windows' own
        # "Animation effects", which the panel otherwise ignores
        animations   = $(if ($anim -in 'on', 'off', 'windows') { $anim } else { 'on' })
        # the native panel's foot: on writes the skin's line out, folded or in Panel view
        panelLines   = $(if ($lines -in 'on', 'off') { $lines } else { 'off' })
        # dark, light, system - Windows' own app mode, or macOS's - or vscode,
        # VS Code's colour theme (the Mac panel draws that one dark). vscode
        # where none is set, dark for a word not known
        theme        = $(if ($theme -in 'dark', 'light', 'system', 'vscode') { $theme } else { 'dark' })
        # false: compact rows, one line a chat with no prompt under it
        prompts      = [bool](& $get 'prompts' $true)
        # how long the pointer rests on a row before the open chip comes
        chipDelayMs  = [int](& $clamp ([int](& $get 'chipDelayMs' 400)) 100 3000)
        hotkey      = [string](& $get 'hotkey' 'Ctrl+Alt+Shift+O')
        # the one that opens the console
        consoleHotkey = [string](& $get 'consoleHotkey' 'Ctrl+Alt+Shift+Q')
        # the one that opens the next chat that needs you
        nextHotkey   = [string](& $get 'nextHotkey' 'Ctrl+Alt+Shift+U')
        # on unless -AutoStart off, where there is a tested panel to draw:
        # a chat clicked in it opens as a tab, which is the way in now
        autoStart    = [bool](& $get 'autoStart' $script:ChatqIsWindows)
        # a Mac keeps the login in the keychain, whose first read by another
        # program puts up a password prompt - so there only when asked for
        liveUsage    = [bool](& $get 'liveUsage' (-not $script:ChatIsMac))
        usageSeconds = [int](& $clamp ([int](& $get 'usageSeconds' 300)) 60 3600)
        # usage as one line per provider, or the bars with reset countdowns
        usageView    = $(if ($view -in 'lines', 'bars') { $view } else { 'lines' })
        # Copilot's monthly quota through the GitHub CLI, where there is one
        copilotUsage = [bool](& $get 'copilotUsage' $true)
        # Codex's windows asked of codex app-server, no turn spent; off, the
        # figure only from what Codex wrote in its rollouts
        codexUsage   = [bool](& $get 'codexUsage' $true)
        # Antigravity's weekly bucket asked of agy usage --json, no turn spent
        antigravityUsage = [bool](& $get 'antigravityUsage' $true)
        # chats the limit or a 529 stopped, marked, and a row for one not open
        cutOff       = [bool](& $get 'cutOff' $true)
        # how many of the newest chats not open go under the open ones; 0 is
        # no Recent section at all
        recent       = [int](& $clamp ([int](& $get 'recent' 5)) 0 20)
        # ask or off: from config.json's top level, not overlay - it is not
        # the panel's alone, and the watcher will read it too once its
        # automatic mode exists. Set-ChatOverlayConfig never writes it;
        # Set-ChatqAutoContinue does.
        autoContinue = (Get-ChatqAutoContinue $Cfg)
        # the chats a VS Code restart cut off, continued by themselves
        # (Invoke-ChatqCrashContinue): on unless turned off. Top level
        # too; Set-ChatqAutoContinueCrash writes it.
        autoContinueCrash = (Get-ChatqAutoContinueCrash $Cfg)
        # the reset ask unanswered this many seconds continues the chats by
        # itself, the native HUD's timer running to it; 0 is never
        # (Update-ChatOverlayAskTimer)
        askAutoSeconds = [int](& $clamp ([int](& $get 'askAutoSeconds' 0)) 0 3600)
        # Windows' memory - RAM and the page file - this much used, in
        # percent, says so on the panel and in the tray; 0 is never
        # (Update-ChatOverlayMemory)
        memoryWarn   = [int](& $clamp ([int](& $get 'memoryWarn' 95)) 0 99)
        # a process grown this many GB in 10 minutes says its program
        # grows, low or not; 0 is never (Update-ChatOverlayLeaks)
        leakGB       = [double](& $clamp ([double](& $get 'leakGB' 2)) 0.0 64.0)
        # the overlay's own private MB after a compaction at which it starts
        # again, given back; 0 is never (Update-ChatOverlayRestartDue)
        restartMB    = [int](& $clamp ([int](& $get 'restartMB' 300)) 0 4096)
        # the Windows panel: native (the default since 0.11.1) -
        # chatq-overlay.exe, where one is staged for this version, or a
        # checkout's build says it (Get-ChatOverlayPanelExe) - or ps, the
        # WPF one, which Windows ignores since 0.12.0 (config.rs reads the
        # same words, so they stay; Write-ChatOverlayPsHostNote). Anything
        # else reads as the default.
        panel        = $(if ($panel -in 'ps', 'native') { $panel } else { 'native' })
        # whether config.json names the panel itself
        panelChosen  = [bool]($panel -in 'ps', 'native')
        # rust (the default on Windows): chatq-overlay.exe the host, on a Mac
        # only where asked for (Test-ChatOverlayMacRust); ps: the default and
        # fallback there - Windows ignores it since 0.12.0
        # (Write-ChatOverlayPsHostNote); shadow: the Rust collector run beside
        # PowerShell's, ignored there too. Anything else reads as the
        # default.
        host         = $(if ($hostWord -in 'ps', 'shadow', 'rust') { $hostWord } else { $hostDef })
        # config usage.at, as the usage heads-ups read it (Get-ChatqUsageAlertConfig:
        # one to three whole percents, ascending, else 90): the character's
        # u75 and u90 lines follow it (events.rs), a list even for one
        usageAt      = @((Get-ChatqUsageAlertConfig $Cfg).At)
    }
}

function Set-ChatOverlayConfig {
    # under config.json's lock (Lock-ChatqConfig): the settings box saving as
    # chatnotify or a pairing does must not put back what they just changed
    param([hashtable]$Values)
    Lock-ChatqConfig
    try {
        $cfg = Get-ChatqConfig
        $o = if ($cfg.PSObject.Properties['overlay'] -and $cfg.overlay) { $cfg.overlay } else { [pscustomobject]@{} }
        foreach ($k in $Values.Keys) { Set-ChatqProp $o $k $Values[$k] }
        Set-ChatqProp $cfg 'overlay' $o
        Save-ChatqConfig $cfg
    }
    finally { Unlock-ChatqConfig }
}

function Read-ChatOverlayState {
    # where the panel sits and how it was left - written by the panel, and by
    # cyberdeck while it is not running. closedSignIn: closed by hand
    # during that sign-in (Set-ChatOverlayClosed). skin: the native panel's
    # Skin menu pick (App::skin_verb), kept through a save made here; no
    # key where none was picked. disguise, disguiseAt: its Panel view, on
    # or off (App::disguise), and since when, kept the same way, no key
    # where the panel wrote none. locked is the WPF panel's (the native panel
    # has no lock and drops it). unmask, unmaskAt: the earlier 0.11.11 build's
    # disguise, kept for the native panel to read as the pack picked
    # (app.read_place) - else a save here would lose the pack under it.
    $s = Read-ChatqJson $script:ChatOverlayStatePath
    $p = { param($n, $d) if ($s -and $s.PSObject.Properties[$n] -and $null -ne $s.$n) { $s.$n } else { $d } }
    $o = [pscustomobject]@{ x = & $p 'x' $null; y = & $p 'y' $null; locked = [bool](& $p 'locked' $true); hidden = [bool](& $p 'hidden' $false)
        collapsed = [bool](& $p 'collapsed' $false); closedSignIn = & $p 'closedSignIn' $null }
    $skin = & $p 'skin' $null
    if ($skin) { Set-ChatqProp $o 'skin' ([string]$skin) }
    $disguise = & $p 'disguise' $null
    if ($null -ne $disguise) {
        Set-ChatqProp $o 'disguise' ([bool]$disguise)
        $at = & $p 'disguiseAt' $null
        if ($null -ne $at) { Set-ChatqProp $o 'disguiseAt' ([int64]$at) }
    }
    $unmask = & $p 'unmask' $null
    if ($unmask) {
        Set-ChatqProp $o 'unmask' ([string]$unmask)
        Set-ChatqProp $o 'unmaskAt' ([int64](& $p 'unmaskAt' 0))
    }
    $o
}

function Save-ChatOverlayState {
    param($State)
    try { Save-ChatqJson $script:ChatOverlayStatePath $State } catch {}
}

# Deferred: DEFERRED.md "A close on macOS does not hold"
function Get-ChatqSignInAt {
    <#
    When this sign-in to Windows began, in epoch milliseconds: the start of
    this session's sihost.exe, the shell host Windows starts once a sign-in
    and keeps to its end - Explorer's, restarted when it crashes, only where
    there is no sihost. $null where neither can be read, and off Windows,
    where no such process has been looked for. A session id alone will not
    do: Windows gives the next sign-in the same one.
    #>
    if ($script:ChatqSignInSeam) { return (& $script:ChatqSignInSeam) }
    if (-not $script:ChatqIsWindows) { return $null }
    # the reading itself in shell.ps1: a lazy shell asks it before the tool
    # loads (Test-ChatShellDuty)
    return (Get-ChatShellSignInAt)
}

function Set-ChatOverlayClosed {
    <#
    A close made by hand - the panel's x, the tray's Quit, cyberdeck -Stop:
    kept in overlay-state.json against this sign-in, so the auto start of the
    next shell or VS Code window leaves the overlay closed
    (Test-ChatOverlayClosedByHand). -State: the panel's own, saved with it;
    else the file's. $true once kept; $false where the sign-in cannot be
    told, and nothing is kept - a mark no sign-in ends would hold for good.
    #>
    param($State)
    $at = Get-ChatqSignInAt
    if (-not $at) { return $false }
    if (-not $State) { $State = Read-ChatOverlayState }
    Set-ChatqProp $State 'closedSignIn' $at
    Save-ChatOverlayState $State
    return $true
}

function Clear-ChatOverlayClosed {
    # the overlay asked for by name, or starting: no close by hand holds now
    param($State)
    if (-not $State) { $State = Read-ChatOverlayState }
    if ($null -eq (Get-ChatField $State 'closedSignIn')) { return }
    Set-ChatqProp $State 'closedSignIn' $null
    Save-ChatOverlayState $State
}

function Set-ChatOverlayHandoff {
    <#
    A host about to restart: the epoch ms as 'handoff' in overlay-state.json,
    every other key kept, so the next host keeps a hide
    (Show-ChatOverlayAtStart) - the macOS host's twin of the Rust host's
    close::hand_off. A file that is missing or no object is left.
    #>
    param([int64]$At = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds())
    $s = Read-ChatqJson $script:ChatOverlayStatePath
    if ($s -isnot [System.Management.Automation.PSCustomObject]) { return }
    $was = @($s.PSObject.Properties | Where-Object { $_.Name -ceq 'handoff' })[0]
    if ($was) { $was.Value = $At } else { $s | Add-Member -NotePropertyName 'handoff' -NotePropertyValue $At }
    Save-ChatOverlayState $s
}

function Show-ChatOverlayAtStart {
    <#
    A host starting at -Now (epoch ms): 'hidden' set to false unless a
    'handoff' within 2 minutes (10 s ahead allowed) says this is a restart's,
    the stamp dropped either way, every other key kept - close::start_shown's
    twin. The panel reads 'hidden' as it starts, so a hide would outlive
    every start and show nothing; an update's restart is no start of the
    user's and must not pop the panel up. $true where the file was written.
    #>
    param([int64]$Now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds())
    $s = Read-ChatqJson $script:ChatOverlayStatePath
    if ($s -isnot [System.Management.Automation.PSCustomObject]) { return $false }
    # the names as the panel writes them, in this case only, as the Rust host
    # reads them; any 'hidden' but null and false is a hide
    $stamp = @($s.PSObject.Properties | Where-Object { $_.Name -ceq 'handoff' })[0]
    $fresh = $false
    if ($stamp) {
        try { $d = $Now - [int64]$stamp.Value; $fresh = $d -ge -10000 -and $d -le 120000 } catch {}
        $s.PSObject.Properties.Remove($stamp.Name)
    }
    $h = @($s.PSObject.Properties | Where-Object { $_.Name -ceq 'hidden' })[0]
    $hide = -not $fresh -and $h -and $null -ne $h.Value -and -not ($h.Value -is [bool] -and -not $h.Value)
    if ($hide) { $h.Value = $false }
    if (-not $stamp -and -not $hide) { return $false }
    Save-ChatOverlayState $s
    return $true
}

# Deferred: DEFERRED.md "A close on macOS does not hold"
function Test-ChatOverlayClosedByHand {
    # closed by hand during this sign-in: one from a sign-in before, or where
    # this one cannot be told, holds nothing
    $was = (Read-ChatOverlayState).closedSignIn
    if ($null -eq $was) { return $false }
    $now = Get-ChatqSignInAt
    if (-not $now) { return $false }
    try { return ([Math]::Abs([int64]$now - [int64]$was) -lt 2000) } catch { return $false }
}

function Get-ChatOverlayCodeStamp {
    <#
    The code the overlay runs, as it is on disk: the script and every part
    in src/, each by its name, write time and length, as one string. The
    overlay notes it as it starts and looks again once a minute
    (Test-ChatOverlayCodeChanged). Any change counts, not only a newer time:
    a copy made by hand keeps the times of the files it was copied from.
    $null when the script cannot be read.
    #>
    param([string]$Script = $script:ChatqScriptPath, [string]$Src = $(if ($script:ChatRoot) { Join-Path $script:ChatRoot 'src' } else { '' }))
    try {
        if (-not $Script) { return $null }
        $me = [System.IO.FileInfo]::new($Script)
        if (-not $me.Exists) { return $null }
        $all = @($me)
        if ($Src -and [System.IO.Directory]::Exists($Src)) { $all += @([System.IO.DirectoryInfo]::new($Src).GetFiles('*.ps1') | Sort-Object Name) }
        return (@($all | ForEach-Object { "$($_.Name):$($_.LastWriteTimeUtc.Ticks):$($_.Length)" }) -join '|')
    }
    catch { return $null }
}

function Test-ChatOverlayCodeChanged {
    <#
    Whether the code on disk is no longer what this overlay loaded
    ($Ctx.CodeStamp, noted as it started): a git pull, or a copy made by
    hand, where no chatinstall or extension update came to restart it. Looked
    at once a minute - every call once a change is seen - and $true only
    once the change has held still 5 s: an update part way through copying
    would restart it on half of each. No stamp noted, never.
    #>
    param($Ctx, [datetime]$Now = (Get-Date))
    if (-not $Ctx.CodeStamp) { return $false }
    if (-not $Ctx.CodeSeen -and $Ctx.CodeLookAt -and ($Now - $Ctx.CodeLookAt).TotalSeconds -lt 60) { return $false }
    $Ctx.CodeLookAt = $Now
    $sig = Get-ChatOverlayCodeStamp
    if (-not $sig -or $sig -eq $Ctx.CodeStamp) { $Ctx.CodeSeen = $null; return $false }
    if ($sig -ne $Ctx.CodeSeen) { $Ctx.CodeSeen = $sig; $Ctx.CodeSeenAt = $Now; return $false }
    return (($Now - $Ctx.CodeSeenAt).TotalSeconds -ge 5)
}

function Write-ChatOverlayLog {
    # data/logs/overlay.log, rolled at 1 MB. The same line at most once in
    # 5 minutes: a pass runs every 2 s, and one lasting fault would otherwise
    # fill the file with itself. -Always skips that: what someone clicked is
    # logged every time, or two opens of one chat would read as one. Past
    # 500 lines held, the ones 5 minutes old go - they hold nothing back, and
    # a line naming a chat or a time is new each time, so an overlay up for
    # weeks kept them all. [datetime]::Now, not Get-Date: Get-Date's carries
    # a note property, some 1 KB held a line where the plain one is 0.2.
    param([string]$Text, [switch]$Always)
    try {
        if (-not $Always) {
            $now = [datetime]::Now
            $seen = $script:ChatOverlayLogSeen
            $last = $seen[$Text]
            if ($last -and ($now - $last).TotalMinutes -lt 5) { return }
            if ($seen.Count -ge 500) {
                foreach ($k in @($seen.Keys)) { if (($now - $seen[$k]).TotalMinutes -ge 5) { $seen.Remove($k) } }
            }
            $seen[$Text] = $now
        }
        Add-ChatqLogLine 'overlay.log' $Text
    }
    catch {}
}

function ConvertTo-ChatOverlayMs {
    # epoch milliseconds, which is what the snapshot carries for every time -
    # the one form both renderers read the same way
    param($When)
    if ($null -eq $When -or '' -eq $When) { return $null }
    if ($When -is [datetime]) { return [DateTimeOffset]::new($When).ToUnixTimeMilliseconds() }
    try { return [int64]$When } catch { return $null }
}

#endregion

#region overlay: usage ---------------------------------------------------------
# Usage for the top of the overlay. Claude's comes live from its usage
# endpoint: Claude Code caches the same answer in .claude.json, but only when
# something asks for /usage, and that copy was hours old while the account
# climbed from 55% to 79%. The cache stays the fallback, marked with its age.
# Codex's comes live from codex app-server (account/rateLimits/read: no
# model turn, and Codex's own login, never handed to chatq), or from the
# snapshot Codex writes into its rollout every turn - the newer of the two.

function ConvertFrom-ChatqUtilization {
    <#
    One Claude account's usage windows, from what the usage endpoint answers -
    live, or as Claude Code cached it, which is the same shape. limits[] is
    the server's own list, with its own reading of each row (severity), so the
    colour is never guessed here; the older five_hour / seven_day fields stand
    in when it is absent.
    #>
    param($U)
    $out = [System.Collections.Generic.List[object]]::new()
    if (-not $U) { return @() }
    if ($U.PSObject.Properties['limits'] -and $U.limits) {
        foreach ($l in @($U.limits)) {
            if (-not $l) { continue }
            $p = [double]$l.percent
            $scoped = $l.PSObject.Properties['scope'] -and $l.scope
            $label = switch ([string]$l.kind) {
                'session' { '5h' }
                'five_hour' { '5h' }
                { $_ -in 'weekly_all', 'seven_day', 'weekly' } { 'week' }
                default {
                    # one model's weekly window - worth a line only once used
                    if ($scoped -and $p -gt 0 -and $l.scope.model -and $l.scope.model.display_name) { "$($l.scope.model.display_name) week" }
                }
            }
            if (-not $label) { continue }
            $sev = if ($l.PSObject.Properties['severity']) { [string]$l.severity } else { '' }
            $out.Add([pscustomobject]@{ Label = [string]$label; Percent = $p; ResetsAt = (ConvertTo-ChatqResetDate $l.resets_at); Severity = $sev })
        }
        return $out.ToArray()
    }
    foreach ($w in @(@{ Name = 'five_hour'; Label = '5h' }, @{ Name = 'seven_day'; Label = 'week' })) {
        $v = if ($U.PSObject.Properties[$w.Name]) { $U.($w.Name) } else { $null }
        if (-not $v -or $null -eq $v.utilization) { continue }
        $out.Add([pscustomobject]@{ Label = $w.Label; Percent = [double]$v.utilization; ResetsAt = (ConvertTo-ChatqResetDate $v.resets_at); Severity = '' })
    }
    return $out.ToArray()
}

function ConvertFrom-ChatqCopilotQuota {
    <#
    GitHub's answer for Copilot (copilot_internal/user, what VS Code's own
    Copilot status reads): quota_snapshots per kind, each with
    percent_remaining, and one quota_reset_date for the month. A kind that
    is unlimited, or not in the plan at all (entitlement 0 - premium on
    Copilot Free), is left out. Premium first: on a paid plan it is the only
    one that runs out.
    #>
    param($U)
    $out = [System.Collections.Generic.List[object]]::new()
    if (-not $U -or -not $U.PSObject.Properties['quota_snapshots'] -or -not $U.quota_snapshots) { return $out.ToArray() }
    $reset = $null
    if ($U.PSObject.Properties['quota_reset_date'] -and $U.quota_reset_date) {
        $d = [datetime]::MinValue
        if ([datetime]::TryParseExact([string]$U.quota_reset_date, 'yyyy-MM-dd', [System.Globalization.CultureInfo]::InvariantCulture,
                [System.Globalization.DateTimeStyles]'AssumeUniversal, AdjustToUniversal', [ref]$d)) { $reset = $d.ToLocalTime() }
    }
    foreach ($k in @(@('premium_interactions', 'premium'), @('chat', 'chat'), @('completions', 'code'))) {
        $p = $U.quota_snapshots.PSObject.Properties[$k[0]]
        $s = if ($p) { $p.Value } else { $null }
        if (-not $s -or $s.unlimited -or -not [double]$s.entitlement -or $null -eq $s.percent_remaining) { continue }
        # 0.0, not 0: Max(0, 0.1) is the integer one, and 0.1 came back as 0
        $out.Add([pscustomobject]@{ Label = $k[1]; Percent = [Math]::Max(0.0, 100 - [double]$s.percent_remaining); ResetsAt = $reset; Severity = '' })
    }
    return $out.ToArray()
}

function ConvertFrom-ChatqAgyUsage {
    <#
    agy usage --json: command.data.groups[].buckets[], each with a window
    (weekly), remaining_fraction (0..1) and reset_time (UTC). Only the weekly
    buckets are kept, as week. name, description and conversation_id are
    never read: free text, and they can carry a name or an email. An answer
    whose status is not SUCCESS has no usage in it.
    #>
    param($U)
    $out = [System.Collections.Generic.List[object]]::new()
    if (-not $U) { return $out.ToArray() }
    if ($U.PSObject.Properties['status'] -and [string]$U.status -cne 'SUCCESS') { return $out.ToArray() }
    if (-not $U.PSObject.Properties['command'] -or -not $U.command -or -not $U.command.PSObject.Properties['data'] -or -not $U.command.data) { return $out.ToArray() }
    if (-not $U.command.data.PSObject.Properties['groups']) { return $out.ToArray() }
    foreach ($g in @($U.command.data.groups)) {
        if (-not $g -or -not $g.PSObject.Properties['buckets']) { continue }
        foreach ($b in @($g.buckets)) {
            if (-not $b -or [string]$b.window -cne 'weekly' -or $null -eq $b.remaining_fraction) { continue }
            # through its text: 5.1 reads 0.9072815775871277 as a decimal,
            # whose [double] is a few ulps off the double pwsh 7 and Rust read
            $inv = [System.Globalization.CultureInfo]::InvariantCulture
            $left = [double]::Parse($b.remaining_fraction.ToString($inv), $inv)
            # "NaN" and "Infinity" parse, and Max(0.0, NaN) is NaN: no figure, like text
            if ([double]::IsNaN($left) -or [double]::IsInfinity($left)) { throw 'remaining_fraction is not a number' }
            # 0.0, not 0: Max(0, 0.1) is the integer one
            $out.Add([pscustomobject]@{ Label = 'week'; Percent = [Math]::Max(0.0, 100 - 100 * $left); ResetsAt = (ConvertTo-ChatqResetDate $b.reset_time); Severity = '' })
        }
    }
    return $out.ToArray()
}

function Start-ChatqCopilotFetch {
    <#
    Ask GitHub for Copilot's quota through the GitHub CLI: gh api
    copilot_internal/user. gh keeps its own login and hands none of it over -
    this process never sees a token. Not waited on: the Windows panel draws
    on this thread. No gh (CHATQ_GH names another), or one not logged in,
    means no Copilot line.
    #>
    if ($script:ChatOverlayCopilotSeam) { return @{ Done = (& $script:ChatOverlayCopilotSeam) } }   # tests
    $gh = if ($env:CHATQ_GH) { $env:CHATQ_GH } else { Get-Command gh -CommandType Application -EA SilentlyContinue | Select-Object -First 1 -ExpandProperty Source }
    if (-not $gh -or -not (Test-Path -LiteralPath $gh)) { return @{ Done = @{ Ok = $false; Status = 0; Why = 'no GitHub CLI'; Quiet = $true } } }
    try {
        $psi = [System.Diagnostics.ProcessStartInfo]::new($gh, 'api copilot_internal/user')
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        $psi.StandardOutputEncoding = [System.Text.UTF8Encoding]::new($false)
        $p = [System.Diagnostics.Process]::Start($psi)
        return @{ Proc = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync(); At = (Get-Date) }
    }
    catch { return @{ Done = @{ Ok = $false; Status = 0; Why = "gh: $($_.Exception.Message)" } } }
}

function Complete-ChatqCopilotFetch {
    # $null while gh is still at it; else @{ Ok; Windows | Why; Quiet }. -WaitMs
    # waits up to that long first. One stuck for 20 s is ended.
    param($Fetch, [int]$WaitMs = 0)
    if ($Fetch.Done) { return $Fetch.Done }
    $p = $Fetch.Proc
    if (-not $p.HasExited -and $WaitMs -gt 0) { [void]$p.WaitForExit($WaitMs) }
    if (-not $p.HasExited) {
        if (((Get-Date) - $Fetch.At).TotalSeconds -lt 20) { return $null }
        try { $p.Kill() } catch {}
        try { $p.Dispose() } catch {}
        return @{ Ok = $false; Status = 0; Why = 'gh gave no answer in 20 s' }
    }
    $res = $null
    try {
        [void]$p.WaitForExit()
        $text = [string]$Fetch.Out.Result
        $err = [string]$Fetch.Err.Result
        if ($p.ExitCode -ne 0) {
            # not logged in, or no Copilot on the account: no line, and no nagging
            $quiet = $err -match 'gh auth login|HTTP 404|HTTP 401'
            $why = (@($err -split "`n" | Where-Object { $_.Trim() }) | Select-Object -First 1)
            $res = @{ Ok = $false; Status = $p.ExitCode; Why = "gh: $why"; Quiet = $quiet }
        }
        else {
            $u = try { $text | ConvertFrom-Json } catch { $null }
            $w = @(ConvertFrom-ChatqCopilotQuota $u)
            $res = if ($w) { @{ Ok = $true; Windows = $w } } else { @{ Ok = $false; Status = 0; Why = 'no Copilot quota in the answer'; Quiet = $true } }
        }
    }
    catch { $res = @{ Ok = $false; Status = 0; Why = "gh: $($_.Exception.Message)" } }
    finally { try { $p.Dispose() } catch {} }
    return $res
}

function Start-ChatqAgyUsageFetch {
    <#
    Ask agy for its usage buckets: agy usage --json, about 5 s, no model
    turn and no chat. Not waited on, as the Copilot ask is not. No agy
    (CHATQ_ANTIGRAVITY names another) means no Antigravity line. Every Why
    it or Complete-ChatqAgyUsageFetch gives is a fixed word: agy's own text
    and an exception's message can hold a path, a name or an email.
    #>
    if ($script:ChatOverlayAgyUsageSeam) { return @{ Done = (& $script:ChatOverlayAgyUsageSeam) } }   # tests
    $agy = Find-ChatqExe 'antigravity'
    if (-not $agy -or -not (Test-Path -LiteralPath $agy)) { return @{ Done = @{ Ok = $false; Status = 0; Why = 'no agy CLI'; Quiet = $true } } }
    try {
        $psi = [System.Diagnostics.ProcessStartInfo]::new($agy, 'usage --json')
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        # stdin its own, closed at once: left to inherit, agy - or anything that
        # reads it - waits on the shell's console for good, and with the
        # handles it inherits holds the caller's output pipe open after the
        # caller is gone (the self-test's StrictMode probe hung on it)
        $psi.RedirectStandardInput = $true
        $psi.StandardOutputEncoding = [System.Text.UTF8Encoding]::new($false)
        $p = [System.Diagnostics.Process]::Start($psi)
        $p.StandardInput.Close()
        # stderr is read only so that agy never blocks on a full pipe: its text goes nowhere
        return @{ Proc = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync(); At = (Get-Date) }
    }
    catch { return @{ Done = @{ Ok = $false; Status = 0; Why = 'agy did not start' } } }
}

function Complete-ChatqAgyUsageFetch {
    # $null while agy is still at it; else @{ Ok; Windows | Why; Quiet }. -WaitMs
    # waits up to that long first. One stuck for 20 s is ended.
    param($Fetch, [int]$WaitMs = 0)
    if ($Fetch.Done) { return $Fetch.Done }
    $p = $Fetch.Proc
    if (-not $p.HasExited -and $WaitMs -gt 0) { [void]$p.WaitForExit($WaitMs) }
    if (-not $p.HasExited) {
        if (((Get-Date) - $Fetch.At).TotalSeconds -lt 20) { return $null }
        Stop-ChatqTree $p   # the whole tree, as the Rust host ends it: agy may start a helper
        try { $p.Dispose() } catch {}
        return @{ Ok = $false; Status = 0; Why = 'agy gave no answer in 20 s' }
    }
    $res = $null
    try {
        [void]$p.WaitForExit()
        $text = [string]$Fetch.Out.Result
        if ($p.ExitCode -ne 0) { $res = @{ Ok = $false; Status = $p.ExitCode; Why = "agy exited $($p.ExitCode)" } }
        else {
            $u = try { $text | ConvertFrom-Json } catch { $null }
            $w = @(ConvertFrom-ChatqAgyUsage $u)
            $res = if ($w) { @{ Ok = $true; Windows = $w } } else { @{ Ok = $false; Status = 0; Why = 'no usage in its answer' } }
        }
    }
    catch { $res = @{ Ok = $false; Status = 0; Why = 'no usage in its answer' } }
    finally { try { $p.Dispose() } catch {} }
    return $res
}

function Start-ChatqCodexUsageFetch {
    <#
    Ask codex app-server for Codex's windows - account/rateLimits/read,
    which starts no model turn - under -CodexHome. codex reads its own
    login and asks; this process never sees the token, and auth.json was
    left as it was across reads (TESTING.md, S-A4). Not waited on, as the
    Copilot one is not: Start-ChatqCodexRpc starts the server and says
    initialize, and each pass takes in what has come since.
    #>
    param([string]$CodexHome)
    # both keys always there: a caller's StrictMode throws on a missing one
    if ($script:ChatOverlayCodexUsageSeam) { return @{ Done = (& $script:ChatOverlayCodexUsageSeam $CodexHome); Rpc = $null } }   # tests
    return @{ Done = $null; Rpc = (Start-ChatqCodexRpc -Method 'account/rateLimits/read' -CodexHome $CodexHome -TimeoutSec 20) }
}

function Complete-ChatqCodexUsageFetch {
    <#
    $null while codex app-server is still at it; else @{ Ok; Windows;
    PlanType; Reached | Why; Quiet }. -WaitMs waits up to that long first;
    the server is ended 20 s after it started, answered or not. Quiet is a
    failure that is no news and will not change by itself soon - no codex,
    no Codex home, a codex older than the app-server floor - which the
    panel neither logs nor says, and keeps the rollout's figure for.
    #>
    param($Fetch, [int]$WaitMs = 0)
    if ($Fetch.Done) { return $Fetch.Done }
    # a pass ends the server with little wait: the panel draws on this thread
    $r = Step-ChatqCodexRpc $Fetch.Rpc -WaitMs $WaitMs -ExitWaitMs 300
    if (-not $r) { return $null }
    $res = if (-not $r.Ok) {
        $quiet = [bool]("$($r.Why)" -match '^(no codex CLI|no Codex home at |codex \S+ is older than )')
        @{ Ok = $false; Why = "codex app-server: $($r.Why)"; Quiet = $quiet }
    }
    elseif ($r.Errors[0]) { @{ Ok = $false; Why = "codex app-server: $($r.Errors[0])"; Quiet = $false } }
    else {
        $a = ConvertFrom-ChatqCodexRateLimitsReply $r.Results[0]
        if ($a) { @{ Ok = $true; Windows = @($a.Limits); PlanType = $a.PlanType; Reached = $a.Reached } }
        else { @{ Ok = $false; Why = 'codex app-server: no window in its answer'; Quiet = $false } }
    }
    $Fetch.Done = $res
    return $res
}

# Deferred: DEFERRED.md "The overlay's cached usage and `CLAUDE_CONFIG_DIR` set to `~/.claude`"
function Get-ChatqClaudeJsonPath {
    # .claude.json sits beside the config dir by default (~/.claude.json) and
    # inside it when CLAUDE_CONFIG_DIR moves it
    param([string]$ClaudeHome = $script:ChatClaudeHome)
    if ($ClaudeHome -and $ClaudeHome.TrimEnd('\', '/') -ne (Join-Path $HOME '.claude')) { return (Join-Path $ClaudeHome '.claude.json') }
    return (Join-Path $HOME '.claude.json')
}

function Get-ChatqClaudeToken {
    <#
    The OAuth access token Claude Code saved when you logged in, read for one
    request and held nowhere else: never logged, never written, never handed
    to a child process. Never refreshed either - a refresh rotates the
    refresh token too, which would sign Claude Code itself out. An expired one
    means no live figure until Claude Code next runs and renews it; the cached
    figure shows meanwhile. Windows and Linux keep it in
    <config dir>/.credentials.json, macOS in the login keychain.
    #>
    param([string]$ClaudeHome = $script:ChatClaudeHome)
    $raw = $null
    $file = Join-Path $ClaudeHome '.credentials.json'
    if (Test-Path -LiteralPath $file) { $raw = try { [System.IO.File]::ReadAllText($file, [System.Text.Encoding]::UTF8) } catch { $null } }
    elseif ($script:ChatIsMac) { $raw = try { (& security find-generic-password -s 'Claude Code-credentials' -w 2>$null) -join "`n" } catch { $null } }
    if (-not $raw) { return @{ Token = $null; Why = 'no Claude login found' } }
    $o = try { $raw | ConvertFrom-Json } catch { $null }
    $c = if ($o -and $o.PSObject.Properties['claudeAiOauth']) { $o.claudeAiOauth } else { $null }
    if (-not $c -or -not $c.accessToken) { return @{ Token = $null; Why = 'no Claude login found' } }
    if ($c.PSObject.Properties['expiresAt'] -and $c.expiresAt -and
        [int64]$c.expiresAt -lt [DateTimeOffset]::UtcNow.AddSeconds(30).ToUnixTimeMilliseconds()) {
        return @{ Token = $null; Why = 'the login expired - Claude Code renews it when it next runs'; Auth = $true }
    }
    return @{ Token = [string]$c.accessToken; Why = $null }
}

function Get-ChatOverlayCredStamp {
    # when the saved login last changed: after a refusal, the next ask waits
    # for Claude Code to renew it rather than being refused again
    param([string]$ClaudeHome)
    $f = Join-Path $ClaudeHome '.credentials.json'
    try { if (Test-Path -LiteralPath $f) { return [System.IO.File]::GetLastWriteTimeUtc($f).Ticks } } catch {}
    return 0
}

function Start-ChatqUsageFetch {
    <#
    Ask Claude's usage endpoint without waiting for the answer: the Windows
    panel draws on the thread that asks, and a slow network must not freeze
    it. Complete-ChatqUsageFetch collects the answer on a later pass - or
    waits for it, for cyberdeck -Print.
    #>
    param([string]$ClaudeHome = $script:ChatClaudeHome)
    if ($script:ChatOverlayUsageSeam) { return @{ Done = (& $script:ChatOverlayUsageSeam) } }   # tests
    $tok = Get-ChatqClaudeToken $ClaudeHome
    if (-not $tok.Token) { return @{ Done = @{ Ok = $false; Status = 0; Why = $tok.Why; Auth = [bool]$tok.Auth } } }
    try {
        Add-Type -AssemblyName System.Net.Http -EA Stop
        Enable-ChatqTls12
        $client = [System.Net.Http.HttpClient]::new()
        $client.Timeout = [TimeSpan]::FromSeconds(15)
        $req = [System.Net.Http.HttpRequestMessage]::new([System.Net.Http.HttpMethod]::Get, $script:ChatOverlayUsageUrl)
        [void]$req.Headers.TryAddWithoutValidation('Authorization', "Bearer $($tok.Token)")
        [void]$req.Headers.TryAddWithoutValidation('anthropic-beta', 'oauth-2025-04-20')
        [void]$req.Headers.TryAddWithoutValidation('User-Agent', "Chat-Session-Agent-Mk5/$script:ChatVersion")
        return @{ Client = $client; Request = $req; Task = $client.SendAsync($req) }
    }
    catch { return @{ Done = @{ Ok = $false; Status = 0; Why = $_.Exception.Message } } }
}

function Get-ChatqRetryAfter {
    # Seconds a response's Retry-After asks for, or $null. Delta is a
    # Nullable[TimeSpan], which PowerShell hands over as the TimeSpan itself:
    # reading .Value off it gave $null, so every 429 was retried on a guess of
    # 5 to 20 minutes while the endpoint had asked for 48, and each early ask
    # was refused again. The header may be a date instead.
    param($Response)
    try {
        $h = $Response.Headers.RetryAfter
        if (-not $h) { return $null }
        if ($null -ne $h.Delta) { return [double]([TimeSpan]$h.Delta).TotalSeconds }
        if ($null -ne $h.Date) { return [double][Math]::Max(0, ([DateTimeOffset]$h.Date - [DateTimeOffset]::UtcNow).TotalSeconds) }
    }
    catch {}
    return $null
}

function Complete-ChatqUsageFetch {
    # $null while the answer is on its way; else @{ Ok; Status; Windows | Why;
    # RetryAfter; Auth }. -WaitMs waits up to that long for it first.
    param($Fetch, [int]$WaitMs = 0)
    if ($Fetch.Done) { return $Fetch.Done }
    $t = $Fetch.Task
    if (-not $t.IsCompleted -and $WaitMs -gt 0) { try { [void]$t.Wait($WaitMs) } catch {} }
    if (-not $t.IsCompleted) { return $null }
    $res = $null
    try {
        if ($t.IsFaulted -or $t.IsCanceled) {
            $why = if ($t.Exception) { $t.Exception.GetBaseException().Message } else { 'no answer in 15 s' }
            $res = @{ Ok = $false; Status = 0; Why = $why }
        }
        else {
            $r = $t.Result
            $code = [int]$r.StatusCode
            if ($code -eq 200) {
                $u = try { $r.Content.ReadAsStringAsync().Result | ConvertFrom-Json } catch { $null }
                $w = @(ConvertFrom-ChatqUtilization $u)
                $res = if ($w) { @{ Ok = $true; Status = 200; Windows = $w } } else { @{ Ok = $false; Status = 200; Why = 'the usage answer held no windows' } }
            }
            else {
                $res = @{ Ok = $false; Status = $code; Why = "the usage endpoint answered $code"; RetryAfter = (Get-ChatqRetryAfter $r); Auth = ($code -in 401, 403) }
            }
            $r.Dispose()
        }
    }
    catch { $res = @{ Ok = $false; Status = 0; Why = $_.Exception.Message } }
    finally { try { $Fetch.Request.Dispose() } catch {}; try { $Fetch.Client.Dispose() } catch {} }
    return $res
}

# Deferred: DEFERRED.md "Usage heads-ups without the overlay"
function Read-ChatqClaudeUsageCache {
    # what Claude Code last cached of the usage endpoint's answer, and when
    # (Read-ChatqCachedUtilization: only that block of .claude.json is read)
    param([string]$Path)
    $u = Read-ChatqCachedUtilization $Path
    if (-not $u) { return $null }
    $w = @(ConvertFrom-ChatqUtilization $u.utilization)
    if (-not $w) { return $null }
    return [pscustomobject]@{ Windows = $w; At = [System.DateTimeOffset]::FromUnixTimeMilliseconds([int64]$u.fetchedAtMs).LocalDateTime }
}

function Read-ChatqCodexUsage {
    # the newest rate_limits snapshot among the rollouts Codex wrote to last
    # (Find-ChatqCodexLimitSnapshot). A record with no timestamp is as old as
    # its file: the panel has to say some age, and the file's is the nearest.
    param([object[]]$Files)
    $s = Find-ChatqCodexLimitSnapshot -Files $Files
    if (-not $s) { return $null }
    return [pscustomobject]@{ Windows = $s.Limits; At = $(if ($s.At) { $s.At } else { $s.File.LastWriteTime }) }
}

# Deferred: DEFERRED.md "Codex's plan on the panel"
function ConvertTo-ChatOverlayUsage {
    # one provider's usage as the snapshot carries it: epoch ms, whole
    # percents, the server's colour for a row or a local one where there is
    # none, and a window whose reset has passed read as empty until the next
    # answer says otherwise - its colour with it: the server's word was for
    # the window that ended
    param([string]$Provider, [string]$Source, $Data, [datetime]$Now, [string]$Why, [hashtable]$Blocks, [double]$StaleMinutes = 15)
    $held = @(Get-ChatqLimitedLabels $Blocks $Provider)
    $ws = foreach ($w in @($Data.Windows)) {
        $p = [double]$w.Percent
        $reset = $w.ResetsAt
        $passed = [bool]($reset -and $reset -le $Now)
        if ($passed) { $p = 0; $reset = $null }
        $limited = $p -ge 100
        # a cached figure predates the limit the watcher is waiting out
        if ($Source -ne 'live' -and $w.Label -in $held) { $limited = $true }
        $sev = if ($limited) { 'critical' } elseif ($passed) { 'normal' } elseif ($w.Severity) { [string]$w.Severity } elseif ($p -ge 90) { 'critical' } elseif ($p -ge 75) { 'warning' } else { 'normal' }
        [pscustomobject]@{ label = [string]$w.Label; percent = [int][Math]::Round($p); resetsAt = (ConvertTo-ChatOverlayMs $reset); severity = $sev; limited = [bool]$limited }
    }
    [pscustomobject]@{
        provider = $Provider; source = $Source; at = (ConvertTo-ChatOverlayMs $Data.At)
        stale = (($Now - $Data.At).TotalMinutes -ge $StaleMinutes); why = $(if ($Why) { $Why } else { $null }); windows = @($ws)
        # the plan the figure is for, where the source names one - Codex's
        # live answer does ('free', 'plus'...): which windows there are
        # follows from it, a free plan's one being a month
        plan = $(if (Get-ChatField $Data 'Plan') { [string]$Data.Plan } else { $null })
        # the home a Codex live figure was asked under: what Get-ChatqUsage
        # and the next start (Restore-ChatOverlayUsage) match their own on
        home = $(if (Get-ChatField $Data 'Home') { [string]$Data.Home } else { $null })
        # the end of its line in the panel, filled in by the pass
        status = $null
    }
}

function Get-ChatOverlayUsageSpentAt {
    <#
    When usage was last spent on an entry's account, epoch ms or $null (the
    native twin is chatq-overlay-collect's usage::spent_at). $Prev is the
    entry held before, $New the one just taken. Spent now when a window's
    percent rose, a window of a label held before has a later reset (more
    than a minute later: the answers round to the minute) and percent above
    0 - a new window begun by use - or a window not there before is above 0.
    A reset dropping percents to 0 is not spending. Not spent, $Prev's
    spentAt stays. With no entry before, a 5h window running (a reset ahead
    of the figure, percent above 0) began 5 h before that reset, with use;
    anything else has none. Pure.
    #>
    param($Prev, $New)
    $five = 5 * 3600000
    $ws = @(@($New.windows) | Where-Object { $_ })
    if (-not $Prev) {
        $w = @($ws | Where-Object { $_.label -eq '5h' })[0]
        if ($w -and $w.resetsAt -and [int64]$w.resetsAt -gt [int64]$New.at -and [double]$w.percent -gt 0) { return [int64]$w.resetsAt - $five }
        return $null
    }
    $was = @(@($Prev.windows) | Where-Object { $_ })
    foreach ($w in $ws) {
        $b = @($was | Where-Object { $_.label -eq $w.label })[0]
        if (-not $b) {
            if ([double]$w.percent -gt 0) { return [int64]$New.at }
            continue
        }
        $later = $w.resetsAt -and (-not $b.resetsAt -or [int64]$w.resetsAt -gt [int64]$b.resetsAt + 60000)
        if ([double]$w.percent -gt [double]$b.percent -or ($later -and [double]$w.percent -gt 0)) { return [int64]$New.at }
    }
    $sp = Get-ChatField $Prev 'spentAt'
    if ($null -ne $sp) { return [int64]$sp }
    return $null
}

function Set-ChatOverlayUsageSpent {
    # Stamps the pass's entries with spentAt (Get-ChatOverlayUsageSpentAt)
    # against the figure held before for the provider, held in $Ctx.Spent:
    # a figure not held yet is stamped and held, one held already keeps its
    # stamp. $Ctx.Spent starts from the last snapshot (Restore-ChatOverlayUsage).
    param($Ctx, $Usage)
    if (-not $Ctx.Spent) { $Ctx.Spent = @{} }
    foreach ($u in @($Usage)) {
        $held = $Ctx.Spent[[string]$u.provider]
        $same = $held -and [int64]$held.at -eq [int64]$u.at
        $v = if ($same) { Get-ChatField $held 'spentAt' } else { Get-ChatOverlayUsageSpentAt $held $u }
        $u | Add-Member -NotePropertyName spentAt -NotePropertyValue $v -Force
        if (-not $same) { $Ctx.Spent[[string]$u.provider] = $u }
    }
}

function Update-ChatOverlayUsage {
    <#
    Keeps $Ctx's usage current and returns it for the snapshot. Claude is
    asked every usageSeconds (5 minutes) while a chat works, three times less
    often while every chat is idle - nothing moves the figure then - again
    the moment a window's reset passes, and on the refresh button. The
    endpoint is meant for a /usage opened now and then: asked once a minute
    it refused after about an hour, for 48 minutes. So a 429 waits as long as
    its Retry-After says, or backs off 5, 10, 20, then 30 minutes without
    one; a refusal for the login waits for Claude Code to renew it.
    Codex is asked as its own: -CodexBusy is a Codex job of chatq's at work.
    A context with NoFetch - the native panel's console, in a process of its
    own beside the host that asks - asks none of the four: it reads what the
    host last had (Restore-ChatOverlayUsage) and the files below.
    #>
    param($Ctx, [bool]$Busy, [int]$WaitMs = 0, [hashtable]$Blocks, [bool]$CodexBusy)
    $now = Get-Date
    $cfg = $Ctx.Config
    # a figure with a window whose reset passed since it came: asked again
    $resetPassed = {
        param($Fig)
        foreach ($w in @($Fig.Windows)) { if ($w.ResetsAt -and $w.ResetsAt -gt $Fig.At -and $w.ResetsAt.AddSeconds(5) -le $now) { return $true } }
        return $false
    }
    if ($cfg.liveUsage) {
        if ($Ctx.AuthStamp -and (Get-ChatOverlayCredStamp $Ctx.ClaudeHome) -ne $Ctx.AuthStamp) {
            $Ctx.AuthStamp = $null
            $Ctx.HoldUntil = $now
        }
        if (-not $Ctx.Fetch -and -not $Ctx.NoFetch -and $now -ge $Ctx.HoldUntil) {
            $every = if ($Busy) { $cfg.usageSeconds } else { 3 * $cfg.usageSeconds }
            $due = -not $Ctx.LiveTriedAt -or ($now - $Ctx.LiveTriedAt).TotalSeconds -ge $every
            if (-not $due -and $Ctx.Live) { $due = & $resetPassed $Ctx.Live }
            if ($due) {
                $Ctx.LiveTriedAt = $now
                $Ctx.Fetch = Start-ChatqUsageFetch $Ctx.ClaudeHome
            }
        }
        if ($Ctx.Fetch) {
            $res = Complete-ChatqUsageFetch $Ctx.Fetch $WaitMs
            if ($res) {
                $Ctx.Fetch = $null
                if ($Ctx.Refresh -and $Ctx.Refresh.Kind -eq 'asked' -and -not $Ctx.Refresh.Done) { $Ctx.Refresh.Done = Get-Date; $Ctx.Refresh.Ok = [bool]$res.Ok }
                if ($res.Ok) {
                    $Ctx.Live = [pscustomobject]@{ Windows = @($res.Windows); At = (Get-Date) }
                    $Ctx.LiveWhy = $null
                    $Ctx.LiveFails = 0
                    $Ctx.HoldKind = $null
                }
                else {
                    $Ctx.LiveWhy = [string]$res.Why
                    $Ctx.LiveFails++
                    $wait = 120
                    $Ctx.HoldKind = 'backoff'
                    if ($res.Auth) { $Ctx.AuthStamp = Get-ChatOverlayCredStamp $Ctx.ClaudeHome; $wait = 600; $Ctx.HoldKind = 'auth' }
                    elseif ($res.Status -eq 429) {
                        if ($res.RetryAfter) { $wait = [Math]::Max(60, [double]$res.RetryAfter); $Ctx.HoldKind = 'server' }
                        else { $wait = [Math]::Min(1800, 300 * [Math]::Pow(2, [Math]::Min(3, $Ctx.LiveFails - 1))) }
                    }
                    $Ctx.HoldUntil = (Get-Date).AddSeconds($wait)
                    if ($res.Status -eq 429) {
                        $until = $Ctx.HoldUntil.ToString('HH:mm', [System.Globalization.CultureInfo]::InvariantCulture)
                        $Ctx.LiveWhy = if ($Ctx.HoldKind -eq 'server') { "rate-limited until $until" } else { "rate-limited - asking again at $until" }
                    }
                    Write-ChatOverlayLog "usage: $($res.Why)$(if ($res.RetryAfter) { " - Retry-After $([int]$res.RetryAfter) s" })"
                }
            }
        }
    }
    # Claude Code's own copy: the fallback, read again only when the file moved
    if (($now - $Ctx.CacheAt).TotalSeconds -ge 30) {
        $Ctx.CacheAt = $now
        $p = Get-ChatqClaudeJsonPath $Ctx.ClaudeHome
        $stamp = try { if (Test-Path -LiteralPath $p) { $fi = [System.IO.FileInfo]::new($p); "$($fi.Length)|$($fi.LastWriteTimeUtc.Ticks)" } else { '' } } catch { '' }
        if ($stamp -ne $Ctx.CacheStamp) { $Ctx.CacheStamp = $stamp; $Ctx.Cache = Read-ChatqClaudeUsageCache $p }
    }
    $cxAsk = [string](Get-ChatField $Ctx 'CodexHome')
    $cxAsk = Get-ChatqHomeDir 'codex' $(if ($cxAsk) { $cxAsk } else { $script:ChatCodexHome })
    # Codex: the rollouts listed every 5 minutes, the newest re-read as it
    # grows - under the context's own home (New-ChatOverlayContext)
    if (($now - $Ctx.CodexListAt).TotalMinutes -ge 5) {
        $Ctx.CodexListAt = $now
        $root = Join-Path $cxAsk 'sessions'
        # @() around the if, not inside it: an if whose branch yields an empty
        # array assigns $null, and then Codex-less machines fail right here
        $Ctx.CodexFiles = @(if (Test-Path -LiteralPath $root) {
                Get-ChildItem -LiteralPath $root -Filter *.jsonl -File -Recurse -EA SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 10
            })
        $Ctx.CodexStamp = $null
    }
    if ($Ctx.CodexFiles.Count -and ($now - $Ctx.CodexAt).TotalSeconds -ge 30) {
        $Ctx.CodexAt = $now
        $f = $Ctx.CodexFiles[0]
        $stamp = try { $f.Refresh(); "$($f.Length)|$($f.LastWriteTimeUtc.Ticks)" } catch { '' }
        if ($stamp -ne $Ctx.CodexStamp) { $Ctx.CodexStamp = $stamp; $Ctx.Codex = Read-ChatqCodexUsage $Ctx.CodexFiles }
    }
    # Codex, asked live (Start-ChatqCodexUsageFetch) under the same home:
    # the rollout's figure is only as new as Codex's last turn - days, on
    # an account used now and then. Every usageSeconds while Codex works -
    # a job of chatq's, or a rollout written that recently, the panel's own
    # turns too - three times less often while it is idle, again once a
    # window's reset passes, and on the refresh button. A failure waits 2,
    # 4, 8, 16, then 30 minutes; a quiet one - no codex, no home, a codex
    # too old - 30 at once: none of that changes by itself in a minute.
    # The home goes with the figure into overlay.json: Get-ChatqUsage, in
    # another process that may have another CODEX_HOME, takes it only for
    # its own home.
    if ($cfg.codexUsage) {
        $cxHold = if ($Ctx.CodexHoldUntil -is [datetime]) { $Ctx.CodexHoldUntil } else { [datetime]::MinValue }
        if (-not $Ctx.CodexFetch -and -not $Ctx.NoFetch -and $now -ge $cxHold) {
            $newest = if ($Ctx.CodexFiles.Count) { $Ctx.CodexFiles[0] } else { $null }
            $cxBusy = $CodexBusy -or ($newest -and ($now - $newest.LastWriteTime).TotalSeconds -lt $cfg.usageSeconds)
            $every = if ($cxBusy) { $cfg.usageSeconds } else { 3 * $cfg.usageSeconds }
            $due = -not $Ctx.CodexTriedAt -or ($now - $Ctx.CodexTriedAt).TotalSeconds -ge $every
            if (-not $due -and $Ctx.CodexLive) { $due = & $resetPassed $Ctx.CodexLive }
            if ($due) {
                $Ctx.CodexTriedAt = $now
                $Ctx.CodexFetch = Start-ChatqCodexUsageFetch $cxAsk
            }
        }
        if ($Ctx.CodexFetch) {
            $res = Complete-ChatqCodexUsageFetch $Ctx.CodexFetch $WaitMs
            if ($res) {
                $Ctx.CodexFetch = $null
                if ($res.Ok) {
                    $Ctx.CodexLive = [pscustomobject]@{ Windows = @($res.Windows); At = (Get-Date); Plan = $res.PlanType; Home = $cxAsk }
                    $Ctx.CodexWhy = $null
                    $Ctx.CodexFails = 0
                }
                else {
                    $Ctx.CodexFails = [int]$Ctx.CodexFails + 1
                    $wait = if ($res.Quiet) { 1800 } else { [Math]::Min(1800, 120 * [Math]::Pow(2, [Math]::Min(4, $Ctx.CodexFails - 1))) }
                    $Ctx.CodexHoldUntil = (Get-Date).AddSeconds($wait)
                    # quiet: no live line to say it on, and nothing to log
                    $Ctx.CodexWhy = if ($res.Quiet) { $null } else { [string]$res.Why }
                    if (-not $res.Quiet) { Write-ChatOverlayLog "codex usage: $($res.Why)" }
                }
            }
        }
    }
    elseif ($Ctx.CodexFetch) {
        # turned off with an ask out: nothing above takes it in any more, so
        # it is ended here - else the server lives as long as the overlay,
        # the refresh icon turns for good, and a reply come in keeps every
        # hover tick running a pass for it
        if ($Ctx.CodexFetch.Rpc) { $null = Close-ChatqCodexRpc $Ctx.CodexFetch.Rpc 'turned off' -ExitWaitMs 300 }
        $Ctx.CodexFetch = $null
    }
    # Copilot: a monthly quota, so every 3 x usageSeconds (15 minutes) and on
    # the refresh button. gh not there or not logged in: no line, no fuss.
    if ($cfg.copilotUsage) {
        if (-not $Ctx.CopilotFetch -and -not $Ctx.NoFetch -and (-not $Ctx.CopilotTriedAt -or ($now - $Ctx.CopilotTriedAt).TotalSeconds -ge 3 * $cfg.usageSeconds)) {
            $Ctx.CopilotTriedAt = $now
            $Ctx.CopilotFetch = Start-ChatqCopilotFetch
        }
        if ($Ctx.CopilotFetch) {
            $res = Complete-ChatqCopilotFetch $Ctx.CopilotFetch $WaitMs
            if ($res) {
                $Ctx.CopilotFetch = $null
                if ($res.Ok) { $Ctx.Copilot = [pscustomobject]@{ Windows = @($res.Windows); At = (Get-Date) }; $Ctx.CopilotWhy = $null }
                else {
                    $Ctx.CopilotWhy = [string]$res.Why
                    if ($res.Quiet) { $Ctx.Copilot = $null } else { Write-ChatOverlayLog "copilot usage: $($res.Why)" }
                }
            }
        }
    }
    # Antigravity: a weekly bucket, so every 3 x usageSeconds (15 minutes), again
    # once its reset passes, and on the refresh button. A failure backs off as
    # Codex's does; no agy at all waits 30 minutes, says nothing, logs nothing.
    # The log line is the fixed Why alone (Complete-ChatqAgyUsageFetch).
    if ($cfg.antigravityUsage) {
        $agHold = if ($Ctx.AgyHoldUntil -is [datetime]) { $Ctx.AgyHoldUntil } else { [datetime]::MinValue }
        if (-not $Ctx.AgyFetch -and -not $Ctx.NoFetch -and $now -ge $agHold) {
            $due = -not $Ctx.AgyTriedAt -or ($now - $Ctx.AgyTriedAt).TotalSeconds -ge 3 * $cfg.usageSeconds
            if (-not $due -and $Ctx.AgyLive) { $due = & $resetPassed $Ctx.AgyLive }
            if ($due) {
                $Ctx.AgyTriedAt = $now
                $Ctx.AgyFetch = Start-ChatqAgyUsageFetch
            }
        }
        if ($Ctx.AgyFetch) {
            $res = Complete-ChatqAgyUsageFetch $Ctx.AgyFetch $WaitMs
            if ($res) {
                $Ctx.AgyFetch = $null
                if ($res.Ok) {
                    $Ctx.AgyLive = [pscustomobject]@{ Windows = @($res.Windows); At = (Get-Date) }
                    $Ctx.AgyWhy = $null
                    $Ctx.AgyFails = 0
                }
                else {
                    $Ctx.AgyFails = [int]$Ctx.AgyFails + 1
                    $wait = if ($res.Quiet) { 1800 } else { [Math]::Min(1800, 120 * [Math]::Pow(2, [Math]::Min(4, $Ctx.AgyFails - 1))) }
                    $Ctx.AgyHoldUntil = (Get-Date).AddSeconds($wait)
                    $Ctx.AgyWhy = if ($res.Quiet) { $null } else { [string]$res.Why }
                    if (-not $res.Quiet) { Write-ChatOverlayLog "antigravity usage: $($res.Why)" }
                }
            }
        }
    }
    elseif ($Ctx.AgyFetch) {
        # turned off with an ask out: nothing above takes it in any more, so
        # it is ended here, as Codex's is
        if ($Ctx.AgyFetch.Proc) { Stop-ChatqTree $Ctx.AgyFetch.Proc; try { $Ctx.AgyFetch.Proc.Dispose() } catch {} }
        $Ctx.AgyFetch = $null
    }
    $out = [System.Collections.Generic.List[object]]::new()
    $why = if ($cfg.liveUsage -and $Ctx.LiveWhy) { $Ctx.LiveWhy } else { $null }
    # the newer of the two readings wins - a /usage opened in a window can be
    # fresher than the last live answer. With live usage off, the cache alone:
    # a live figure from before would otherwise stay up, frozen.
    # A live figure goes stale only once an ask is overdue: idle, the next one
    # is 3 x usageSeconds away.
    $liveStale = [Math]::Max(15, 3 * $cfg.usageSeconds / 60 + 5)
    if ($cfg.liveUsage -and $Ctx.Live -and (-not $Ctx.Cache -or $Ctx.Live.At -ge $Ctx.Cache.At)) { $out.Add((ConvertTo-ChatOverlayUsage 'Claude' 'live' $Ctx.Live $now $why $Blocks $liveStale)) }
    elseif ($Ctx.Cache) { $out.Add((ConvertTo-ChatOverlayUsage 'Claude' 'cache' $Ctx.Cache $now $why $Blocks)) }
    # Codex: the newer of the live answer and the rollout's snapshot - a turn
    # run since the last ask has the fresher figure. Off, the rollout alone.
    $cxLive = if ($cfg.codexUsage) { $Ctx.CodexLive } else { $null }
    if ($cxLive -and (-not $Ctx.Codex -or $cxLive.At -ge $Ctx.Codex.At)) { $out.Add((ConvertTo-ChatOverlayUsage 'Codex' 'live' $cxLive $now $Ctx.CodexWhy $Blocks $liveStale)) }
    elseif ($Ctx.Codex) { $out.Add((ConvertTo-ChatOverlayUsage 'Codex' 'rollout' $Ctx.Codex $now $null $Blocks)) }
    if ($cfg.copilotUsage -and $Ctx.Copilot) { $out.Add((ConvertTo-ChatOverlayUsage 'Copilot' 'live' $Ctx.Copilot $now $Ctx.CopilotWhy @{} $liveStale)) }
    if ($cfg.antigravityUsage -and $Ctx.AgyLive) { $out.Add((ConvertTo-ChatOverlayUsage 'Antigravity' 'live' $Ctx.AgyLive $now $Ctx.AgyWhy @{} $liveStale)) }
    # where usage was last spent: what lets the panel show a gauge for usage
    # spent elsewhere (Select-ChatOverlayActiveUsage)
    Set-ChatOverlayUsageSpent $Ctx $out
    return $out.ToArray()
}

function Request-ChatOverlayUsageRefresh {
    <#
    The refresh button, or cyberdeck -Refresh: ask the endpoint on this
    pass, ask codex app-server and gh again, and read Claude Code's and
    Codex's own copies again. Not inside a
    wait the endpoint itself named - asking early only earns another
    refusal - and not twice in 20 s. What came of it is kept in
    $Ctx.Refresh for the panel to say (Get-ChatOverlayRefreshNote): a click
    that changes no figure otherwise looks like one that did nothing.
    #>
    param($Ctx)
    $now = Get-Date
    $Ctx.CacheAt = [datetime]::MinValue
    $Ctx.CodexAt = [datetime]::MinValue
    $Ctx.CodexListAt = [datetime]::MinValue
    if (-not $Ctx.CopilotFetch -and -not ($Ctx.CopilotTriedAt -and ($now - $Ctx.CopilotTriedAt).TotalSeconds -lt 20)) { $Ctx.CopilotTriedAt = $null }
    # Codex's ask, its backoff too: none of its waits is one a server named,
    # and a click is the way to say "try now" after codex was installed or
    # logged in
    if (-not $Ctx.CodexFetch -and -not ($Ctx.CodexTriedAt -and ($now - $Ctx.CodexTriedAt).TotalSeconds -lt 20)) {
        $Ctx.CodexTriedAt = $null
        $Ctx.CodexHoldUntil = [datetime]::MinValue
    }
    # Antigravity's too: a click is the way to say "try now" after agy was
    # installed or signed in
    if (-not $Ctx.AgyFetch -and -not ($Ctx.AgyTriedAt -and ($now - $Ctx.AgyTriedAt).TotalSeconds -lt 20)) {
        $Ctx.AgyTriedAt = $null
        $Ctx.AgyHoldUntil = [datetime]::MinValue
    }
    $kind = if (-not $Ctx.Config.liveUsage) { 'off' }
    elseif ($Ctx.Fetch) { 'asked' }
    elseif ($Ctx.HoldKind -eq 'server' -and $now -lt $Ctx.HoldUntil) { 'held' }
    elseif ($Ctx.LiveTriedAt -and ($now - $Ctx.LiveTriedAt).TotalSeconds -lt 20) { 'recent' }
    else { 'ask' }
    $Ctx.Refresh = @{ Kind = $(if ($kind -eq 'ask') { 'asked' } else { $kind }); At = $now; Done = $null; Ok = $false }
    if ($kind -ne 'ask') { return }
    $Ctx.HoldUntil = $now
    $Ctx.LiveTriedAt = $null
    $Ctx.AuthStamp = $null
}

function Get-ChatOverlayRefreshNote {
    <#
    What the refresh button just did, in a few words for the end of Claude's
    usage line, for 10 s once there is an outcome: asking, when Claude
    answered, or why it was not asked. A click that moves no figure
    otherwise looks like one that did nothing. Pure, for the tests.
    #>
    param($Refresh, $Live, [datetime]$Now)
    if (-not $Refresh) { return $null }
    $end = if ($Refresh.Done) { $Refresh.Done } else { $Refresh.At }
    # an ask ends in 15 s at most, answered or not
    if ($Refresh.Kind -eq 'asked' -and -not $Refresh.Done) { if (($Now - $Refresh.At).TotalSeconds -lt 30) { return 'asking...' } else { return $null } }
    if (($Now - $end).TotalSeconds -ge 10) { return $null }
    switch ($Refresh.Kind) {
        # a refusal: the line says so itself (Get-ChatOverlayUsageStatus)
        'asked' { if ($Refresh.Ok -and $Live) { return "checked $($Live.At.ToString('HH:mm:ss', [System.Globalization.CultureInfo]::InvariantCulture))" } }
        'recent' { return 'just asked' }
        'held' { return 'not asked - wait' }
        'off' { return 'live usage off' }
    }
    return $null
}

function Format-ChatOverlayWhen {
    # a time for a line of the panel: 14:05 today, Fri 14:05 this week, and
    # the date past that - a weekday alone read six months old as last Friday
    param([datetime]$At, [datetime]$Now)
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    if ($At.Date -eq $Now.Date) { return $At.ToString('HH:mm', $inv) }
    if (($Now - $At).TotalDays -lt 6) { return $At.ToString('ddd HH:mm', $inv) }
    return $At.ToString('MMM d', $inv)
}

function Get-ChatOverlayUsageStatus {
    <#
    The few words at the end of a provider's usage line - what used to take
    a row of its own under the bars: when its figure is from, or what is
    happening to it. Asking; what the refresh button just did (-Refresh, the
    short note); a wait the endpoint named; Claude Code's cached copy; Codex's
    last run. Pure, for the tests.
    #>
    param($Usage, [bool]$Asking, [string]$Refresh, $HoldUntil, [datetime]$Now)
    if ($Asking) { return 'asking...' }
    if ($Refresh) { return $Refresh }
    $when = Format-ChatOverlayWhen ([DateTimeOffset]::FromUnixTimeMilliseconds([int64]$Usage.at).LocalDateTime) $Now
    $base = switch ($Usage.source) { 'rollout' { "last run $when" } 'cache' { "cached $when" } default { $when } }
    if (-not $Usage.why) { return $base }
    if ($HoldUntil -and $HoldUntil -gt $Now) { return "$base, retry $($HoldUntil.ToString('HH:mm', [System.Globalization.CultureInfo]::InvariantCulture))" }
    return "$base, ask failed"
}

# Deferred: DEFERRED.md "An Antigravity usage figure after a restart"
function Restore-ChatOverlayUsage {
    # A restart - an update, chatinstall - would forget the last live figure
    # and any wait the endpoint named, and ask again at once: refused again
    # inside that wait, or the older cached figure shown until the next ask.
    # The last snapshot saved has both. The overlay's start and -Print only.
    # Codex's last live figure too, so a restart does not start codex
    # app-server again for a figure minutes old - only one asked under this
    # context's own home: a start from a shell with another CODEX_HOME would
    # show that account's windows as this one's, as live, for 15 minutes.
    param($Ctx)
    $s = Read-ChatqJson $script:ChatOverlayPath
    if (-not $s -or -not $s.PSObject.Properties['header'] -or -not $s.header) { return }
    # the figures held then, each provider's first, whatever is asked here:
    # the next figure is compared with them for where usage was spent
    # (an entry with no spentAt - a snapshot of 1.6.8 - is no figure held;
    # Codex's only where asked under this context's own home, as below)
    $cxHome = [string](Get-ChatField $Ctx 'CodexHome')
    $cxHome = Get-ChatqHomeDir 'codex' $(if ($cxHome) { $cxHome } else { $script:ChatCodexHome })
    if (-not $Ctx.Spent) { $Ctx.Spent = @{} }
    foreach ($e in @((Get-ChatField $s.header 'usage') | Where-Object { $_ -and (Get-ChatField $_ 'provider') -and (Get-ChatField $_ 'at') -and $_.PSObject.Properties['spentAt'] })) {
        if ($e.provider -eq 'Codex') {
            $eh = [string](Get-ChatField $e 'home')
            if (-not $eh -or (Get-ChatqFolderKey $eh) -ne (Get-ChatqFolderKey $cxHome)) { continue }
        }
        if (-not $Ctx.Spent.ContainsKey([string]$e.provider)) { $Ctx.Spent[[string]$e.provider] = $e }
    }
    if (-not $Ctx.Config.liveUsage -and -not $Ctx.Config.codexUsage) { return }
    $local = { param($ms) [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$ms).LocalDateTime }
    $cx = if ($Ctx.Config.codexUsage) { @($s.header.usage | Where-Object { $_ -and $_.provider -eq 'Codex' -and $_.source -eq 'live' -and $_.at })[0] } else { $null }
    $was = if ($cx) { [string](Get-ChatField $cx 'home') } else { '' }
    if ($cx -and $was -and (Get-ChatqFolderKey $was) -eq (Get-ChatqFolderKey $cxHome)) {
        $ws = @($cx.windows | Where-Object { $_ } | ForEach-Object {
                [pscustomobject]@{ Label = [string]$_.label; Percent = [double]$_.percent; Severity = ''
                    ResetsAt = $(if ($_.resetsAt) { & $local $_.resetsAt } else { $null }) }
            })
        if ($ws) {
            $Ctx.CodexLive = [pscustomobject]@{ Windows = $ws; At = (& $local $cx.at); Plan = [string](Get-ChatField $cx 'plan'); Home = $cxHome }
            $Ctx.CodexTriedAt = $Ctx.CodexLive.At
        }
    }
    if (-not $Ctx.Config.liveUsage) { return }
    $u = @($s.header.usage | Where-Object { $_ -and $_.provider -eq 'Claude' -and $_.source -eq 'live' -and $_.at })[0]
    if ($u) {
        $ws = @($u.windows | Where-Object { $_ } | ForEach-Object {
                [pscustomobject]@{ Label = [string]$_.label; Percent = [double]$_.percent; Severity = [string]$_.severity
                    ResetsAt = $(if ($_.resetsAt) { & $local $_.resetsAt } else { $null }) }
            })
        if ($ws) {
            $Ctx.Live = [pscustomobject]@{ Windows = $ws; At = (& $local $u.at) }
            $Ctx.LiveTriedAt = $Ctx.Live.At
        }
    }
    $hold = $s.header.PSObject.Properties['liveHold']
    if ($hold -and $hold.Value -and [int64]$hold.Value -gt [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()) {
        $Ctx.HoldUntil = & $local $hold.Value
        $Ctx.HoldKind = 'server'
        $Ctx.LiveWhy = [string]$s.header.usageWhy
    }
}

#endregion

#region overlay: collecting ----------------------------------------------------

function Find-ChatRecordBack {
    # The last line of $Text holding $Marker that $Take turns into a value,
    # walking back one match at a time, at most $Tries lines: @{ Value; At }.
    # Index lookups rather than a split - this runs over megabytes.
    param([string]$Text, [string]$Marker, [scriptblock]$Take, [int]$Tries = 8)
    $i = $Text.LastIndexOf($Marker, [StringComparison]::Ordinal)
    while ($i -ge 0 -and $Tries -gt 0) {
        $Tries--
        $s = $Text.LastIndexOf([char]10, $i) + 1
        $e = $Text.IndexOf([char]10, $i)
        if ($e -lt 0) { $e = $Text.Length }
        $v = & $Take ($Text.Substring($s, $e - $s))
        if ($v) { return @{ Value = $v; At = $s } }
        $i = if ($s -ge 2) { $Text.LastIndexOf($Marker, $s - 2, [StringComparison]::Ordinal) } else { -1 }
    }
    return $null
}

function Get-ChatLineStamp {
    # The "timestamp" of the transcript line starting at $At, as epoch ms. A
    # timestamp quoted inside a message is escaped, so only the record's own
    # matches.
    param([string]$Text, [int]$At)
    $t = Get-ChatqRecordTime $Text $At
    if ($t) { return ConvertTo-ChatOverlayMs $t }
    return $null
}

function Test-ChatPromptAfter {
    # whether a line after the one at $At in $Text is one $Take accepts
    param([string]$Text, [int]$At, [scriptblock]$Take)
    $i = $Text.IndexOf([char]10, $At)
    while ($i -ge 0) {
        $i = $Text.IndexOf('"type":"user"', $i, [StringComparison]::Ordinal)
        if ($i -lt 0) { return $false }
        $s = $Text.LastIndexOf([char]10, $i) + 1
        $e = $Text.IndexOf([char]10, $i)
        if ($e -lt 0) { $e = $Text.Length }
        if (& $Take ($Text.Substring($s, $e - $s))) { return $true }
        $i = $e
    }
    return $false
}

function Find-ChatTailRecords {
    <#
    The newest prompt and title in a Claude transcript, read backwards from
    the end: 256 KB, then 1 MB at a time, up to -Budget in all. Claude Code
    writes a last-prompt and an ai-title record every turn, a few dozen lines
    before the end rather than on the last line, so the first block nearly
    always holds both - even in a 20 MB chat. Lines are cut on the newline
    byte, so no UTF-8 character is split, and a line longer than 256 KB - tool
    output, never a record this wants - is skipped whole. -From stops it
    there: after a transcript grows, only the new part is read.
    Also: Last, the newest last-prompt record's text whatever won; After, a
    slash command was found and a prompt came after it; UserAt and
    CommandAt, when the newest typed prompt and slash command found were
    sent; Pending, when something was taken off the chat's queue that has
    left no record yet, and Settled, that a user or assistant record came
    after anything taken off it - a read finding neither says nothing
    either way; ActiveAt, the newest block's last timestamp as epoch ms
    (Get-ChatLastStamp), $null when it holds none; Mode, the newest
    permissionMode in what was read (Get-ChatLastMode) - the mode the chat
    runs in, which a typed prompt's record carries - or $null when
    none was (the phone board's m, Get-ChatqPhoneChatMeta's read); LineEnd,
    where the file's last whole line ends: a grown transcript is read on
    from there (Update-ChatOverlayText), so a line still being written as
    this read comes is read whole by the next.
    -Mode: go on reading back until a mode is found too, within -Budget. A
    turn's tool output can run past the first block after its prompt, and
    the last-prompt record near the end ends the read there without it;
    an open chat's mode is read with its title (Update-ChatOverlayText),
    and the grown part alone after that, so it has to be found now.
    #>
    param([string]$Path, [int64]$From = 0, [int64]$Budget = $script:ChatOverlayScanBudget, [switch]$Mode)
    $out = [pscustomobject]@{ Prompt = $null; PromptKind = $null; Last = $null; After = $false; UserAt = $null; CommandAt = $null; Pending = $null
        Settled = $false; ActiveAt = $null; AiTitle = $null; CustomTitle = $null; Mode = $null; Length = 0; LineEnd = 0; Scanned = 0 }
    try { $fs = Open-ChatRead $Path } catch { return $out }
    $lastPrompt = {
        param($l)
        $o = try { $l | ConvertFrom-Json } catch { $null }
        if ($o -and $o.PSObject.Properties['lastPrompt'] -and $o.lastPrompt) {
            $t = ([string]$o.lastPrompt).Trim()
            if ($t -and -not (Test-ChatNoise $t)) { $t -replace '\s+', ' ' }
        }
    }
    # the summary a compaction leaves is a user record too, and reads like one
    $userPrompt = { param($l) if ($l -notlike '*"isCompactSummary":true*') { Read-ClaudePrompt $l } }
    $slash = { param($l) Read-ClaudeSlashCommand $l }
    $newest = $true
    $field = {
        param($l, $n)
        $o = try { $l | ConvertFrom-Json } catch { $null }
        if ($o -and $o.PSObject.Properties[$n] -and $o.$n) { ([string]$o.$n -replace '\s+', ' ').Trim() }
    }
    try {
        $len = $fs.Length
        $out.Length = $len
        $pos = $len
        $carry = $null      # the start of the block after: the rest of the line this one ends in
        $skip = $false      # inside a line too long to keep
        $block = 262144
        $keep = 262144
        $utf8 = [System.Text.Encoding]::UTF8
        while ($pos -gt $From -and $out.Scanned -lt $Budget) {
            $n = [int][Math]::Min($block, $pos - $From)
            $pos -= $n
            $block = 1048576
            $buf = [byte[]]::new($n)
            [void]$fs.Seek($pos, [System.IO.SeekOrigin]::Begin)
            $got = 0
            while ($got -lt $n) { $r = $fs.Read($buf, $got, $n - $got); if ($r -le 0) { break }; $got += $r }
            $out.Scanned += $got
            $script:ChatOverlayBytesRead += $got
            if ($pos + $n -eq $len) {
                # a last line longer than the block is no record wanted, and
                # the next read starts part way into it
                $nl = [Array]::LastIndexOf($buf, [byte]10)
                $out.LineEnd = if ($nl -ge 0) { $pos + $nl + 1 } else { $pos }
            }
            $atStart = $pos -le $From
            $end = $n
            $tail = $carry
            if ($skip) {
                # this block ends inside the long line: drop that part
                $last = [Array]::LastIndexOf($buf, [byte]10)
                if ($last -lt 0) { continue }
                $end = $last + 1
                $tail = $null
                $skip = $false
            }
            $first = if ($atStart) { -1 } else { [Array]::IndexOf($buf, [byte]10, 0, $end) }
            $tailLen = if ($tail) { $tail.Length } else { 0 }
            if (-not $atStart -and $first -lt 0) {
                # the whole block is the middle of one line
                if ($end + $tailLen -gt $keep) { $skip = $true; $carry = $null; continue }
                $joined = [byte[]]::new($end + $tailLen)
                [Array]::Copy($buf, 0, $joined, 0, $end)
                if ($tailLen) { [Array]::Copy($tail, 0, $joined, $end, $tailLen) }
                $carry = $joined
                continue
            }
            $start = if ($atStart) { 0 } else { $first + 1 }
            if (-not $atStart) {
                if ($first -gt $keep) { $skip = $true; $carry = $null }
                else { $carry = [byte[]]::new($first); [Array]::Copy($buf, 0, $carry, 0, $first) }
            }
            $bytes = [byte[]]::new($end - $start + $tailLen)
            [Array]::Copy($buf, $start, $bytes, 0, $end - $start)
            if ($tailLen) { [Array]::Copy($tail, 0, $bytes, $end - $start, $tailLen) }
            $text = $utf8.GetString($bytes)
            if ($newest) {
                $newest = $false
                # Taken off the queue, and no user or assistant record since:
                # a slash command like /compact writes nothing until it ends.
                # A prompt's own record follows its dequeue within milliseconds.
                $dq = $text.LastIndexOf('"operation":"dequeue"', [StringComparison]::Ordinal)
                $said = [Math]::Max($text.LastIndexOf('"type":"user"', [StringComparison]::Ordinal), $text.LastIndexOf('"type":"assistant"', [StringComparison]::Ordinal))
                if ($dq -gt $said) { $out.Pending = Get-ChatLineStamp $text ($text.LastIndexOf([char]10, $dq) + 1) }
                $out.Settled = $said -gt $dq
                # when the chat was last at work: opening it writes records of
                # its own after, but none with a timestamp
                $active = Get-ChatLastStamp $text
                if ($active) { $out.ActiveAt = ConvertTo-ChatOverlayMs $active }
            }
            if (-not $out.Prompt) {
                $lp = Find-ChatRecordBack $text '"type":"last-prompt"' $lastPrompt
                # further back than the others: a turn's tool results are user
                # records too, and there can be dozens after the prompt
                $up = Find-ChatRecordBack $text '"type":"user"' $userPrompt 64
                $cr = Find-ChatRecordBack $text '"content":"<command-name>/' $slash 4
                # the newer of that and one led by its message tag, as 2.1.334
                # writes a command typed; a skill the model loads is led by it
                # too, so that look goes further back
                $cm = Find-ChatRecordBack $text '"content":"<command-message>' $slash 16
                if ($cm -and (-not $cr -or $cm.At -gt $cr.At)) { $cr = $cm }
                if ($lp) { $out.Last = $lp.Value }
                if ($up) { $out.UserAt = Get-ChatLineStamp $text $up.At }
                if ($cr) { $out.CommandAt = Get-ChatLineStamp $text $cr.At }
                # A slash command is no prompt to Claude Code: the last-prompt
                # records after it go on naming the prompt before. So it is the
                # newest thing sent until a prompt is typed after it. Otherwise
                # whichever is later in the file: a prompt still being answered
                # can be newer than the last last-prompt record.
                if ($cr -and -not (Test-ChatPromptAfter $text $cr.At $userPrompt)) { $out.Prompt = $cr.Value; $out.PromptKind = 'command' }
                elseif ($lp -and (-not $up -or $lp.At -ge $up.At)) { $out.Prompt = $lp.Value; $out.PromptKind = 'last' }
                elseif ($up) { $out.Prompt = $up.Value; $out.PromptKind = 'user' }
                if ($cr -and $out.PromptKind -ne 'command') { $out.After = $true }
            }
            if (-not $out.Mode) {
                $out.Mode = Get-ChatLastMode $text
            }
            if (-not $out.AiTitle) {
                $t = Find-ChatRecordBack $text '"type":"ai-title"' { param($l) & $field $l 'aiTitle' } 2
                if ($t) { $out.AiTitle = $t.Value }
            }
            if (-not $out.CustomTitle) {
                $t = Find-ChatRecordBack $text '"type":"custom-title"' { param($l) & $field $l 'customTitle' } 2
                if ($t) { $out.CustomTitle = $t.Value }
            }
            if ($out.Prompt -and ($out.AiTitle -or $out.CustomTitle) -and ($out.Mode -or -not $Mode)) { break }
        }
    }
    finally { $fs.Dispose() }
    return $out
}

function Find-ChatOverlayTranscript {
    # projects/<slug of cwd>/<id>.jsonl; failing that - the slug's case can
    # differ from the cwd the registry holds, which matters off Windows - the
    # one file of that name in any project
    param([string]$ClaudeHome, [string]$Cwd, [string]$SessionId)
    $root = Join-Path $ClaudeHome 'projects'
    if ($Cwd) {
        $p = Join-Path (Join-Path $root (Get-ChatSlug $Cwd)) "$SessionId.jsonl"
        if (Test-Path -LiteralPath $p) { return $p }
    }
    if (-not (Test-Path -LiteralPath $root)) { return $null }
    foreach ($d in @(Get-ChildItem -LiteralPath $root -Directory -EA SilentlyContinue)) {
        $p = Join-Path $d.FullName "$SessionId.jsonl"
        if (Test-Path -LiteralPath $p) { return $p }
    }
    return $null
}

# Deferred: DEFERRED.md "A pass allocates some 20 MB a second"
function Update-ChatOverlayText {
    <#
    The title, newest prompt and mode of one open chat, kept in $Ctx.Text by
    session id. The transcript is read again only when it grew, and then only the new
    part, from the end of the last whole line read (Find-ChatTailRecords'
    LineEnd). It had 64 KB of overlap, which put a string of 130 KB on the
    large object heap for each busy chat every pass; what only that part
    could say is kept from the read before instead: a dequeue stays pending
    until a user or assistant record comes after it, and a command is
    matched against the newest last-prompt seen. One that shrank was
    rewritten, and is read afresh. A chat with no transcript yet (opened,
    nothing sent) is looked for again every 30 s - every 2 s once it is at
    work, as its first prompt writes one: the window's note of it
    (Update-ChatHostWorkNotes) needs the path.
    #>
    param($Ctx, $Session)
    $sid = $Session.SessionId
    $st = $Ctx.Text[$sid]
    if (-not $st) {
        $st = @{ Path = $null; Len = -1; Prompt = $null; PromptKind = $null; Last = $null; CommandAt = $null; Pending = $null; AiTitle = $null; CustomTitle = $null; Sidecar = $null; First = $null; Mtime = $null
            TypedAt = $null; Mode = $null; LineEnd = 0; ActiveAt = $null }
        $Ctx.Text[$sid] = $st
    }
    if (-not $st.Path -or -not (Test-Path -LiteralPath $st.Path)) {
        $miss = $Ctx.Missing[$sid]
        $every = if ($Session.Status -in 'busy', 'waiting') { 2 } else { 30 }
        if ($miss -and ((Get-Date) - $miss).TotalSeconds -lt $every) { return }
        $st.Path = Find-ChatOverlayTranscript $Ctx.ClaudeHome $Session.Cwd $sid
        $st.Len = -1
        if (-not $st.Path) { $Ctx.Missing[$sid] = Get-Date; return }
        $Ctx.Missing.Remove($sid)
    }
    $fi = [System.IO.FileInfo]::new($st.Path)
    if (-not $fi.Exists -or $fi.Length -eq $st.Len) { return }
    $from = 0
    if ($st.Len -gt 0 -and $fi.Length -gt $st.Len) { $from = [Math]::Max($st.LineEnd, $fi.Length - 8MB) }
    else { $st.Prompt = $null; $st.PromptKind = $null; $st.Last = $null; $st.CommandAt = $null; $st.Pending = $null; $st.AiTitle = $null; $st.CustomTitle = $null; $st.First = $null; $st.TypedAt = $null; $st.Mode = $null; $st.ActiveAt = $null }
    # the mode it runs in: the newest the new part names, else the one before
    # (the phone board's chat view says it, ConvertTo-ChatqPhoneBoard) -
    # looked for past the prompt while none is known yet
    $r = Find-ChatTailRecords $st.Path -From $from -Mode:(-not $st.Mode)
    if ($r.Mode) { $st.Mode = $r.Mode }
    # when something was last typed into it - a prompt or a slash command -
    # which a job waiting on you there takes as its answer
    # (Close-ChatqAnsweredJobs)
    $typed = Get-ChatTypedAt $r
    if ($typed -and (-not $st.TypedAt -or $typed -gt [int64]$st.TypedAt)) { $st.TypedAt = $typed }
    if ($r.CustomTitle) { $st.CustomTitle = $r.CustomTitle }
    if ($r.AiTitle) { $st.AiTitle = $r.AiTitle }
    # A command found earlier stays the newest thing sent while the new part
    # holds only a last-prompt record re-written with the prompt before it -
    # Claude Code writes one after every turn, command or not. A prompt typed
    # since, even the same words again, is newer by its own timestamp.
    $typed = $r.UserAt -and $st.CommandAt -and [int64]$r.UserAt -gt [int64]$st.CommandAt
    $keep = $st.PromptKind -eq 'command' -and $r.PromptKind -eq 'last' -and -not $r.After -and $r.Last -eq $st.Last -and -not $typed
    if ($r.Prompt -and -not $keep) { $st.Prompt = $r.Prompt; $st.PromptKind = $r.PromptKind; $st.CommandAt = $r.CommandAt }
    # the newest last-prompt seen, in a part read before too: a command
    # read with none beside it is matched against the one before it
    if ($r.Last) { $st.Last = $r.Last }
    # taken off the queue in a part read before, with nothing since to end it
    if ($r.Pending -or $r.Settled) { $st.Pending = $r.Pending }
    # a part holding only what opening the chat wrote keeps the time before
    if ($r.ActiveAt) { $st.ActiveAt = $r.ActiveAt }
    $st.Len = $r.Length
    $st.LineEnd = $r.LineEnd
    $st.Mtime = $fi.LastWriteTime
    # a rename made in the panel sits beside the transcript
    $side = Join-Path (Join-Path $fi.DirectoryName $sid) 'custom-title.json'
    if (Test-Path -LiteralPath $side) {
        try { $st.Sidecar = [string](([System.IO.File]::ReadAllText($side, [System.Text.Encoding]::UTF8) | ConvertFrom-Json).customTitle) } catch {}
    }
    if (-not $st.CustomTitle -and -not $st.Sidecar -and -not $st.AiTitle -and -not $st.First) {
        # nothing has titled it yet: its first prompt, as the panel would show
        $c = Read-ChatChunk $st.Path 262144
        if ($c) {
            # no @() round it: it hands back one array, which @() would wrap
            # whole, and every line then read as one
            foreach ($l in (Get-ChatJsonLines $c.Head '"type":"user"' 4)) {
                $t = Read-ClaudePrompt $l
                if ($t) { $st.First = $t; break }
            }
        }
    }
}

# Deferred: DEFERRED.md "Background work on the overlay: what it leaves out"
function Update-ChatOverlayBackground {
    <#
    The workflows, background agents and background shells each open chat
    started that are still at work, by session id. The turn that starts one
    ends at once, so Claude's registry calls the chat idle while the work
    goes on - in whatever folder the chat is. Judged as Test-ChatIdle and
    the reload wait judge it (Get-ChatBackgroundTasks' reading), shells
    added: only a chat whose every process is idle - busy or waiting says
    enough - and only starts made since its first open process started,
    since the work dies with the process that ran it. None a print-mode run
    made once no such run of the chat is alive (Test-ChatPrintLive, over
    -Alive: every live entry, print mode too). -Live: the pass's
    interactive entries.
    Shells count as many of the newest as there are shells running under
    the chat's processes (Get-ChatShellChildCount) - one stopped from the
    task list leaves nothing in the transcript - or all of them when that
    cannot be told. The reload checks leave shells out, since a dev server
    never ends; the overlay only shows, and says shell, so a server reads as
    what it is.
    Each transcript - the one Update-ChatOverlayText found - is read on from
    where the last pass stopped (Update-ChatBackgroundScan, kept in -Cache
    by path), and not at all while it is untouched since that process
    started. One not yet read to its end counts as none until it is: an
    end further on would take back what the part read says. Past -SliceMs
    on -Watch, the pass's clock, a pass reads one transcript and no more:
    the rest keep what their last reading said. -Whole reads each to its
    end at once, for a caller no next pass follows - cyberdeck -Print,
    the phone board's scan.
    Returns session id -> @{ Count; Workflows; Agents; Shells; Since (epoch
    ms of the oldest start, or $null) }, for Get-ChatOverlayRows.
    #>
    param([hashtable]$Cache, [object[]]$Live, [object[]]$Alive, [hashtable]$Texts, $Watch, [int]$SliceMs = $script:ChatOverlaySliceMs,
        [switch]$Whole)
    $out = @{}
    if ($null -eq $Cache) { return $out }
    if ($Whole) { $Watch = $null }
    $bySid = [ordered]@{}
    foreach ($e in @($Live)) {
        if (-not $e -or -not $e.SessionId) { continue }
        $sid = [string]$e.SessionId
        if (-not $bySid.Contains($sid)) { $bySid[$sid] = [System.Collections.Generic.List[object]]::new() }
        $bySid[$sid].Add($e)
    }
    $keep = @{}
    $work = 0
    foreach ($sid in @($bySid.Keys)) {
        $es = @($bySid[$sid])
        $t = if ($Texts) { $Texts[$sid] } else { $null }
        $path = if ($t) { [string]$t.Path } else { '' }
        if (-not $path) { continue }
        $keep[$path] = $true
        if (@($es | Where-Object { $_.Status -in 'busy', 'waiting' }).Count) { continue }
        $since = [datetime]::MaxValue
        foreach ($e in $es) { $s = Get-ChatqEntryStart $e; if ($s -lt $since) { $since = $s } }
        $fi = [System.IO.FileInfo]::new($path)
        # untouched since its first process started: that has started nothing
        if (-not $fi.Exists -or $fi.LastWriteTime -lt $since) { continue }
        $st = $Cache[$path]
        # one reading a pass whatever the time, as the Recent list takes one:
        # the transcripts before it can use the whole slice pass after pass
        $late = $Watch -and $work -gt 0 -and $Watch.ElapsedMilliseconds -gt $SliceMs
        if (-not $st) {
            if ($late) { continue }
            $st = @{}
            $Cache[$path] = $st
        }
        if (-not $late -and ($fi.Length -ne $st.Offset -or -not $st.Done)) {
            $work++
            Update-ChatBackgroundScan $st $path
            # -Whole: to its end now, a piece at a time - no next pass goes on
            while ($Whole -and -not $st.Done) {
                $was = $st.Offset
                Update-ChatBackgroundScan $st $path
                if ($st.Offset -eq $was) { break }
            }
        }
        if (-not $st.Done) { continue }
        $skip = -not (Test-ChatPrintLive $Alive $sid)
        $open = @(Select-ChatBackgroundOpen $st.Open $since -SkipPrint:$skip -Shells -SessionDir (Get-ChatSessionDir $path))
        $shells = @($open | Where-Object { $_.Kind -eq 'shell' })
        if ($shells.Count) {
            # every process of the chat, a print-mode run's too: its shells
            # are under it. As many of the newest as there are shells there -
            # one stopped from the task list leaves no mark in the transcript
            $pids = @(@($es) + @(@($Alive) | Where-Object { $_ -and [string]$_.SessionId -eq $sid }) |
                ForEach-Object { [int](Get-ChatField $_ 'Pid') } | Where-Object { $_ -gt 0 } | Select-Object -Unique)
            $n = Get-ChatShellChildCount $pids
            if ($null -ne $n -and $n -lt $shells.Count) {
                $gone = @($shells | Select-Object -First ($shells.Count - $n) | ForEach-Object { $_.Id })
                $open = @($open | Where-Object { $_.Id -notin $gone })
            }
        }
        if (-not $open.Count) { continue }
        $first = $null
        foreach ($o in $open) { if ($o.At -and (-not $first -or $o.At -lt $first)) { $first = $o.At } }
        $out[$sid] = [pscustomobject]@{
            Count     = $open.Count
            Workflows = @($open | Where-Object { $_.Kind -eq 'workflow' }).Count
            Agents    = @($open | Where-Object { $_.Kind -eq 'agent' }).Count
            Shells    = @($open | Where-Object { $_.Kind -eq 'shell' }).Count
            Since     = $(if ($first) { ConvertTo-ChatOverlayMs $first } else { $null })
        }
    }
    foreach ($k in @($Cache.Keys)) { if (-not $keep[$k]) { $Cache.Remove($k) } }
    return $out
}

# Windows' own process list, pid, parent and file name alone, in a
# millisecond or two: Toolhelp32. A WMI query costs 0.4 s, far too much for
# the thread the Windows panel draws on.
$script:ChatProcSnapCode = @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public static class ChatProcSnap {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Entry32 {
        public uint dwSize; public uint cntUsage; public uint th32ProcessID; public IntPtr th32DefaultHeapID;
        public uint th32ModuleID; public uint cntThreads; public uint th32ParentProcessID; public int pcPriClassBase;
        public uint dwFlags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string szExeFile;
    }
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr CreateToolhelp32Snapshot(uint flags, uint pid);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool Process32FirstW(IntPtr h, ref Entry32 e);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool Process32NextW(IntPtr h, ref Entry32 e);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    // "<parent pid>|<file name>" per process; null when Windows gives none
    public static string[] Children() {
        IntPtr h = CreateToolhelp32Snapshot(2, 0);
        if (h == IntPtr.Zero || h == new IntPtr(-1)) { return null; }
        List<string> found = new List<string>();
        try {
            Entry32 e = new Entry32();
            e.dwSize = (uint)Marshal.SizeOf(typeof(Entry32));
            if (Process32FirstW(h, ref e)) {
                do { found.Add(e.th32ParentProcessID + "|" + e.szExeFile); } while (Process32NextW(h, ref e));
            }
        }
        finally { CloseHandle(h); }
        return found.ToArray();
    }
}
'@
# the last list taken, kept for ChatShellChildTtlSeconds: one serves every
# chat of a pass
$script:ChatShellChildList = $null
$script:ChatShellChildTtlSeconds = 3
# tests: stands in for the process list - given a pid, how many shells are
# under it, or $null
$script:ChatShellChildSeam = $null

# Deferred: DEFERRED.md "Background shells and "safe to reload""
# Deferred: DEFERRED.md "The self-test on a slow machine: what is left"
function Get-ChatShellChildCount {
    <#
    How many shells run straight under these chat processes (-Pids): Claude
    Code's Bash tool starts one for each command, bash.exe on Windows, and a
    background command is one of them for as long as it runs. A chat Claude
    calls idle runs no other command there - but a background agent it
    started runs its own, so the count is an upper bound, not a match.
    Only a shell counts: the console host is always there, and MCP servers
    are node, python, npx or cmd. $null when it cannot be told: off Windows,
    or Windows gave no list.
    #>
    param([int[]]$Pids, [datetime]$Now = (Get-Date))
    $want = @($Pids | Where-Object { $_ -gt 0 })
    if (-not $want.Count) { return $null }
    if ($script:ChatShellChildSeam) {
        $n = 0
        foreach ($p in $want) {
            $c = & $script:ChatShellChildSeam $p
            if ($null -eq $c) { return $null }
            $n += [int]$c
        }
        return $n
    }
    if (-not $script:ChatqIsWindows) { return $null }
    $l = $script:ChatShellChildList
    if (-not $l -or $l.At -gt $Now -or ($Now - $l.At).TotalSeconds -ge $script:ChatShellChildTtlSeconds) {
        $rows = $null
        try {
            if (-not ('ChatProcSnap' -as [type])) { Invoke-ChatCompile { Add-Type -TypeDefinition $script:ChatProcSnapCode } }
            $rows = [ChatProcSnap]::Children()
        }
        catch { $rows = $null }
        $l = @{ At = $Now; Rows = $rows }
        $script:ChatShellChildList = $l
    }
    if ($null -eq $l.Rows) { return $null }
    $n = 0
    foreach ($r in $l.Rows) {
        $bar = $r.IndexOf('|')
        if ($bar -lt 1 -or [int]$r.Substring(0, $bar) -notin $want) { continue }
        if ($r.Substring($bar + 1) -match '^(bash|sh|zsh|dash|fish)(\.exe)?$') { $n++ }
    }
    return $n
}

function Format-ChatOverlayBackground {
    # A row's words for the background work it has out (Update-ChatOverlayBackground):
    # workflow, 2 workflows, agent, 3 agents, shell, 2 shells - or
    # background, for a mix or a start of none of these kinds. Pure.
    param($Info)
    $n = [int](Get-ChatField $Info 'Count')
    if ($n -le 0) { return '' }
    foreach ($k in @(@('Workflows', 'workflow'), @('Agents', 'agent'), @('Shells', 'shell'))) {
        if ([int](Get-ChatField $Info $k[0]) -eq $n) { if ($n -eq 1) { return $k[1] } else { return "$n $($k[1])s" } }
    }
    return 'background'
}

function Get-ChatTypedAt {
    # when the newest thing typed into a chat was sent - a prompt or a slash
    # command - from Find-ChatTailRecords' answer, as epoch ms; $null for none
    param($Records)
    $at = $null
    foreach ($v in @($Records.UserAt, $Records.CommandAt)) { if ($v -and (-not $at -or [int64]$v -gt $at)) { $at = [int64]$v } }
    return $at
}

function Test-ChatqJobAnswered {
    # A job parked on needs-input is answered once something was typed into
    # its chat after it stopped - in VS Code, a terminal, or by a later job.
    # Its own prompt went in before it stopped, so never counts. Pure.
    param($Job, $TypedAt)
    if (-not $Job -or [string]$Job.state -ne 'needs-input' -or -not $TypedAt) { return $false }
    $end = ConvertTo-ChatqDate $Job.endedAt
    if (-not $end) { return $false }
    return [int64]$TypedAt -gt (ConvertTo-ChatOverlayMs $end)
}

function Close-ChatqAnsweredJobs {
    <#
    The jobs parked on needs-input whose chat has been answered since - the
    run could not go on, and you went on in the chat yourself - skipped, as a
    reply from the phone skips one: left as they were, the overlay, chatqlist
    and the phone's status went on saying the chat needs you. An open chat
    answers from what the overlay reads of it anyway ($Ctx.Text); one not
    open, from its transcript's tail, read only once it has changed since the
    job stopped, and at most once a minute ($Ctx.Answered). Each is looked up
    again right before it is skipped: a reply may have requeued it meanwhile.
    The ids skipped.
    #>
    param($Ctx, [datetime]$Now = (Get-Date))
    if (-not $Ctx.Answered) { $Ctx.Answered = @{} }
    $out = [System.Collections.Generic.List[string]]::new()
    foreach ($jw in @($Ctx.Jobs)) {
        $j = if ($jw) { $jw.Job } else { $null }
        if (-not $j -or [string]$j.state -ne 'needs-input' -or $j.provider -ne 'claude' -or -not $j.sessionId) { continue }
        $t = $Ctx.Text[[string]$j.sessionId]
        $typed = if ($t) { $t.TypedAt } else { $null }
        if (-not $typed -and $j.path) {
            $seen = $Ctx.Answered[[string]$j.id]
            $fi = [System.IO.FileInfo]::new([string]$j.path)
            $end = ConvertTo-ChatqDate $j.endedAt
            if ($fi.Exists -and $end -and $fi.LastWriteTime -gt $end -and
                (-not $seen -or ($seen.Len -ne $fi.Length -and ($Now - $seen.At).TotalSeconds -ge 60))) {
                $typed = Get-ChatTypedAt (Find-ChatTailRecords $fi.FullName)
                $Ctx.Answered[[string]$j.id] = @{ Len = $fi.Length; At = $Now; TypedAt = $typed }
            }
            elseif ($seen) { $typed = $seen.TypedAt }
        }
        if (-not (Test-ChatqJobAnswered $j $typed)) { continue }
        $cur = Find-ChatqJob $j.id -Exact
        if (-not $cur -or [string]$cur.state -ne 'needs-input') { continue }
        Complete-ChatqJob $cur 'skipped' ([pscustomobject]@{ kind = 'skipped'; reason = 'answered in the chat' }) 'answered in the chat'
        $Ctx.Answered.Remove([string]$j.id)
        $out.Add([string]$j.id)
    }
    return $out.ToArray()
}

function Sync-ChatqAnsweredJobs {
    <#
    Close-ChatqAnsweredJobs for a reader with no overlay behind it - chatqlist
    and the phone's Status - so either says what the overlay would when the
    overlay is not running: a job whose chat you went on in is skipped before
    it is listed. No open chat is known here, so each needs-input job's
    transcript tail is read, and only for a job whose chat moved after it
    stopped - most never did, and cost a file stat. $Jobs is what the caller
    already read; the ids skipped, or none when anything went wrong - a list
    that stays a little stale beats one that fails.
    #>
    param([object[]]$Jobs)
    $wait = @($Jobs | Where-Object { $_ -and [string]$_.state -eq 'needs-input' })
    if (-not $wait) { return @() }
    $ctx = @{ Jobs = @($wait | ForEach-Object { [pscustomobject]@{ Job = $_; First = '' } }); Text = @{}; Answered = @{} }
    try { return @(Close-ChatqAnsweredJobs $ctx) } catch { return @() }
}

# the process whose window is in front, read, never set: for the headless
# host, which has no ChatOverlayNative (Get-ChatForegroundPid) - a type of
# its own, compiled the first time a chat finishes there
$script:ChatForegroundCode = @'
using System;
using System.Runtime.InteropServices;

public static class ChatForeground {
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    public static int Pid() {
        IntPtr h = GetForegroundWindow();
        if (h == IntPtr.Zero) { return 0; }
        uint pid;
        GetWindowThreadProcessId(h, out pid);
        return (int)pid;
    }
}
'@

function Get-ChatForegroundPid {
    # The process whose window is in front, or 0 when that cannot be told:
    # off Windows, a locked screen. The WPF panel's native code where it is
    # loaded, else a type of its own: the headless host draws nothing
    # (ChatForeground). Read, never set.
    if ($script:ChatForegroundSeam) { return [int](& $script:ChatForegroundSeam) }   # tests
    if (-not $script:ChatqIsWindows) { return 0 }
    try {
        if ('ChatOverlayNative' -as [type]) { return [int][ChatOverlayNative]::ForegroundPid() }
        if (-not ('ChatForeground' -as [type])) { Invoke-ChatCompile { Add-Type -TypeDefinition $script:ChatForegroundCode } }
        return [int][ChatForeground]::Pid()
    }
    catch { return 0 }
}

# AllowSetForegroundWindow, called by the shell that asks for the console
# (cyberdeck -Console): a type of its own, as only that shell needs it
$script:ChatForegroundGrantCode = @'
using System;
using System.Runtime.InteropServices;

public static class ChatForegroundGrant {
    [DllImport("user32.dll")] static extern bool AllowSetForegroundWindow(uint pid); // allow-input-hijack - a right handed on, for the user's own cyberdeck -Console
    public static bool Allow(int pid) { return AllowSetForegroundWindow((uint)pid); } // allow-input-hijack - as above
}
'@

function Grant-ChatOverlayHostFront {
    # cyberdeck -Console from a shell reaches the running overlay only as a
    # line in overlay-cmd, so nothing in the overlay held the user's last
    # input to hand the console's window the foreground, and the console came
    # up behind with its taskbar button flashing. The shell is the one the
    # user just typed into: let the overlay's own process (overlay.pid) take
    # the foreground, which it passes on to the console it starts. That pid
    # alone, never any process; Windows takes it back at the next input, and
    # refuses it where this shell holds no foreground right either - then
    # nothing changes. Returns the pid it was given to, 0 for none.
    if (-not $script:ChatqIsWindows) { return 0 }
    $target = 0
    try { $target = [int]([System.IO.File]::ReadAllText($script:ChatOverlayPidPath).Trim()) } catch { return 0 }
    if ($target -le 0) { return 0 }
    if ($script:ChatForegroundGrantSeam) { return $(if (& $script:ChatForegroundGrantSeam $target) { $target } else { 0 }) }   # tests
    if ($env:CHATQ_NOFRONT) { return 0 }
    try {
        if (-not ('ChatForegroundGrant' -as [type])) { Invoke-ChatCompile { Add-Type -TypeDefinition $script:ChatForegroundGrantCode } }
        return $(if ([ChatForegroundGrant]::Allow($target)) { $target } else { 0 })
    }
    catch { return 0 }
}

# Every process with its parent, file name and start, as ChatProcSnap's
# Toolhelp32 list beside the start Windows keeps for each: some 15 ms for
# 370 processes, where the Win32_Process query it stands in for took 0.2 to
# 0.4 s on the thread the Windows panel draws on. A type of its own, not
# more of ChatProcSnap: a process holding that one from an older copy of
# the script would have no such call. The fields are named as
# Win32_Process names them, so either is read the same way.
$script:ChatProcTableCode = @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public static class ChatProcTable {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Entry32 {
        public uint dwSize; public uint cntUsage; public uint th32ProcessID; public IntPtr th32DefaultHeapID;
        public uint th32ModuleID; public uint cntThreads; public uint th32ParentProcessID; public int pcPriClassBase;
        public uint dwFlags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string szExeFile;
    }
    public class Proc { public int ProcessId; public int ParentProcessId; public string Name; public DateTime? CreationDate; }
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr CreateToolhelp32Snapshot(uint flags, uint pid);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool Process32FirstW(IntPtr h, ref Entry32 e);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool Process32NextW(IntPtr h, ref Entry32 e);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
    [DllImport("kernel32.dll")] static extern bool GetProcessTimes(IntPtr h, out long created, out long exited, out long kernel, out long user);
    // every process; null when Windows gives no list
    public static Proc[] List() {
        IntPtr h = CreateToolhelp32Snapshot(2, 0);
        if (h == IntPtr.Zero || h == new IntPtr(-1)) { return null; }
        List<Proc> found = new List<Proc>();
        try {
            Entry32 e = new Entry32();
            e.dwSize = (uint)Marshal.SizeOf(typeof(Entry32));
            if (Process32FirstW(h, ref e)) {
                do {
                    Proc p = new Proc();
                    p.ProcessId = (int)e.th32ProcessID;
                    p.ParentProcessId = (int)e.th32ParentProcessID;
                    p.Name = e.szExeFile;
                    p.CreationDate = Started(e.th32ProcessID);
                    found.Add(p);
                } while (Process32NextW(h, ref e));
            }
        }
        finally { CloseHandle(h); }
        return found.ToArray();
    }
    // when a process started, in local time; null where Windows will not
    // say - System, a process this user may not look at
    static DateTime? Started(uint pid) {
        IntPtr p = OpenProcess(0x1000, false, pid);   // PROCESS_QUERY_LIMITED_INFORMATION
        if (p == IntPtr.Zero) { return null; }
        try {
            long created, exited, kernel, user;
            if (!GetProcessTimes(p, out created, out exited, out kernel, out user) || created <= 0) { return null; }
            return DateTime.FromFileTime(created);
        }
        finally { CloseHandle(p); }
    }
}
'@

function Get-ChatProcessTable {
    <#
    Every process's pid, parent, name and start: a table by pid of @{ Pid;
    Parent; Name; Start }, the name without its .exe, as Get-Process has
    it. From Windows' own list (ChatProcTable); from a Win32_Process query
    only where that cannot be compiled. $null when it cannot be told: off
    Windows, or neither answered.
    #>
    $list = $null
    if ($script:ChatProcessTableSeam) { $list = & $script:ChatProcessTableSeam }   # tests
    elseif ($script:ChatqIsWindows) {
        try {
            if (-not ('ChatProcTable' -as [type])) { Invoke-ChatCompile { Add-Type -TypeDefinition $script:ChatProcTableCode } }
            $list = [ChatProcTable]::List()
        }
        catch { $list = $null }
        if ($null -eq $list) {
            try { $list = @(Get-CimInstance -ClassName Win32_Process -Property ProcessId, ParentProcessId, Name, CreationDate -EA Stop) } catch { $list = $null }
        }
    }
    if ($null -eq $list) { return $null }
    $t = @{}
    foreach ($p in @($list)) {
        if (-not $p) { continue }
        $t[[int]$p.ProcessId] = @{ Pid = [int]$p.ProcessId; Parent = [int]$p.ParentProcessId; Name = ([string]$p.Name -replace '\.exe$', ''); Start = $p.CreationDate }
    }
    return $t
}

# Deferred: DEFERRED.md "The unread dot lives in the overlay's memory"
function Get-ChatOverlayProcessChain {
    <#
    A chat process's pid, then its parents' - up to five - as far as they
    can be told: in VS Code the window's extension host, then the Code.exe
    that owns the window; in a terminal the shell, then what draws it
    (Windows Terminal, mintty, VS Code's pty host) and, for VS Code's own
    terminal, the Code.exe above that. Five, not three: a claude under a
    shell under a shell under tmux or wsl has its window further up. Past a
    Code.exe only another one: what started VS Code holds none of its
    windows. It stops at Explorer too, which owns the desktop and the
    taskbar and started many a terminal, and at a parent younger than its
    child - a pid used again.
    A console handed off to Windows Terminal (its default-terminal setting)
    cannot be matched: the shell's parent is Explorer, or whatever started
    it, never the WindowsTerminal.exe that draws it - so that chat gets its
    dot even while its tab is in front.
    The parents come from -Procs, a holder the pass hands in: one process
    list a pass (Get-ChatProcessTable), taken only once a chain is not known
    yet, and every chain of the pass walked in it - one CIM query a hop was
    a query per hop per chat, on the thread the Windows panel draws on. A
    chain is kept in $Ctx.Chains per process - by pid and start, as the
    registry names it - for as long as that process runs
    (Update-ChatOverlayUnread lets go of the rest); not one whose lookup
    failed - no snapshot, or the chat's own process not in it - which is
    asked again the next time it is wanted.
    #>
    param($Ctx, $Entry, [hashtable]$Procs)
    $id = [int](Get-ChatField $Entry 'Pid')
    if ($id -le 0) { return [int[]]@() }
    $key = "$id|$(Get-ChatField $Entry 'ProcStart')|$(Get-ChatField $Entry 'StartedAt')"
    if (-not $Ctx.Chains) { $Ctx.Chains = @{} }
    if ($Ctx.Chains.ContainsKey($key)) { return $Ctx.Chains[$key] }
    if ($null -eq $Procs) { $Procs = @{} }
    if (-not $Procs.Taken) {
        $Procs.Taken = $true
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $Procs.Table = Get-ChatProcessTable
        # rounded down to a quarter second, as the Recent list's costs are:
        # the log keeps a line once in 5 minutes by its words
        $took = $sw.ElapsedMilliseconds
        if ($took -gt 250) { Write-ChatOverlayLog "the unread check: listing the processes took over $([int][Math]::Floor($took / 250) * 250) ms" }
    }
    $t = $Procs.Table
    $chain = [System.Collections.Generic.List[int]]::new()
    $chain.Add($id)
    if (-not $t -or -not $t.ContainsKey($id)) { return [int[]]$chain.ToArray() }
    $at = $t[$id]
    $inCode = $false
    for ($i = 0; $i -lt 5; $i++) {
        $pp = [int]$at.Parent
        if ($pp -le 0 -or $chain.Contains($pp)) { break }
        # a parent gone is where the chain ends, for good
        $par = $t[$pp]
        if (-not $par) { break }
        $code = $par.Name -match '^Code( - Insiders)?$'
        if ($par.Name -eq 'explorer' -or ($inCode -and -not $code)) { break }
        if ($par.Start -and $at.Start -and $par.Start -gt $at.Start) { break }
        $chain.Add($pp)
        $inCode = $code
        $at = $par
    }
    $Ctx.Chains[$key] = [int[]]$chain.ToArray()
    return $Ctx.Chains[$key]
}

# Deferred: DEFERRED.md "The unread dot lives in the overlay's memory"
function Test-ChatOverlayInFront {
    <#
    Whether one of a chat's processes (-Entries, its registry entries) sits
    under the window in front, -Foreground (a pid; 0 is none known), by its
    chain (Get-ChatOverlayProcessChain, walked in -Procs). One Code.exe owns
    every window of its VS Code, so any of them in front counts - as does
    another tab of the same Windows Terminal. A console window names the
    shell in it, which is in the chain. What cannot be matched is not in
    front: the chat gets its dot, as before this was asked.
    #>
    param($Ctx, [object[]]$Entries, [int]$Foreground, [hashtable]$Procs)
    if ($Foreground -le 0) { return $false }
    foreach ($e in @($Entries)) {
        if ($e -and @(Get-ChatOverlayProcessChain $Ctx $e $Procs) -contains $Foreground) { return $true }
    }
    return $false
}

# Deferred: DEFERRED.md "The unread dot lives in the overlay's memory"
function Update-ChatOverlayUnread {
    <#
    Which chats finished a turn while you were elsewhere, since you last
    opened them from the overlay, kept in $Ctx.Unread by session id, from
    each pass's -Live registry entries and the state the pass before left in
    $Ctx.LastStatus. Busy or waiting to idle marks one - unless its window is
    the one in front at that moment (Test-ChatOverlayInFront): the chat
    someone is typing in was read as it finished, and a dot after every turn
    of it would say nothing. The foreground is read, and a chat's parents
    looked up, only at that change. Busy again, or its session gone, clears
    it; so does an open from the chip that worked (Update-ChatOverlayOpen (removed at C5)).
    A chat open in two windows is at the more urgent of their states, as its
    row is. Held in memory alone: an overlay restart forgets it - which chats
    were read is no file's business, and one marked wrongly after a restart
    would say something it cannot know. Windows only (Invoke-ChatOverlayCycle
    skips it elsewhere): the macOS panel has no chip to clear a dot, and no
    window in front to spare a chat one.
    A chat with a VS Code tab in -Tabs (Read-ChatOpenTabs) is judged by that
    tab, not its program - but by its program where the tab is Shared, which
    is never known to be in front: another tab of the same VS Code in front leaves
    it unseen. Its tab coming to the front clears its dot - coming, kept in
    $Ctx.TabFront, so a Mark unread on the tab in front holds.
    #>
    param($Ctx, [object[]]$Live, [object[]]$Tabs)
    $rank = @{ waiting = 0; busy = 1; idle = 2 }
    $now = @{}
    $mine = @{}
    $procs = @{}
    foreach ($e in @($Live)) {
        if (-not $e -or -not $e.SessionId) { continue }
        $sid = [string]$e.SessionId
        $st = if ($e.Status -in 'waiting', 'busy') { [string]$e.Status } else { 'idle' }
        if (-not $now.ContainsKey($sid) -or $rank[$st] -lt $rank[$now[$sid]]) { $now[$sid] = $st }
        if (-not $mine.ContainsKey($sid)) { $mine[$sid] = [System.Collections.Generic.List[object]]::new() }
        $mine[$sid].Add($e)
        $procs["$([int](Get-ChatField $e 'Pid'))|$(Get-ChatField $e 'ProcStart')|$(Get-ChatField $e 'StartedAt')"] = $true
    }
    $was = if ($Ctx.LastStatus) { $Ctx.LastStatus } else { @{} }
    if (-not $Ctx.Unread) { $Ctx.Unread = @{} }
    # sid to whether any of its tabs is in front; held: every chat with a tab
    $tabbed = @{}
    $held = @{}
    foreach ($t in @($Tabs)) {
        if (-not $t) { continue }
        $ts = [string](Get-ChatField $t 'SessionId')
        $held[$ts] = $true
        if (Get-ChatField $t 'Shared') { continue }
        $tabbed[$ts] = [bool]$tabbed[$ts] -or [bool](Get-ChatField $t 'Front')
    }
    $front = $null
    # the pass's one process snapshot, taken only if a chain is wanted
    $table = @{ Taken = $false; Table = $null }
    foreach ($sid in @($now.Keys)) {
        if ($now[$sid] -eq 'busy') { $Ctx.Unread.Remove($sid) }
        elseif ($now[$sid] -eq 'idle' -and $was[$sid] -in 'busy', 'waiting') {
            if ($tabbed.ContainsKey($sid)) {
                if (-not $tabbed[$sid]) { $Ctx.Unread[$sid] = $true }
                continue
            }
            # read once a pass, and only when some chat just finished
            if ($null -eq $front) { $front = Get-ChatForegroundPid }
            if (-not (Test-ChatOverlayInFront $Ctx $mine[$sid].ToArray() $front $table)) { $Ctx.Unread[$sid] = $true }
        }
    }
    $came = @{}
    foreach ($ts in @($tabbed.Keys)) {
        if (-not $tabbed[$ts]) { continue }
        if (-not ($Ctx.TabFront -and $Ctx.TabFront[$ts])) { $Ctx.Unread.Remove($ts) }
        $came[$ts] = $true
    }
    $Ctx.TabFront = $came
    # a dot set by hand on a chat open in a tab stays while the tab does
    foreach ($k in @($Ctx.Unread.Keys)) { if (-not $now.ContainsKey($k) -and -not $held.ContainsKey($k)) { $Ctx.Unread.Remove($k) } }
    if ($Ctx.Chains) { foreach ($k in @($Ctx.Chains.Keys)) { if (-not $procs[$k]) { $Ctx.Chains.Remove($k) } } }
    $Ctx.LastStatus = $now
}

# tests: how many transcripts the Recent list has read, and how many times
# it has listed them
$script:ChatOverlayRecentReads = 0
$script:ChatOverlayRecentLists = 0

# Deferred: DEFERRED.md "Recent and the picker read the transcripts, not the index"
function Read-ChatOverlayRecentItem {
    <#
    What the Recent list needs of one transcript, or $null for one it leaves
    out: a side transcript (its first line says isSidechain), an empty one
    (64 KB or less with no user or assistant record: what a panel leaves on
    opening a chat whose transcript was gone), or one that names no folder -
    the open chip finds the chat's window by it - or one a /clear started
    that has no real prompt yet. The folder is the first
    "cwd" in the head. Whether that folder is there is not asked here: what
    this says is kept until the transcript moves, and a folder can go or
    come back meanwhile, so the build asks apart (Update-ChatOverlayRecent). The
    title as an open row has it: a rename (the record, or the sidecar a
    rename in the panel writes), Claude's own title - both from one block of
    the tail - then the first real prompt. ActiveAt: when it was last at
    work (Find-ChatTailRecords), as an open row's time is.
    #>
    param([System.IO.FileInfo]$File)
    $script:ChatOverlayRecentReads++
    $c = Read-ChatChunk $File.FullName 65536
    if (-not $c -or -not $c.Head) { return $null }
    $nl = $c.Head.IndexOf("`n")
    $first = if ($nl -ge 0) { $c.Head.Substring(0, $nl) } else { $c.Head }
    if ($first -like '*"isSidechain":true*') { return $null }
    # 128 KB or less is read whole, so the head is all of a 64 KB one
    if ($File.Length -le 65536 -and $c.Head -notlike '*"type":"user"*' -and $c.Head -notlike '*"type":"assistant"*') { return $null }
    $cwd = Get-ChatCwds $c.Head | Select-Object -First 1
    if (-not $cwd) { return $null }
    $r = Find-ChatTailRecords $File.FullName -Budget 262144
    $title = $r.CustomTitle
    if (-not $title) {
        $side = Join-Path (Join-Path $File.DirectoryName $File.BaseName) 'custom-title.json'
        if (Test-Path -LiteralPath $side) {
            try { $title = [string](([System.IO.File]::ReadAllText($side, [System.Text.Encoding]::UTF8) | ConvertFrom-Json).customTitle) } catch {}
        }
    }
    if (-not $title) { $title = $r.AiTitle }
    if (-not $title) {
        # no @(), as in Update-ChatOverlayText
        $cleared = $false
        foreach ($l in (Get-ChatJsonLines $c.Head '"type":"user"' 4)) {
            $t = Read-ClaudePrompt $l
            if ($t) { $title = $t; break }
            if ($l -like '*<command-name>/clear</command-name>*') { $cleared = $true }
        }
        # The session Claude Code's own /clear starts holds only the command
        # and its noise until the user types: no chat yet, so not listed. Only
        # /clear, the one command Claude Code itself opens a session with; once
        # a real prompt follows it is a title and the chat is listed.
        if (-not $title -and $cleared) { return $null }
    }
    return [pscustomobject]@{ Id = $File.BaseName; Cwd = $cwd; Title = $title; Mtime = $File.LastWriteTime; ActiveAt = $r.ActiveAt }
}

function Test-ChatOverlayNetworkPath {
    # A folder on another machine: a UNC path (\\server\share, // too), or
    # one on a mapped network drive. A drive's type is Windows' own word
    # for the letter, asked without going near the drive.
    param([string]$Path)
    if ($Path -match '^[\\/]{2}') { return $true }
    if ($Path -notmatch '^([A-Za-z]):') { return $false }
    $letter = $Matches[1].ToUpperInvariant()
    if ($script:ChatOverlayNetDriveSeam) { return [bool](& $script:ChatOverlayNetDriveSeam $letter) }   # tests
    if (-not $script:ChatqIsWindows) { return $false }
    try { return [System.IO.DriveInfo]::new($letter).DriveType -eq [System.IO.DriveType]::Network } catch { return $false }
}

function Test-ChatOverlayFolder {
    # Whether a Recent chat's folder is there. One on another machine is
    # never asked: this runs on the thread the Windows panel draws on, and a
    # share gone or asleep holds Test-Path for many seconds. It counts as
    # there - Show-ChatFresh says so, once opened, if it is not.
    param([string]$Path)
    if (-not $Path) { return $false }
    if (Test-ChatOverlayNetworkPath $Path) { return $true }
    if ($script:ChatOverlayFolderSeam) { return [bool](& $script:ChatOverlayFolderSeam $Path) }   # tests
    return (Test-Path -LiteralPath $Path -PathType Container)
}

function Split-ChatOverlayRecent {
    # Recent's items, newest first, into $Ctx.Recent - the first $Count -
    # and $Ctx.RecentMore, the rest (Update-ChatOverlayRecent)
    param($Ctx, [object[]]$Items, [int]$Count)
    $all = @($Items | Where-Object { $_ })
    $Ctx.Recent = @($all | Select-Object -First ([Math]::Max(0, $Count)))
    $Ctx.RecentMore = @($all | Select-Object -Skip ([Math]::Max(0, $Count)))
}

# Deferred: DEFERRED.md "Recent and the picker read the transcripts, not the index"
# Deferred: DEFERRED.md "Codex chats on the phone board"
# Deferred: DEFERRED.md "A chat open in a bare root, and the overlay's rows"
function Update-ChatOverlayRecent {
    <#
    The Recent list in $Ctx.Recent: the newest Claude chats not open, for
    the panel to draw under the open ones, each for the open chip to open
    as a tab. Built at most once a minute - and at once when the chats with
    a row of their own (-Skip: open, cut off, queued) changed, since a chat
    just closed belongs in it. Cheap on a 2 s pass: the GUID-named
    transcripts straight under projects/<slug>/ listed, as the cut-off scan
    lists them (its listing lives inside it), newest first, and one read
    again only once its length or time moved - what each said is kept in
    $Ctx.RecentCache. The listing is kept too ($Ctx.RecentFiles), and taken
    again only with a build a minute on or one those chats changed: on a
    projects folder big or slow enough, listing it every pass was the whole
    cost, on the thread the Windows panel draws on. The pass's slice is
    timed from after the listing, and a build always reads at least one
    transcript not yet read: a build past its slice stops, keeps what it
    has, and the next pass goes on from the cache and the same listing - so
    a listing that ate the slice by itself still moves the list on. Whether
    each chat's folder is still there is asked of what was kept as well, at
    most once in ChatOverlayFolderTtlSeconds a folder ($Ctx.Folders) and in
    the slice as a read is; one on another machine is never asked
    (Test-ChatOverlayFolder). $Ctx.RecentWhole lifts the slice: cyberdeck
    -Print's one pass lists the whole count. overlay.recent is how many; 0
    lists nothing.
    $Ctx.RecentPool (the Windows panel's) builds the most overlay.recent
    takes, 20, whatever it is set to, 0 too: the first overlay.recent are
    $Ctx.Recent, the rest $Ctx.RecentMore, which the panel draws only when
    stretched past its Recent lines (Get-ChatOverlayResize (removed at C5)). Split again
    every pass, so a count changed by a drag or the settings box shows
    without a build. Without it RecentMore is empty.
    #>
    param($Ctx, [string[]]$Skip, [datetime]$Now = (Get-Date))
    $n = [int]$Ctx.Config.recent
    $want = if ($Ctx.RecentPool) { 20 } else { $n }
    if ($want -le 0) { $Ctx.Recent = @(); $Ctx.RecentMore = @(); $Ctx.RecentCache = @{}; $Ctx.RecentSig = $null; $Ctx.RecentFiles = $null; $Ctx.Folders = @{}; return }
    $skipSet = @{}
    foreach ($s in @($Skip)) { if ($s) { $skipSet[[string]$s] = $true } }
    $sig = "$want|" + (@($skipSet.Keys | Sort-Object) -join ',')
    if ($sig -eq $Ctx.RecentSig -and ($Now - $Ctx.RecentAt).TotalSeconds -lt 60) {
        if ($Ctx.RecentPool) { Split-ChatOverlayRecent $Ctx (@($Ctx.Recent) + @($Ctx.RecentMore)) $n }
        return
    }
    # a chat just closed: its transcript moved since the listing was taken
    $changed = $sig -ne $Ctx.RecentSig
    $Ctx.RecentSig = $sig
    $Ctx.RecentAt = $Now
    if ($changed -or $null -eq $Ctx.RecentFiles -or ($Now - $Ctx.RecentListAt).TotalSeconds -ge 60) {
        $lw = [System.Diagnostics.Stopwatch]::StartNew()
        $script:ChatOverlayRecentLists++
        $root = Join-Path $Ctx.ClaudeHome 'projects'
        $files = [System.Collections.Generic.List[System.IO.FileInfo]]::new()
        $dirs = try { @([System.IO.DirectoryInfo]::new($root).EnumerateDirectories()) } catch { @() }
        foreach ($d in $dirs) {
            # a folder gone since the list was taken is one folder less
            $fs = try { @($d.EnumerateFiles('*.jsonl')) } catch { @() }
            foreach ($f in $fs) { if ($f.Name.Length -eq 42 -and $f.BaseName -match '^[0-9a-fA-F-]{36}$') { $files.Add($f) } }
        }
        # newest first: Array.Sort by time, not Sort-Object, over thousands
        $all = $files.ToArray()
        $keys = [int64[]]::new($all.Count)
        for ($i = 0; $i -lt $all.Count; $i++) { $keys[$i] = -$all[$i].LastWriteTimeUtc.Ticks }
        if ($all.Count -gt 1) { [Array]::Sort($keys, $all) }
        $seen = @{}
        foreach ($f in $all) { $seen[$f.FullName] = $true }
        foreach ($k in @($Ctx.RecentCache.Keys)) { if (-not $seen[$k]) { $Ctx.RecentCache.Remove($k) } }
        $Ctx.RecentFiles = $all
        $Ctx.RecentListAt = $Now
        # rounded down to a quarter second: the log keeps one line once in 5
        # minutes by its words, which an exact figure would change every time
        $took = $lw.ElapsedMilliseconds
        if ($took -gt 250) { Write-ChatOverlayLog "the recent list: listing the transcripts took over $([int][Math]::Floor($took / 250) * 250) ms" }
    }
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    # -Print's one pass lists the whole count: nothing is drawn meanwhile
    $slice = if ($Ctx.RecentWhole) { [int64]::MaxValue } else { $script:ChatOverlaySliceMs }
    # transcripts read and folders asked after, the slice's two costs
    $work = 0
    if ($null -eq $Ctx.Folders) { $Ctx.Folders = @{} }
    $out = [System.Collections.Generic.List[object]]::new()
    foreach ($f in @($Ctx.RecentFiles)) {
        if ($out.Count -ge $want) { break }
        if ($skipSet[$f.BaseName]) { continue }
        $fsig = "$($f.Length)|$($f.LastWriteTimeUtc.Ticks)"
        $hit = $Ctx.RecentCache[$f.FullName]
        $fresh = $false
        if (-not $hit -or $hit.Sig -ne $fsig) {
            if ($work -gt 0 -and $sw.ElapsedMilliseconds -gt $slice) { $Ctx.RecentAt = [datetime]::MinValue; break }
            $work++
            $fresh = $true
            $item = try { Read-ChatOverlayRecentItem $f } catch { $null }
            $hit = @{ Sig = $fsig; Item = $item }
            $Ctx.RecentCache[$f.FullName] = $hit
        }
        if (-not $hit.Item) { continue }
        # A chat whose folder was deleted since it was read is left out - the
        # open chip finds the chat's window by it - and back once it is made
        # again, the transcript unmoved either way. Asked at most once in
        # ChatOverlayFolderTtlSeconds a folder, by $Now, and in the slice as
        # a read is: a folder on a slow or sleeping disk took the pass with it.
        # A transcript just read has its folder asked with it, so the one a
        # build always reads is always listed or left out, never held over.
        $cwd = [string]$hit.Item.Cwd
        $known = $Ctx.Folders[$cwd]
        if (-not $known -or ($Now - $known.At).TotalSeconds -ge $script:ChatOverlayFolderTtlSeconds -or $known.At -gt $Now) {
            if (-not $fresh -and $work -gt 0 -and $sw.ElapsedMilliseconds -gt $slice) { $Ctx.RecentAt = [datetime]::MinValue; break }
            $work++
            $known = @{ There = (Test-ChatOverlayFolder $cwd); At = $Now }
            $Ctx.Folders[$cwd] = $known
        }
        if ($known.There) { $out.Add($hit.Item) }
    }
    foreach ($k in @($Ctx.Folders.Keys)) { if (($Now - $Ctx.Folders[$k].At).TotalSeconds -ge 2 * $script:ChatOverlayFolderTtlSeconds) { $Ctx.Folders.Remove($k) } }
    $built = @(foreach ($i in $out) {
            [pscustomobject]@{
                key = "recent:$($i.Id)"; kind = 'recent'; provider = 'claude'; status = 'recent'
                project = (Split-Path ([string]$i.Cwd).TrimEnd('\', '/') -Leaf); title = (Format-ChatTitle ([string]$i.Title) 80)
                sessionId = [string]$i.Id; cwd = [string]$i.Cwd; stateText = ''
                since = $(if ($i.ActiveAt) { [int64]$i.ActiveAt } else { ConvertTo-ChatOverlayMs $i.Mtime })
            }
        })
    # Listed by write time, which opening a chat moves without a word said
    # in it: newest first again by what each last said.
    $built = @($built | Sort-Object { [int64]$_.since } -Descending)
    Split-ChatOverlayRecent $Ctx $built $n
    # rounded as the listing's is; the folders asked are in it too. A build
    # that spends its slice is past it by the time it stops - every start's
    # was, and said so - so a line is for a read or a folder that held it a
    # quarter second past the slice. A whole build keeps to none: 250 ms.
    $took = $sw.ElapsedMilliseconds
    $over = if ($Ctx.RecentWhole) { 250 } else { $slice + 250 }
    if ($took -gt $over) { Write-ChatOverlayLog "the recent list: reading the transcripts and asking after their folders took over $([int][Math]::Floor($took / 250) * 250) ms" }
}

function Format-ChatOverlayCutOff {
    # what a chat the limit, a 529 or a VS Code window's restart stopped is
    # waiting on - the restart said as what it was, running out of memory
    # or a crash where VS Code's log said so (Format-ChatRestartCause).
    # -Auto: its auto-continue state (Get-ChatqAutoState), whose short
    # words say it
    param($CutOff, [datetime]$Now = (Get-Date), $Auto)
    if ($Auto -and $Auto.Words) { return [string]$Auto.Words }
    if ($CutOff.Why -eq 'overloaded') { return '529 - waits for Claude' }
    if ($CutOff.Why -eq 'restart') { return "cut off - $(Format-ChatRestartCause ([string](Get-ChatField $CutOff 'Cause')))" }
    $at = Format-ChatOverlayResetAt (ConvertTo-ChatOverlayMs $CutOff.ResetsAt) $Now
    if ($at) { return "cut off - resets $at" }
    return 'cut off - limit over'
}

function Format-ChatOverlayResetAt {
    # A reset still ahead as a clock time: HH:mm on today's date, with the
    # day otherwise; '' when there is none or it has passed. Pure.
    param($ResetsAtMs, [datetime]$Now = (Get-Date))
    if (-not $ResetsAtMs) { return '' }
    $at = try { [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$ResetsAtMs).LocalDateTime } catch { $null }
    if (-not $at -or $at -le $Now) { return '' }
    return (Format-ChatqClockTime $at $Now)
}

function Format-ChatOverlayAskAt {
    # When a limit that is over was over, for the reset ask's words ("limit
    # over at 13:00"): HH:mm on today's date, with the day otherwise. Takes
    # a [datetime] or epoch ms; '' for neither. Pure.
    param($When, [datetime]$Now = (Get-Date))
    $at = $null
    if ($When -is [datetime]) { $at = if ($When.Kind -eq [System.DateTimeKind]::Utc) { $When.ToLocalTime() } else { $When } }
    elseif ($When) { $at = try { [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$When).LocalDateTime } catch { $null } }
    if (-not $at) { return '' }
    return (Format-ChatqClockTime $at $Now)
}

function Get-ChatOverlayResetWindow {
    # The one usage window whose reset a usage line shows, by its label, or
    # $null: of the windows at their limit with a reset ahead, the latest -
    # you are held until then - else the 5h window while its reset is ahead.
    # Pure.
    param($Windows, [datetime]$Now = (Get-Date))
    $nowMs = ConvertTo-ChatOverlayMs $Now
    $best = $null
    $bestAt = [int64]0
    foreach ($w in @($Windows)) {
        if (-not $w) { continue }
        $r = Get-ChatField $w 'resetsAt'
        if (-not $r -or [int64]$r -le $nowMs -or -not (Get-ChatField $w 'limited')) { continue }
        if ([int64]$r -gt $bestAt) { $best = $w; $bestAt = [int64]$r }
    }
    if ($best) { return [string](Get-ChatField $best 'label') }
    foreach ($w in @($Windows)) {
        if (-not $w -or [string](Get-ChatField $w 'label') -ne '5h') { continue }
        $r = Get-ChatField $w 'resetsAt'
        if ($r -and [int64]$r -gt $nowMs) { return '5h' }
    }
    return $null
}

function Get-ChatOverlayWhere {
    # A registry entry's entrypoint as a row's where: vscode for a VS Code
    # panel; run for a print-mode run (Claude Code's SDK entrypoints, which
    # claude -p stamps - chatq's queued prompts among them), which no one
    # types in, so it is no terminal; terminal for any other; '' for none.
    # Pure.
    param([string]$Entrypoint)
    if (-not $Entrypoint) { return '' }
    if ($Entrypoint -eq 'claude-vscode') { return 'vscode' }
    if ($Entrypoint -cin $script:ChatSdkEntrypoints) { return 'run' }
    return 'terminal'
}

function Format-ChatOverlayDeferral {
    # What a queued job waits on when the watcher held it back for a reason
    # of its own (Invoke-ChatqJob): a background command its chat started -
    # since the oldest one's start - or you, in the chat's tab. The words
    # every reader shares: the panel's rows, the console, the phone - made
    # by Format-ChatqDeferWhy, as the lists' and the history's are, so the
    # two never drift apart. $null for any other wait, which the ETA says,
    # and once the hold has run out: the reason stays on the job after it,
    # and would be read as a later hold's. Pure.
    param($Job, [datetime]$Now = (Get-Date))
    if (-not $Job -or [string](Get-ChatField $Job 'state') -ne 'queued') { return $null }
    $du = ConvertTo-ChatqDate (Get-ChatField $Job 'deferUntil')
    if (-not $du -or $du -le $Now) { return $null }
    return (Format-ChatqDeferWhy $Job $Now)
}

function Get-ChatOverlayStateText {
    # the words at the right of a row: what it is doing, a queued prompt it
    # carries (Get-ChatOverlayStateWords), and for how long
    param($Row, [datetime]$Now = (Get-Date))
    $words = Get-ChatOverlayStateWords $Row
    # the reset, or what it waits on, is what it says - not how long ago
    if ([string]$Row.status -eq 'cutoff') { return $words }
    $age = ''
    if ($Row.since -and $Row.status -ne 'queued') {
        $age = ' ' + (Get-ChatAge ([DateTimeOffset]::FromUnixTimeMilliseconds([int64]$Row.since).LocalDateTime))
    }
    return "$words$age"
}

function Get-ChatOverlayStateWords {
    # a row's state words with no age: what it is doing, and a queued
    # prompt it carries. The Windows panel's rows say these beside a clock
    # (Get-ChatOverlayRowClock), which tells the time. A prompt the watcher
    # holds back for a reason of its own says that reason
    # (Format-ChatOverlayDeferral, the job's wait) where its send time
    # would be. Pure.
    param($Row)
    $what = switch ([string]$Row.status) {
        'waiting' { if ($Row.detail) { [string]$Row.detail } else { 'needs you' } }
        'needs-input' { 'needs you' }
        # a chat's own background work says what it is (Get-ChatOverlayRows)
        'busy' { if ($Row.detail) { [string]$Row.detail } else { 'working' } }
        'running' { 'running' }
        # a chat whose job's watch tab is all that is open says how the job
        # ended (Get-ChatOverlayRows' ended) where it would say idle
        'idle' { if ([string](Get-ChatField $Row 'ended')) { [string](Get-ChatField $Row 'ended') } else { 'idle' } }
        'cutoff' { return [string]$Row.detail }
        default { [string]$Row.status }
    }
    $badge = ''
    if ($Row.job) {
        $j = $Row.job
        $jt = switch ([string]$j.state) {
            'queued' {
                if (Get-ChatField $j 'wait') { [string]$j.wait }
                elseif (-not $j.eta) { 'queued' }
                elseif ([string]$j.eta -match '^(\d|[A-Z][a-z]{2} \d)') { "sends $($j.eta)" }
                else { [string]$j.eta }
            }
            'running' { 'running' }
            'needs-input' { 'needs you' }
            default { [string]$j.state }
        }
        if ($Row.kind -eq 'job' -or $Row.status -eq $j.state) { $what = "#$($j.seq) $jt" }
        else { $badge = "#$($j.seq) $jt $($script:ChatqDot) " }
    }
    return "$badge$what"
}

function Get-ChatOverlayRowClock {
    # What a row's clock counts (Format-ChatOverlayRowClock): From, up from
    # when its state began - its since; To, down to a time ahead - a
    # cut-off's reset (resetsAt), a queued job's send time (sendAt). Hold: a
    # queued job, which has no since to count up from once its send time
    # passes or while it waits behind another. No seconds on a row's clock,
    # at work or not: minutes say how long a chat has been at it. Pure.
    param($Row)
    $st = [string]$Row.status
    $from = if ($Row.since) { [int64]$Row.since } else { $null }
    $to = $null
    if ($st -eq 'queued') { $from = $null; $to = Get-ChatField $Row 'sendAt' }
    elseif ($st -eq 'cutoff') { $to = Get-ChatField $Row 'resetsAt' }
    return [pscustomobject]@{
        From = $from; To = $(if ($to) { [int64]$to } else { $null })
        Hold = ($st -eq 'queued')
    }
}

function Format-ChatOverlayRowClock {
    # A row clock's five characters (Get-ChatOverlayRowClock's spec, at
    # -NowMs): hours h minutes - minutes:seconds under an hour where the
    # spec says Live, as the hover card's call clock does - and from a
    # day days d hours, as a chat's age turns to days (Get-ChatAge), the
    # days capped at 99. A
    # countdown rounds its minutes up, so it reads 0h00 only at the time
    # itself, and wears a minus where the first digit is blank. Past its
    # time it counts up from From, or holds at dashes; dashes too for no
    # time at all. Pure.
    param($Spec, [int64]$NowMs)
    $down = $false
    if ($Spec -and $null -ne $Spec.To -and [int64]$Spec.To -gt $NowMs) { $down = $true; $ms = [int64]$Spec.To - $NowMs }
    elseif (-not $Spec -or $Spec.Hold -or $null -eq $Spec.From) { return '--:--' }
    else { $ms = $NowMs - [int64]$Spec.From }
    $sec = [int64][Math]::Floor([Math]::Max([int64]0, [int64]$ms) / 1000)
    if ($Spec.Live -and $sec -lt 3600) { $hi = [int64][Math]::Floor($sec / 60); $lo = $sec % 60; $sep = ':' }
    else {
        $min = if ($down) { [int64][Math]::Ceiling($sec / 60) } else { [int64][Math]::Floor($sec / 60) }
        if ($min -lt 1440) { $hi = [int64][Math]::Floor($min / 60); $lo = $min % 60; $sep = 'h' }
        else { $hrs = [int64][Math]::Floor($min / 60); $hi = [Math]::Min([int64]99, [int64][Math]::Floor($hrs / 24)); $lo = $hrs % 24; $sep = 'd' }
    }
    $head = if ($hi -ge 10) { '{0:D2}' -f $hi } elseif ($down) { "-$hi" } else { " $hi" }
    return "$head$sep$('{0:D2}' -f $lo)"
}

function Get-ChatOverlayCutOffReset {
    # when a cut-off chat's limit resets, as epoch ms, for its row's clock
    # to count down to (Get-ChatOverlayRowClock); $null for a 529 or a
    # restart, which have none. Pure.
    param($CutOff)
    if ([string](Get-ChatField $CutOff 'Why') -in 'overloaded', 'restart') { return $null }
    return (ConvertTo-ChatOverlayMs (Get-ChatField $CutOff 'ResetsAt'))
}

function Read-ChatOpenTabs {
    <#
    The Claude tabs VS Code windows hold with no process behind them, as
    each window's extension writes them to open-tabs/<its ext host pid>.json
    (extension.js writeTabs): @{ SessionId; Cwd; Label; Window; HostPid;
    Front; Shared } a tab, only those whose label as many chats of the
    window's folders give as its tabs have it. Shared: more than one does,
    so which tab is the chat's is not known. Front: the tab in front of a focused window for a second
    (extension.js lookFront), which Update-ChatOverlayUnread reads.
    A job's watch tab (extension.js watchTabChats) also carries Provider
    (codex or claude), Job (its id), State (the job's state word), Title
    and EndedAt (epoch ms, $null when none or no whole number); a Claude
    tab has them '' and $null.
    Read as reload-pending's are (Read-ChatHostFiles): a file whose host
    pid is gone, or alive but started well apart from the file's started (a
    pid reused), is removed; one caught mid-write is skipped, the next look
    has it. One tab a session id, the first file's, but one with no Job over
    a job's watch tab (another window's ended job must not hide a plain
    Claude tab): a chat in two windows is one row - in front where either
    tab is.
    #>
    param([string]$Dir = $script:ChatOverlayOpenTabsDir, [datetime]$Now = (Get-Date))
    $out = [System.Collections.Generic.List[object]]::new()
    $seen = @{}
    foreach ($h in @(Read-ChatHostFiles $Dir $Now)) {
        $r = $h.Data
        foreach ($t in @(Get-ChatField $r 'tabs')) {
            $sid = [string](Get-ChatField $t 'sessionId')
            if ($sid -notmatch '^[0-9a-fA-F-]{36}$') { continue }
            $front = [bool](Get-ChatField $t 'front')
            $tab = [pscustomobject]@{
                SessionId = $sid; Cwd = [string](Get-ChatField $t 'cwd'); Label = [string](Get-ChatField $t 'label')
                Window = [string](Get-ChatField $r 'window'); HostPid = $h.HostPid; Front = $front; Shared = [bool](Get-ChatField $t 'shared')
                # a job's watch tab (extension.js watchTabChats) says whose
                # job it is and how it ended; a Claude tab says none of these
                Provider = [string](Get-ChatField $t 'provider'); Job = [string](Get-ChatField $t 'job'); State = [string](Get-ChatField $t 'state')
                Title = [string](Get-ChatField $t 'title'); EndedAt = $null
            }
            # epoch ms, a whole number only: a string or a fraction is no time
            $ea = Get-ChatField $t 'endedAt'
            if ($ea -is [int] -or $ea -is [long]) { $tab.EndedAt = [int64]$ea }
            elseif (($ea -is [double] -or $ea -is [decimal]) -and $ea -eq [Math]::Floor($ea) -and [Math]::Abs($ea) -lt 9e15) { $tab.EndedAt = [int64]$ea }
            if ($seen[$sid]) {
                # one with no Job replaces a job's watch tab (another
                # window's ended job must not hide a plain Claude tab)
                $old = $seen[$sid]
                $front = $front -or $old.Front
                # a window that is sure of its tab says it for both
                $shared = $tab.Shared -and $old.Shared
                if ($old.Job -ne '' -and $tab.Job -eq '') {
                    $out[$out.IndexOf($old)] = $tab
                    $seen[$sid] = $tab
                }
                $seen[$sid].Front = $front
                $seen[$sid].Shared = $shared
                continue
            }
            $seen[$sid] = $tab
            $out.Add($tab)
        }
    }
    # unrolled: callers take it as @(Read-ChatOpenTabs)
    return $out.ToArray()
}

function Get-ChatFolderKey {
    <#
    What two spellings of one folder share: the path with \ as /, its
    trailing / cut, and its ASCII letters lower-cased. ASCII only, so that
    .NET's case tables and the Rust collector's (tabs.rs folder_key) cannot
    part on a letter. The phone board matches its rows to the open windows
    by it (ConvertTo-ChatqPhoneBoard).
    #>
    param([string]$Path)
    $k = ([string]$Path).Replace('\', '/').TrimEnd('/')
    return [regex]::Replace($k, '[A-Z]+', { param($m) $m.Value.ToLowerInvariant() })
}

function Read-ChatOpenWindows {
    <#
    The folders VS Code windows have open, chat or no chat, as each
    window's extension writes them to open-tabs/<its ext host pid>.json
    (extension.js writeTabs, "folders"): @{ Window; Cwd } a folder. The
    files are read as Read-ChatOpenTabs reads them (Read-ChatHostFiles), in
    the order read, a file's folders in its order; the first of a folder
    (Get-ChatFolderKey) is kept, so a folder two windows hold is one entry.
    A file whose folders is missing, null or not a list gives none, and so
    does a folder that is no string or has no key. Kept apart from
    Read-ChatOpenTabs, whose rows these are not.
    #>
    param([string]$Dir = $script:ChatOverlayOpenTabsDir, [datetime]$Now = (Get-Date))
    $out = [System.Collections.Generic.List[object]]::new()
    $seen = @{}
    foreach ($h in @(Read-ChatHostFiles $Dir $Now)) {
        $r = $h.Data
        # the property itself, assigned and not the value of an if or a
        # function: either hands a one-item list on as its item, which a list
        # of one folder is not to be told from
        $fp = $null
        if ($null -ne $r -and $r.PSObject.Properties['folders']) { $fp = $r.PSObject.Properties['folders'].Value }
        if ($fp -isnot [array]) { continue }
        foreach ($f in $fp) {
            if ($f -isnot [string] -and $f -isnot [datetime]) { continue }
            $cwd = [string]$f
            $key = Get-ChatFolderKey $cwd
            if ($key -eq '' -or $seen[$key]) { continue }
            $seen[$key] = $true
            $out.Add([pscustomobject]@{ Window = [string](Get-ChatField $r 'window'); Cwd = $cwd })
        }
    }
    # unrolled: callers take it as @(Read-ChatOpenWindows)
    return $out.ToArray()
}

# Deferred: DEFERRED.md "A chat open in a bare root, and the overlay's rows"
function Get-ChatOverlayRows {
    <#
    One row per chat, most urgent first. A chat open in two windows is one
    row, with the more urgent of their states. A prompt queued for a chat that
    is open rides on that chat's row; any other job gets a row of its own.
    Pure - everything comes in as parameters - so the tests drive it directly.
      rank 0    waiting on you, or a job that needs input  oldest first
      rank 0.5  cut off by the limit or a 529              newest first
      rank 1    working                                    newest first
      rank 2    a job running                              newest first
      rank 3    idle                                       newest first
      rank 4    queued                                     in queue order
    An idle session row's time is when its transcript was last at work
    (-Texts' ActiveAt), else the registry's: opening an old chat starts a
    process whose entry says now.
    -CutOff: Get-ChatqCutOffChats' rows. An open, idle chat among them takes
    the cut-off state; one not open gets a row of its own; one a job is
    queued or running for leaves it to the job.
    A session row's where: vscode, run or terminal, from its registry
    entry's entrypoint (Get-ChatOverlayWhere), empty when it has none; job
    and cut-off rows run nowhere.
    -Unread: session ids that finished a turn while you were elsewhere,
    since you last opened them from the overlay (Update-ChatOverlayUnread);
    their rows carry unread, the rest not.
    A session row's mode: the permissionMode its transcript last named
    (Update-ChatOverlayText), $null when none was read; the phone board
    says it (ConvertTo-ChatqPhoneBoard).
    -Auto: auto-continue's state per cut-off chat's session id
    (Get-ChatqAutoState). A cut-off row carries it as auto - state, words,
    long, why, seq, jobId - and its words at the right. A continue
    auto-continue queued stays on its chat's cut-off row, magenta, instead
    of taking the row away as a job you queued does: it gets no row of its
    own. Running, it is any job's.
    -Background: Update-ChatOverlayBackground's answer. A chat Claude calls
    idle with a workflow, a background agent or a background shell still at
    work reads as working - busy, with those words (workflow, 2 agents,
    shell) where working would be, its time the oldest one's, and
    background - count, workflows, agents, shells - on its row.
    -Tabs: Read-ChatOpenTabs' answer, VS Code's Claude tabs with no process.
    One whose chat has no row from -Sessions and whose transcript -Texts
    found is a row as an idle session's is, with no pids, where vscode, its
    time the transcript's (its ActiveAt, else its write time), and tab:
    cut-offs, jobs and -Background take it
    as they take that one, and Recent leaves it out by its row.
    A tab that is a job's watch tab (Job) also carries watchJob and ended,
    the job's id and state word, and its row says that word where an idle
    one says idle (Get-ChatOverlayStateWords). One of a Codex job's chat
    (Provider codex) has no transcript to wait for: its row is made at once,
    titled by the tab's Title (else its label), its time the job's EndedAt,
    provider codex, no prompt - and none at all while a job of that chat is
    queued or running, which has its own row.
    -SendAt: Get-ChatqEta's own -SendAt, the time each queued job sends; its row
    carries it as sendAt, epoch ms, and a cut-off row its reset as
    resetsAt (Get-ChatOverlayCutOffReset), for the clocks to count down
    to (Get-ChatOverlayRowClock). Every row carries stateWords, its
    stateText with no age.
    A cut-off row carries stop, what stopped it: limit, overloaded (a
    529), or what ended its window's chats - oom, crash, else restart
    (Format-ChatRestartCause). The native panel's lines tell them apart
    (native/overlay/src/events.rs); native/vectors/overlay-events.json
    pins it.
    #>
    param([object[]]$Sessions, [hashtable]$Texts, [object[]]$Jobs, [hashtable]$Eta, [datetime]$Now = (Get-Date), [object[]]$CutOff, [hashtable]$Unread,
        [hashtable]$Auto, [hashtable]$Background, [object[]]$Tabs, [hashtable]$SendAt)
    $rankOf = @{ 'waiting' = 0; 'needs-input' = 0; 'cutoff' = 0.5; 'busy' = 1; 'running' = 2; 'idle' = 3; 'queued' = 4 }
    $ms = { param($v) ConvertTo-ChatOverlayMs $v }
    $nowMs = ConvertTo-ChatOverlayMs $Now
    $bySid = [ordered]@{}
    foreach ($s in @($Sessions)) {
        if (-not $s -or -not $s.SessionId) { continue }
        $st = if ($s.Status -in 'waiting', 'busy') { [string]$s.Status } else { 'idle' }
        $since = $null
        foreach ($v in @($s.StatusUpdatedAt, $s.UpdatedAt, $s.StartedAt)) { if ($v) { $since = & $ms $v; break } }
        $wf = $s.WaitingFor
        $detail = if ($st -ne 'waiting' -or -not $wf) { $null } elseif ($wf -is [string]) { $wf } else { 'needs you' }
        # where it runs: a VS Code panel; a print-mode run - chatq's queued
        # prompt, or someone's claude -p - which no one types in; or a
        # terminal, any other entrypoint
        $where = Get-ChatOverlayWhere ([string](Get-ChatField $s 'Entrypoint'))
        $row = $bySid[$s.SessionId]
        if ($row) {
            $row.pids = @($row.pids) + @($s.Pid)
            # a run going in beside a window's copy is what the chat is
            # doing now, so it wins the mark
            if (-not $row.where -or $where -eq 'run') { $row.where = $where }
            if ($rankOf[$st] -lt $row.rank) { $row.status = $st; $row.chat = $st; $row.rank = $rankOf[$st]; $row.detail = $detail; $row.since = $since }
            continue
        }
        $t = if ($Texts) { $Texts[$s.SessionId] } else { $null }
        # A panel keeps a process for a new chat tab before anything is sent
        # in it: no transcript, nothing to show, and one for every window.
        if ($st -eq 'idle' -and $t -and -not $t.Path) { continue }
        # Idle since its last record, not since the registry last moved:
        # opening an old chat starts a process, which stamps it now.
        if ($st -eq 'idle' -and $t -and $t.ActiveAt) { $since = [int64]$t.ActiveAt }
        $title = $null
        if ($t) { foreach ($c in @($t.CustomTitle, $t.Sidecar, $t.AiTitle, $t.First)) { if ($c) { $title = $c; break } } }
        if (-not $title) { $title = $s.Name }
        if (-not $since -and $t -and $t.Mtime) { $since = & $ms $t.Mtime }
        $leaf = if ($s.Cwd) { Split-Path ([string]$s.Cwd).TrimEnd('\', '/') -Leaf } else { '' }
        $prompt = if ($t -and $t.Prompt) { [string]$t.Prompt } else { $null }
        $kind = if ($t) { $t.PromptKind } else { $null }
        # working on something sent that has left no record for 3 s: not the
        # prompt before it, so that is not what to show
        if ($st -eq 'busy' -and $t -and $t.Pending -and ($nowMs - [int64]$t.Pending) -ge 3000) { $prompt = $script:ChatOverlayPendingText; $kind = 'pending' }
        if ($prompt -and $prompt.Length -gt 240) { $prompt = $prompt.Substring(0, 239) + $script:ChatqEllipsis }
        $bySid[$s.SessionId] = [pscustomobject]@{
            key = "s:$($s.SessionId)"; kind = 'session'; provider = 'claude'; status = $st; chat = $st; rank = $rankOf[$st]
            project = $leaf; title = (Format-ChatTitle $title 80); prompt = $prompt; promptKind = $kind
            detail = $detail; since = $since; sessionId = $s.SessionId; pids = @($s.Pid); cwd = [string]$s.Cwd; job = $null; order = 0; stateText = ''
            where = $where; unread = [bool]($Unread -and $Unread[[string]$s.SessionId])
            mode = $(if ($t -and $t.Mode) { [string]$t.Mode } else { $null })
            # false while the title is still the first prompt: the overlay's
            # NEW QUEST banner waits for the AI's (card::titled)
            titled = [bool](-not $t -or $t.CustomTitle -or $t.Sidecar -or $t.AiTitle)
        }
    }
    # A VS Code tab with no process behind it (Read-ChatOpenTabs): a
    # window's reload brings its Claude tabs back, and none starts one until
    # something is sent in it. Open all the same, so a row as an idle open
    # chat's - no pids, its time the transcript's - once its transcript was
    # found; a chat with a process keeps that one's row.
    # A job's watch tab (Read-ChatOpenTabs' Job) is the same, for a job that
    # has ended: its chat is idle here, and says how the job ended (ended,
    # watchJob) where a row says idle. A Codex or Antigravity job's chat has no Claude
    # transcript, so its row needs no text - title and time are the tab's
    # own - and none while a queued or running job of that chat has the j:
    # row (a job of either provider, a session id in any case).
    $liveJob = @{}
    foreach ($jw in @($Jobs)) {
        if ($jw -and $jw.Job.sessionId -and $jw.Job.state -in 'queued', 'running') { $liveJob[[string]$jw.Job.sessionId] = $true }
    }
    foreach ($tb in @($Tabs)) {
        if (-not $tb -or -not $tb.SessionId -or $bySid[[string]$tb.SessionId]) { continue }
        $sid = [string]$tb.SessionId
        $watch = [string](Get-ChatField $tb 'Job')
        if ([string](Get-ChatField $tb 'Provider') -in 'codex', 'antigravity', 'copilotcli') {
            if ($liveJob[$sid]) { continue }
            $ended = Get-ChatField $tb 'EndedAt'
            $title = if ([string](Get-ChatField $tb 'Title')) { [string](Get-ChatField $tb 'Title') } else { [string]$tb.Label }
            $bySid[$sid] = [pscustomobject]@{
                key = "s:$sid"; kind = 'session'; provider = [string](Get-ChatField $tb 'Provider'); status = 'idle'; chat = 'idle'; rank = $rankOf['idle']
                project = $(if ($tb.Cwd) { Split-Path ([string]$tb.Cwd).TrimEnd('\', '/') -Leaf } else { '' })
                title = (Format-ChatTitle $title 80); prompt = $null; promptKind = $null
                detail = $null; since = $(if ($null -ne $ended) { [int64]$ended } else { $null }); sessionId = $sid; pids = @(); cwd = [string]$tb.Cwd; job = $null; order = 0; stateText = ''
                where = 'vscode'; unread = [bool]($Unread -and $Unread[$sid])
                mode = $null
                tab = $true
            }
            if ($watch) { Set-ChatqProp $bySid[$sid] 'watchJob' $watch; Set-ChatqProp $bySid[$sid] 'ended' ([string](Get-ChatField $tb 'State')) }
            continue
        }
        $t = if ($Texts) { $Texts[$sid] } else { $null }
        if (-not $t -or -not $t.Path) { continue }
        $title = $null
        foreach ($c in @($t.CustomTitle, $t.Sidecar, $t.AiTitle, $t.First, $tb.Label)) { if ($c) { $title = $c; break } }
        $prompt = if ($t.Prompt) { [string]$t.Prompt } else { $null }
        if ($prompt -and $prompt.Length -gt 240) { $prompt = $prompt.Substring(0, 239) + $script:ChatqEllipsis }
        $bySid[$sid] = [pscustomobject]@{
            key = "s:$sid"; kind = 'session'; provider = 'claude'; status = 'idle'; chat = 'idle'; rank = $rankOf['idle']
            project = $(if ($tb.Cwd) { Split-Path ([string]$tb.Cwd).TrimEnd('\', '/') -Leaf } else { '' })
            title = (Format-ChatTitle ([string]$title) 80); prompt = $prompt; promptKind = $t.PromptKind
            detail = $null; since = $(if ($t.ActiveAt) { [int64]$t.ActiveAt } elseif ($t.Mtime) { & $ms $t.Mtime } else { $null }); sessionId = $sid; pids = @(); cwd = [string]$tb.Cwd; job = $null; order = 0; stateText = ''
            where = 'vscode'; unread = [bool]($Unread -and $Unread[$sid])
            mode = $(if ($t.Mode) { [string]$t.Mode } else { $null })
            tab = $true
        }
        if ($watch) { Set-ChatqProp $bySid[$sid] 'watchJob' $watch; Set-ChatqProp $bySid[$sid] 'ended' ([string](Get-ChatField $tb 'State')) }
    }
    # Idle to Claude, but a workflow, a background agent or a background
    # shell it started is still at work (Update-ChatOverlayBackground):
    # working, in its words, for as long as the oldest has run. Never a chat
    # busy or waiting already.
    if ($Background) {
        foreach ($r in $bySid.Values) {
            $bg = $Background[[string]$r.sessionId]
            if (-not $bg -or $r.status -ne 'idle' -or [int](Get-ChatField $bg 'Count') -le 0) { continue }
            $r.status = 'busy'; $r.chat = 'busy'; $r.rank = $rankOf['busy']
            $r.detail = Format-ChatOverlayBackground $bg
            $bs = Get-ChatField $bg 'Since'
            if ($bs) { $r.since = [int64]$bs }
            Set-ChatqProp $r 'background' ([pscustomobject]@{
                    count = [int](Get-ChatField $bg 'Count'); workflows = [int](Get-ChatField $bg 'Workflows'); agents = [int](Get-ChatField $bg 'Agents')
                    shells = [int](Get-ChatField $bg 'Shells')
                })
        }
    }
    $rows = [System.Collections.Generic.List[object]]::new()
    foreach ($r in $bySid.Values) { $rows.Add($r) }
    $taken = @{}
    # a continue auto-continue queued, still waiting: it rides on its
    # chat's cut-off row rather than taking it away - while that row can say
    # so, its state armed or due. With none (the switch turned to ask or
    # off, a chat back from always, the phone's scan with no states at all)
    # the row would read as a plain cut-off, and the job that still runs at
    # the reset would show nowhere: it keeps a row of its own then.
    $autoWaits = @{}
    $onCut = @{}
    $stopOf = {
        param($c)
        $w = [string](Get-ChatField $c 'Why')
        if ($w -ne 'restart') { return $w }
        $k = [string](Get-ChatField $c 'Cause')
        if ($k -in 'oom', 'crash') { return $k }
        return 'restart'
    }
    foreach ($jw in @($Jobs)) {
        if (-not $jw -or -not $jw.Job.sessionId -or $jw.Job.state -notin 'queued', 'running') { continue }
        $jsid = [string]$jw.Job.sessionId
        $as = if ($Auto) { $Auto[$jsid] } else { $null }
        if ($jw.Job.state -eq 'queued' -and (Get-ChatField $jw.Job 'auto') -and $as -and [string]$as.State -in 'armed', 'due') { $autoWaits[$jsid] = $jw.Job }
        else { $taken[$jsid] = $true }
    }
    foreach ($c in @($CutOff)) {
        if (-not $c -or -not $c.Id -or $taken[[string]$c.Id]) { continue }
        $st = if ($Auto) { $Auto[[string]$c.Id] } else { $null }
        $words = Format-ChatOverlayCutOff $c $Now -Auto $st
        $aj = $autoWaits[[string]$c.Id]
        $ai = if ($st) { [pscustomobject]@{ state = [string]$st.State; words = [string]$st.Words; long = [string]$st.Long; why = [string]$st.Why; seq = $st.Seq; jobId = $st.JobId; cutWhy = [string]$c.Why } } else { $null }
        $ji = if ($aj) { [pscustomobject]@{ seq = [int]$aj.seq; state = 'queued'; eta = $(if ($Eta) { $Eta[$aj.id] } else { $null }) } } else { $null }
        $open = $bySid[[string]$c.Id]
        if ($open) {
            # an open chat that is working again has moved on - but not one
            # working only by background work it still has out, a dev server
            # say: the limit cut its turn off all the same, and that is what
            # waits on you
            if ($open.status -eq 'idle' -or ($open.status -eq 'busy' -and (Get-ChatField $open 'background'))) {
                $open.status = 'cutoff'; $open.chat = 'cutoff'; $open.rank = $rankOf['cutoff']; $open.detail = $words
                # counted from the cut-off, as a cut-off row of its own is -
                # not from when its background work began (its clock, the
                # board's age)
                if ($c.At) { $open.since = & $ms $c.At }
                Set-ChatqProp $open 'auto' $ai
                Set-ChatqProp $open 'resetsAt' (Get-ChatOverlayCutOffReset $c)
                Set-ChatqProp $open 'stop' (& $stopOf $c)
                if ($aj) { $open.job = $ji; $onCut[[string]$aj.id] = $true }
            }
            continue
        }
        $rows.Add([pscustomobject]@{
                key = "c:$($c.Id)"; kind = 'cutoff'; provider = 'claude'; status = 'cutoff'; chat = 'cutoff'; rank = $rankOf['cutoff']
                project = $(if ($c.Cwd) { Split-Path ([string]$c.Cwd).TrimEnd('\', '/') -Leaf } else { '' })
                title = (Format-ChatTitle ([string]$c.Title) 80); prompt = $null; promptKind = $null
                detail = $words; since = $(if ($c.At) { & $ms $c.At } else { $null }); sessionId = [string]$c.Id; pids = @(); cwd = [string]$c.Cwd
                job = $ji; order = 0; stateText = ''; path = [string]$c.Path; where = ''; unread = $false; auto = $ai
                resetsAt = (Get-ChatOverlayCutOffReset $c); stop = (& $stopOf $c)
            })
        if ($aj) { $onCut[[string]$aj.id] = $true }
    }
    $order = 0
    foreach ($jw in @($Jobs)) {
        if (-not $jw) { continue }
        # already on its chat's cut-off row
        if ($onCut[[string]$jw.Job.id]) { continue }
        $j = $jw.Job
        $state = [string]$j.state
        if ($null -eq $rankOf[$state]) { continue }
        $info = [pscustomobject]@{ seq = [int]$j.seq; state = $state; eta = $(if ($Eta) { $Eta[$j.id] } else { $null }); wait = (Format-ChatOverlayDeferral $j $Now) }
        $hit = if ($j.provider -eq 'claude' -and $j.sessionId) { $bySid[[string]$j.sessionId] } else { $null }
        if ($hit) {
            if (-not $hit.job -or $rankOf[$state] -lt $rankOf[$hit.job.state]) { $hit.job = $info }
            # needs-input or running pulls the chat up; queued never pushes it down
            if ($rankOf[$state] -lt $hit.rank) { $hit.rank = $rankOf[$state]; $hit.status = $state }
            continue
        }
        $order++
        $when = switch ($state) {
            'running' { $j.startedAt }
            'needs-input' { $j.endedAt }
            default { $j.createdAt }
        }
        $since = & $ms (ConvertTo-ChatqDate $when)
        $detail = if ($state -eq 'needs-input' -and $j.result -and $j.result.reason) { [string]$j.result.reason } else { $null }
        $rows.Add([pscustomobject]@{
                key = "j:$($j.id)"; kind = 'job'; provider = [string]$j.provider; status = $state; rank = $rankOf[$state]
                project = $(if ($j.cwd) { Split-Path ([string]$j.cwd).TrimEnd('\', '/') -Leaf } else { '' })
                chat = $null; title = (Format-ChatTitle ([string]$j.title) 80); prompt = [string]$jw.First; promptKind = 'job'
                detail = $detail; since = $since; sessionId = [string]$j.sessionId; pids = @(); cwd = [string]$j.cwd
                job = $info; order = $order; stateText = ''; where = ''; unread = $false
                sendAt = $(if ($SendAt -and $SendAt[$j.id]) { & $ms $SendAt[$j.id] } else { $null })
            })
    }
    $sorted = @($rows | Sort-Object @{ Expression = { $_.rank } }, @{ Expression = {
                $s = if ($_.since) { [double]$_.since } else { 0 }
                if ($_.rank -eq 0) { $s } elseif ($_.rank -eq 4) { [double]$_.order } else { -1 * $s }
            }
        })
    foreach ($r in $sorted) {
        $r.stateText = Get-ChatOverlayStateText $r $Now
        Set-ChatqProp $r 'stateWords' (Get-ChatOverlayStateWords $r)
    }
    return $sorted
}

function Get-ChatOverlayNotes {
    # The header's words beyond the usage: a watcher that stopped with
    # prompts waiting, when the next one sends, and an error the collector
    # keeps meeting. When each usage figure is from - its age, asking, a wait
    # the endpoint named, Codex's last run - is at its own line's end or
    # under its name (Get-ChatOverlayUsageStatus); those took a row each here
    # once. Only a Claude figure with no line at all to carry it is said here.
    param($Header)
    $out = [System.Collections.Generic.List[object]]::new()
    # memory running out, first: VS Code's windows die of it (Update-ChatOverlayMemory)
    $mem = Get-ChatField $Header 'memory'
    if ($mem) { $out.Add([pscustomobject]@{ text = (Format-ChatOverlayMemoryText $mem); tone = 'warn'; kind = 'memory' }) }
    # and a program growing fast, what takes it there (Update-ChatOverlayLeaks)
    foreach ($l in @(Get-ChatField $Header 'leaks')) {
        if ($l) { $out.Add([pscustomobject]@{ text = (Format-ChatOverlayLeakText $l); tone = 'warn'; kind = 'leak' }) }
    }
    # a status word not known, one note however many chats have one
    $odd = @(Get-ChatField $Header 'unknownState' | Where-Object { $_ })
    if ($odd.Count) { $out.Add([pscustomobject]@{ text = (Get-ChatqUnknownStatusText $odd) -join "`n"; tone = 'warn'; kind = 'state' }) }
    $cl = @($Header.usage | Where-Object { $_ -and $_.provider -eq 'Claude' })[0]
    if (-not $cl -and $Header.usageWhy) { $out.Add([pscustomobject]@{ text = "usage: $($Header.usageWhy)"; tone = 'dim' }) }
    if ($Header.watcher -eq 'stopped') { $out.Add([pscustomobject]@{ text = 'prompts queued, watcher stopped - chatqrun starts it'; tone = 'warn' }) }
    elseif ($Header.next) { $out.Add([pscustomobject]@{ text = "next queued prompt: $($Header.next)"; tone = 'dim' }) }
    if ($Header.error) { $out.Add([pscustomobject]@{ text = "$($Header.error) - data/logs/overlay.log"; tone = 'error' }) }
    # The reset ask, last. kind 'ask': the Windows panel draws its own banner
    # for it and skips this; -Print and the macOS panel show it as it is.
    $ask = Get-ChatField $Header 'ask'
    if ($ask) {
        $out.Add([pscustomobject]@{ text = "$(Format-ChatqAskHead $ask) - $(Format-ChatqAskCount $ask) can continue"; tone = 'warn'; kind = 'ask' })
    }
    # a reload a VS Code window asks about, kind 'reload': a banner of its own
    # on Windows (Add-ChatOverlayReload (removed at C5)), this line elsewhere
    foreach ($r in @(Get-ChatField $Header 'reload')) {
        if (-not $r) { continue }
        $out.Add([pscustomobject]@{ text = (Format-ChatOverlayReloadText $r); tone = 'warn'; kind = 'reload' })
    }
    return $out.ToArray()
}

function Format-ChatOverlayReloadText {
    # "<window> needs a reload - <why>", the banner's and the note's words
    param($Reload)
    $w = [string](Get-ChatField $Reload 'window')
    if (-not $w) { $w = 'a VS Code window' }
    $t = "$w needs a reload"
    $say = [string](Get-ChatField $Reload 'say')
    if ($say) { $t += " - $say" }
    return $t
}

# Deferred: DEFERRED.md "More than one Claude account"
function New-ChatOverlayContext {
    # everything the collector keeps between passes. -CodexHome is the home
    # Codex usage is read under, the one chatq lists Codex chats from unless
    # told otherwise.
    param([string]$ClaudeHome = $script:ChatClaudeHome, [string]$CodexHome = $script:ChatCodexHome)
    $never = [datetime]::MinValue
    return @{
        ClaudeHome = $ClaudeHome; CodexHome = $CodexHome; Config = (Get-ChatOverlayConfig); Cycle = 0; Verbs = @()
        Registry = @{}; Alive = @{}; PidSig = $null; AliveAt = $never
        Text = @{}; Missing = @{}
        # each open chat's transcript as far as its background work has been
        # read, by path (Update-ChatOverlayBackground)
        Background = @{}
        Jobs = @(); JobsSig = $null; Blocks = @{}; BlocksAt = $never; Answered = @{}
        Watcher = $false; WatcherAt = $never
        Fetch = $null; Live = $null; LiveWhy = $null; LiveFails = 0; LiveTriedAt = $null; HoldUntil = $never; HoldKind = $null; AuthStamp = $null; Refresh = $null
        CopilotFetch = $null; Copilot = $null; CopilotWhy = $null; CopilotTriedAt = $null
        # NoFetch: none of the four asked live here (Update-ChatOverlayUsage)
        NoFetch = $false
        Cache = $null; CacheStamp = $null; CacheAt = $never
        # each provider's last held usage entry (Set-ChatOverlayUsageSpent)
        Spent = @{}
        Codex = $null; CodexFiles = @(); CodexListAt = $never; CodexStamp = $null; CodexAt = $never
        # Codex asked live (Update-ChatOverlayUsage): the ask out, its last
        # answer, why the last one failed, how many in a row, and the wait
        CodexFetch = $null; CodexLive = $null; CodexWhy = $null; CodexFails = 0; CodexTriedAt = $null; CodexHoldUntil = $never
        # Antigravity asked live the same way (agy usage --json)
        AgyFetch = $null; AgyLive = $null; AgyWhy = $null; AgyFails = 0; AgyTriedAt = $null; AgyHoldUntil = $never
        Commands = [System.Collections.Generic.List[object]]::new(); CommandId = 0
        # CutAgain: a cut-off look due before CutAt's minute is up
        CutOff = @(); CutCache = @{}; CutAt = $never; CutAgain = $null; CutSig = $null
        # The reset ask: CutScan is the whole cut-off look, which CutOff (the
        # magenta rows) is a part of; Ask what Get-ChatqResetAsk found this
        # pass; AskState the answered cut-offs and AskShown the announced
        # ones, each read when first needed. WantAsk: this host announces
        # and acts on it (Windows, macOS) - never cyberdeck -Print. AskNews
        # and AskSaid wait for the host to show them, AskAnswer - an answer's
        # outcome a pass carried out - for it to follow; AskPhone holds keys
        # whose phone alert waits for you to be away; AskSavedKeys are those
        # in the snapshot last saved, which the macOS menu showed. AskDue:
        # the ask's timed answer (Update-ChatOverlayAskTimer).
        CutScan = @(); Ask = $null; AskState = $null; AskShown = $null; WantAsk = $false; AskDue = $null
        # the chats a VS Code window's restart cut off (Get-ChatRestartCutOffs),
        # looked for with the cut-off look, and what their transcripts said;
        # and the notes of what each window's chats are doing that the
        # Windows host's passes keep for it (Update-ChatHostWorkNotes)
        RestartScan = @(); RestartCache = @{}; HostWork = $null
        # Windows' memory (Update-ChatOverlayMemory): what it was while low
        # ($null while not), when it was last looked at, when the programs
        # holding the most were; going low for the host to say, whether
        # this time low was said, and when it last was
        MemLow = $null; MemAt = $null; MemTopAt = $null; MemNews = $null; MemSaid = $false; MemToldAt = $null
        # the percent of the last look, low or not, for the panel's status box
        # (header.memoryPct)
        MemPct = $null
        # the programs' bytes by name, each process's with them, and when
        # they were listed, a minute apart at most (Get-ChatOverlayProcessSums);
        # and the leak look (Update-ChatOverlayLeaks): its samples of each
        # process's, 15 minutes kept,
        # when it last took one, the programs growing now, those new for the
        # host's tray, and when each was last said, by name
        Sums = $null; SumsAt = $null
        LeakSamples = @(); LeakAt = $null; Leaks = @(); LeakNews = $null; LeakToldAt = @{}
        AskNews = $null; AskSaid = $null; AskAnswer = $null; AskPhone = @{}; AskSavedKeys = @()
        # the Recent list (Update-ChatOverlayRecent) - built only for a reader
        # that draws it (WantRecent) - and which chats finished a turn unseen,
        # with each chat process's parents (Update-ChatOverlayUnread) -
        # Windows only (WantUnread): in memory alone. Folders: whether each
        # Recent chat's folder is there, and when that was asked.
        # RecentWhole: no slice on the Recent build - cyberdeck -Print's.
        # RecentPool: build 20 whatever overlay.recent says, the rest past it
        # in RecentMore - the Windows host's, which stretches into them.
        Recent = @(); RecentCache = @{}; RecentAt = $never; RecentSig = $null; RecentFiles = $null; RecentListAt = $never; WantRecent = $true
        Folders = @{}; RecentWhole = $false; RecentMore = @(); RecentPool = $false
        # VS Code's Claude tabs with no process (Read-ChatOpenTabs), read
        # every 2 s, with the folders VS Code's windows have open
        # (Read-ChatOpenWindows)
        Tabs = @(); Windows = @(); TabsAt = $never
        LastStatus = @{}; Unread = @{}; Chains = @{}; WantUnread = [bool]$script:ChatqIsWindows
        ViewSig = $null; SavedSig = $null; SavedAt = $never
        # auto-continue's automatic mode (src/auto-continue.ps1): WantAuto,
        # set by the Windows and macOS hosts, lets a pass queue; the states
        # for the rows, the markers and the ended jobs they name, the switch,
        # and what the last pass queued for the host to say
        WantAuto = $false; AutoStates = @{}; AutoMarkers = $null; AutoEnded = @(); AutoOn = $false
        AutoQueued = [System.Collections.Generic.List[object]]::new()
        # the reloads VS Code windows ask about (Read-ChatReloadPending), read
        # every 2 s; ReloadAnswered: "<pid>:<id>" answered here, and when, left
        # out until the window has taken the answer; ReloadSeen: "<pid>:<id>"
        # and when a pass first had it, left out 30 s on
        Reloads = @(); ReloadsAt = $never; ReloadAnswered = @{}; ReloadSeen = @{}
        # the code on disk as the host started (Get-ChatOverlayCodeStamp) -
        # noted by the Windows and macOS hosts alone - when it was last looked
        # at, and a change seen, not yet held still (Test-ChatOverlayCodeChanged)
        CodeStamp = $null; CodeLookAt = $null; CodeSeen = $null; CodeSeenAt = $null
    }
}

# Deferred: DEFERRED.md "A `claude -p` that is not chatq's"
function Invoke-ChatOverlayCycle {
    <#
    One pass of the collector: what runs, what each chat said last, the queue
    and usage, turned into the snapshot a renderer draws - and saved to
    data/overlay.json when it changed, or every 10 s so a reader can tell the
    collector is alive. Cheap by construction: a file is read again only once
    it changed, and transcript reading stops when the pass has used its slice
    of time, leaving the rest for the next.
    -Sync waits for the usage endpoint; -Peek takes no commands and saves
    nothing, so cyberdeck -Print never gets in a running overlay's way.
    #>
    param($Ctx, [switch]$Sync, [switch]$Peek)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $now = Get-Date
    $Ctx.Cycle++
    $err = $null

    # commands first: a stop must not wait on a slow pass
    # @() around the if: an empty array out of a branch would assign $null
    $Ctx.Verbs = @(if (-not $Peek) { Receive-ChatOverlayCommands })
    # auto-continue's switch, from the Mac's menu or a shell: set here, for
    # every host, and not handed on - a reload in its place
    $Ctx.Verbs = @(Invoke-ChatOverlayAutoVerbs $Ctx $Ctx.Verbs)
    if ($Ctx.Verbs -contains 'reload') { $Ctx.Config = Get-ChatOverlayConfig }
    if ($Ctx.Verbs -contains 'refresh') { Request-ChatOverlayUsageRefresh $Ctx }
    # The reset ask is acted on only by a host that shows it, and never in
    # a -Peek pass. The macOS menu's answers come in as verbs naming the
    # cut-offs its items showed ("ask-go k1,k2"): its title is set by a
    # timer that does not fire while the menu is open, so the snapshot saved
    # since can name one more, which it never showed. A bare verb, from a
    # shell, is about the chats the saved snapshot named.
    # With the switch on, the limit's cut-offs are queued by themselves, but
    # the chats a window's restart cut off are asked about where
    # autoContinueCrash is off (Get-ChatqResetAsk -RestartOnly).
    # Its outcome is kept in AskAnswer for the host to follow, as the WPF
    # host follows its own (Invoke-ChatOverlayAskAnswer (removed at C5)): the watcher it
    # asked for, or an ask that had changed - the headless host's
    # (Start-ChatOverlayHeadlessHost).
    $askOn = $Ctx.Config.autoContinue -eq 'ask'
    $askAny = $askOn -or $Ctx.Config.autoContinue -eq 'on'
    $act = $askAny -and $Ctx.WantAsk -and -not $Peek
    $askVerb = @($Ctx.Verbs | Where-Object { [string]$_ -match '^ask-(go|leave)( |$)' }) | Select-Object -First 1
    if ($act -and $askVerb) {
        $askAnswer = if ($askVerb -like 'ask-go*') { 'continue' } else { 'leave' }
        $askKeys = if ($askVerb -match '^ask-[a-z]+ (.+)$') { @($Matches[1] -split ',' | Where-Object { $_ }) } else { @($Ctx.AskSavedKeys) }
        $Ctx.AskAnswer = Complete-ChatqResetAsk $Ctx $askAnswer $askKeys -Source mac
    }
    foreach ($v in $Ctx.Verbs) {
        if (-not $v -or $v -in 'stop', 'restart', 'reload', 'refresh' -or [string]$v -match '^ask-(go|leave)( |$)') { continue }
        # the headless host's own (Start-ChatOverlayHeadlessHost), not its panel's
        if ($null -ne $Ctx.Events -and $v -in 'close', 'phone', 'crash-on', 'crash-off', 'console', 'console-key', 'console-back', 'console-ui', 'hotkey') { continue }
        # its panel's clicks (Invoke-ChatOverlayPanelVerb): no other host's
        if ([string]$v -match '^(opened|delete|card|reload-answer|auto-chip|config) ') { continue }
        # for a renderer in another process (macOS), by id and time
        $Ctx.CommandId++
        $Ctx.Commands.Add([pscustomobject]@{ id = $Ctx.CommandId; verb = $v; at = (ConvertTo-ChatOverlayMs $now) })
    }
    $cut = ConvertTo-ChatOverlayMs $now.AddMinutes(-5)
    for ($i = $Ctx.Commands.Count - 1; $i -ge 0; $i--) { if ($Ctx.Commands[$i].at -lt $cut) { $Ctx.Commands.RemoveAt($i) } }

    # what runs: the registry every pass, whether each entry's process is
    # still that session every 10 s or as soon as the set of them changes
    $entries = @()
    try { $entries = @(Read-ChatqSessionRegistry (Join-Path $Ctx.ClaudeHome 'sessions') $Ctx.Registry) }
    catch { $err = "sessions: $($_.Exception.Message)" }
    $pk = { param($e) "$($e.Pid)|$($e.ProcStart)|$($e.StartedAt)" }
    $pidSig = (@($entries | ForEach-Object { & $pk $_ } | Sort-Object) -join ',')
    if ($pidSig -ne $Ctx.PidSig -or ($now - $Ctx.AliveAt).TotalSeconds -ge 10) {
        $procs = @{}
        if (-not $script:ChatqAliveSeam) {
            foreach ($p in @(Get-Process -Name 'claude*', 'node*' -EA SilentlyContinue)) { $procs[$p.Id] = $p }
        }
        $alive = @{}
        foreach ($e in $entries) { $alive[(& $pk $e)] = Test-ChatqSessionAlive $e $procs }
        $Ctx.Alive = $alive
        $Ctx.PidSig = $pidSig
        $Ctx.AliveAt = $now
    }
    # every live entry, print mode too; $live below is the interactive ones
    $alive = @($entries | Where-Object { $_.SessionId -and $Ctx.Alive[(& $pk $_)] })
    # interactive only: a print-mode run of another kind is left out. One
    # Claude Code 2.1.283 registers as interactive, stamped sdk-*, is kept -
    # its row says run (Get-ChatOverlayWhere) - so a queued run may show
    # beside its job's row (DEFERRED.md, A claude -p that is not chatq's)
    $live = @($alive | Where-Object { -not $_.Kind -or $_.Kind -eq 'interactive' })

    # what each said last - the ones working first, then the newest
    $order = @($live | Sort-Object @{ Expression = { if ($_.Status -in 'waiting', 'busy') { 0 } else { 1 } } },
        @{ Expression = { if ($_.UpdatedAt) { [double]$_.UpdatedAt } else { 0 } }; Descending = $true })
    $open = @{}
    foreach ($e in $order) {
        if ($open[$e.SessionId]) { continue }
        $open[$e.SessionId] = $true
        # past the slice, only a chat never read yet: the rest keep what they had
        if ($sw.ElapsedMilliseconds -gt $script:ChatOverlaySliceMs -and $Ctx.Text[$e.SessionId]) { continue }
        try { Update-ChatOverlayText $Ctx $e } catch { $err = "transcript: $($_.Exception.Message)" }
    }
    # VS Code's Claude tabs with no process (Read-ChatOpenTabs), read every
    # 2 s, and what each said as for a chat open: its chat is, so its text
    # is not dropped as closed. Never joined to $live - auto-continue, the
    # unread marks, the background look and all else keyed on a chat's
    # process go on without them; they are rows alone (Get-ChatOverlayRows).
    if ($Ctx.TabsAt -isnot [datetime] -or ($now - $Ctx.TabsAt).TotalSeconds -ge 2 -or $Ctx.TabsAt -gt $now) {
        $Ctx.TabsAt = $now
        # the folder is read a second time for the windows: the files are
        # cached by text, so it costs a listing and the reads, and the
        # Rust collector's one read comes to the same lists
        try { $Ctx.Tabs = @(Read-ChatOpenTabs); $Ctx.Windows = @(Read-ChatOpenWindows) } catch { $Ctx.Tabs = @(); $Ctx.Windows = @(); $err = "open tabs: $($_.Exception.Message)" }
    }
    foreach ($tb in @($Ctx.Tabs)) {
        # a Codex, Antigravity or Copilot CLI job's watch tab has no Claude
        # transcript to look for, nor to report missing
        if ([string](Get-ChatField $tb 'Provider') -in 'codex', 'antigravity', 'copilotcli') { continue }
        if ($open[$tb.SessionId]) { continue }
        $open[$tb.SessionId] = $true
        if ($sw.ElapsedMilliseconds -gt $script:ChatOverlaySliceMs -and $Ctx.Text[$tb.SessionId]) { continue }
        try { Update-ChatOverlayText $Ctx $tb } catch { $err = "transcript: $($_.Exception.Message)" }
    }
    foreach ($k in @($Ctx.Text.Keys)) { if (-not $open[$k]) { $Ctx.Text.Remove($k) } }

    # the workflows, background agents and shells an idle chat still has at
    # work, read on from where the last pass stopped
    $bg = @{}
    try {
        $bg = Update-ChatOverlayBackground $Ctx.Background $live $alive $Ctx.Text $sw `
            -Whole:([bool]$Ctx.RecentWhole)
    }
    catch { $err = "background: $($_.Exception.Message)" }

    # the queue, read again only when a job file changed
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
    # a job waiting on you in a chat you have since gone on in yourself: no
    # longer waiting, and skipped as a reply from the phone would skip it
    $gone = @()
    try { $gone = @(Close-ChatqAnsweredJobs $Ctx $now) } catch { $err = "answered jobs: $($_.Exception.Message)" }
    if ($gone) {
        $Ctx.Jobs = @($Ctx.Jobs | Where-Object { [string]$_.Job.id -notin $gone })
        foreach ($id in $gone) { Write-ChatOverlayLog "job $id skipped: answered in the chat" }
    }
    if (($now - $Ctx.WatcherAt).TotalSeconds -ge 10) { $Ctx.Watcher = Test-ChatqWatcherAlive; $Ctx.WatcherAt = $now }
    $queued = @($Ctx.Jobs | Where-Object { $_.Job.state -eq 'queued' })
    if (-not $queued) { $Ctx.Blocks = @{} }
    elseif (($now - $Ctx.BlocksAt).TotalSeconds -ge 60) {
        # without a watcher this reads the recent transcripts' tails, so not
        # every pass
        $Ctx.Blocks = try { Get-ChatqBlocks } catch { @{} }
        if (-not $Ctx.Blocks) { $Ctx.Blocks = @{} }
        $Ctx.BlocksAt = $now
    }
    $jobs = @($Ctx.Jobs | ForEach-Object { $_.Job })
    # each queued job's send time, for its row's clock (Get-ChatqEta -SendAt)
    $sendAt = @{}
    $eta = if ($jobs) { Get-ChatqEta $jobs $Ctx.Blocks -SendAt $sendAt } else { @{} }

    # what each VS Code window's chats are doing, noted by the window's
    # extension host, so a window that goes down with no look before it
    # still leaves its cut-offs (src/host-work.ps1) - the Windows host's
    # own passes alone: the hosts come from Windows' process list
    if ($script:ChatqIsWindows -and $Ctx.WantAsk -and -not $Peek) { Update-ChatHostWorkNotes $Ctx $live $alive $bg $jobs $now }

    # usage
    $busy = [bool](@($live | Where-Object { $_.Status -in 'busy', 'waiting' }).Count -or @($jobs | Where-Object { $_.state -eq 'running' }).Count)
    # the live chats above are Claude's alone: Codex's own at work is a job
    # of chatq's running, or - seen inside - a rollout written lately
    $cxBusy = [bool]@($jobs | Where-Object { $_.state -eq 'running' -and [string](Get-ChatField $_ 'provider') -eq 'codex' }).Count
    $usage = @()
    try { $usage = @(Update-ChatOverlayUsage $Ctx $busy -WaitMs $(if ($Sync) { 15000 } else { 0 }) -Blocks $Ctx.Blocks -CodexBusy $cxBusy) }
    catch { $err = "usage: $($_.Exception.Message)" }

    # The chats open where their own claude will continue them - a
    # terminal's, or chatq's own runs: the reset ask names them and leaves
    # them be, and the crash continue does not go into them. An empty
    # entrypoint may be VS Code (Test-ChatVsCodeOwned reads it so), which
    # does not continue by itself.
    $held = @{}
    foreach ($e in $entries) {
        $sid = [string](Get-ChatField $e 'SessionId')
        if (-not $sid -or -not $Ctx.Alive[(& $pk $e)]) { continue }
        $kind = [string](Get-ChatField $e 'Kind')
        $ep = [string](Get-ChatField $e 'Entrypoint')
        if (($kind -and $kind -ne 'interactive') -or ($ep -and $ep -ne 'claude-vscode')) { $held[$sid] = $true }
    }

    # Chats the limit or a 529 cut off, a minute apart, reading only the
    # transcripts that moved since - and at once when a job came or went or
    # a chat started or stopped working: a continue that ran in under a
    # minute would otherwise bring its magenta row back until the next look.
    $cutSig = (@($live | ForEach-Object { "$($_.SessionId)=$($_.Status)" } | Sort-Object) -join ',') + "|$($Ctx.JobsSig)"
    # The look serves the magenta rows (cutOff), the reset ask and - on a
    # host that queues - the automatic mode and the crash continue alike,
    # so it runs while any is on.
    $autoWant = $Ctx.WantAuto -and (Test-ChatqAutoWanted)
    # config autoContinueCrash, on a host that queues: what a VS Code
    # restart cut off, continued by itself - by the host's
    # own pass, so while it is on no -Peek pass takes the look: one would
    # leave those chats to be asked about, then continued a look later
    $crashOn = $Ctx.WantAuto -and [bool]$Ctx.Config.autoContinueCrash
    $crashWant = $crashOn -and -not $Peek
    $lookOn = [bool]($Ctx.Config.cutOff -or $askAny -or $autoWant -or $crashOn)
    $due = Test-ChatOverlayLookDue $Ctx $cutSig $lookOn $now -Hold:($Peek -and $crashOn)
    if ($due -eq 'off') { $Ctx.CutScan = @(); $Ctx.RestartScan = @() }
    elseif ($due -eq 'look') {
        $t0 = $sw.ElapsedMilliseconds
        # a chat at work is not cut off, and its transcript moves all the time
        $working = @($live | Where-Object { $_.Status -in 'busy', 'waiting' } | ForEach-Object { [string]$_.SessionId })
        # a week back, for a weekly limit that is still ahead
        try { $Ctx.CutScan = @(Get-ChatqCutOffChats @() -Hours 168 -Cache $Ctx.CutCache -Skip $working) }
        catch { $err = "cut off: $($_.Exception.Message)" }
        # another process - the console's, a shell's - may have answered since
        $Ctx.AskState = Read-ChatqAskState
        # the chats a window's restart cut off, from the notes its looks left
        # (src/host-work.ps1): for the ask and the magenta rows. A reload
        # changes the chats' states, so this look runs at once after one.
        # Only a host's own pass keeps the notes in step (-Prune);
        # cyberdeck -Print keeps none (-Once).
        if ($askAny -or $Ctx.Config.cutOff -or $crashWant) {
            $pending = @{}
            try {
                $Ctx.RestartScan = @(Get-ChatRestartCutOffs -Live $alive -Asked $Ctx.AskState -Jobs $jobs -Cache $Ctx.RestartCache `
                        -Pending $pending -Prune:($Ctx.WantAsk -and -not $Peek) -Once:(-not $Ctx.WantAsk) -Now $now)
            }
            catch { $err = "restart: $($_.Exception.Message)" }
            # a window whose chats wait for VS Code's log to say why it went -
            # its host's exit not in it yet, or a renderer's line under 15 s
            # old: looked at again in 2 s. CutAt stays this look's time: the
            # automatic mode takes it for a list just read.
            if ($pending.Count) { $Ctx.CutAgain = $now.AddSeconds(2) }
            # those continued by themselves are no row and no ask: their
            # jobs show from the next pass, which reads the queue again
            if ($crashWant) {
                $sent = @(Invoke-ChatqCrashContinue $Ctx $Ctx.RestartScan $jobs -Held $held)
                if ($sent.Count) { $Ctx.RestartScan = @($Ctx.RestartScan | Where-Object { (Get-ChatqCutKey $_) -notin $sent }) }
            }
        }
        else { $Ctx.RestartScan = @() }
        $took = $sw.ElapsedMilliseconds - $t0
        if ($took -gt 250) { Write-ChatOverlayLog "the cut-off scan took $took ms" }
    }
    # A magenta row stays while its reset is under 12 hours behind - or still
    # ahead - or the cut-off itself is under 12 hours old: a chat asked about
    # overnight keeps its row in the morning. One a restart cut off stays
    # while its note does: until it is answered, moves on, or is 12 hours old.
    $Ctx.CutOff = @(if ($Ctx.Config.cutOff) {
            $Ctx.CutScan | Where-Object { $_ -and (($_.ResetsAt -and $_.ResetsAt -gt $now.AddHours(-12)) -or ($_.At -and $_.At -gt $now.AddHours(-12))) }
            $Ctx.RestartScan | Where-Object { $_ -and $_.At -and $_.At -gt $now.AddHours(-12) }
        })

    # Auto-continue's automatic mode (src/auto-continue.ps1): each cut-off's
    # state for its row, and - the hosts' own passes, not -Print or a -Peek -
    # the scan that queues, over the look's last 13 hours (it takes nothing
    # over 12 h old), with the list just read. Before the reset ask, which
    # then finds the chats it queued for taken, and before the live alerts,
    # so one about a chat the limit cut off finds its continue queued.
    try {
        $scanRows = @($Ctx.CutScan | Where-Object { $_ -and $_.At -and $_.At -gt $now.AddHours(-13) })
        if (Update-ChatOverlayAuto $Ctx $alive $now $eta -Scan:($autoWant -and -not $Peek) -Rows $scanRows) {
            $jobs = @($Ctx.Jobs | ForEach-Object { $_.Job })
            $queued = @($Ctx.Jobs | Where-Object { $_.Job.state -eq 'queued' })
            $sendAt = @{}
            $eta = Get-ChatqEta $jobs $Ctx.Blocks -SendAt $sendAt
            Update-ChatOverlayAutoStates $Ctx $alive $now $eta
        }
    }
    catch { $err = "auto-continue: $($_.Exception.Message)" }

    # The reset ask: the chats the limit cut off that can go on now it is
    # over. Not about a chat whose own claude is still open to continue it
    # ($held, above).
    $Ctx.Ask = $null
    if ($askAny) {
        if ($null -eq $Ctx.AskState) { $Ctx.AskState = Read-ChatqAskState }
        # at the limit again, with its reset ahead: nothing could go yet
        $limited = $false
        $nowMs = ConvertTo-ChatOverlayMs $now
        foreach ($u in @($usage)) {
            if (-not $u -or [string]$u.provider -ne 'Claude') { continue }
            foreach ($w in @($u.windows)) {
                if ($w -and $w.label -in '5h', 'week' -and $w.limited -and $w.resetsAt -and [int64]$w.resetsAt -gt $nowMs) { $limited = $true }
            }
        }
        try {
            $Ctx.Ask = Get-ChatqResetAsk -CutOff (@($Ctx.CutScan) + @($Ctx.RestartScan)) -Held $held -Asked $Ctx.AskState -Jobs $jobs -Limited $limited -Now $now `
                -RestartOnly:(-not $askOn)
        }
        catch { $err = "reset ask: $($_.Exception.Message)" }
    }
    if ($act -and $Ctx.Ask) {
        # announced once per cut-off, across restarts too (the .shown markers)
        if ($null -eq $Ctx.AskShown) { $Ctx.AskShown = Read-ChatqAskShown }
        $new = @($Ctx.Ask.Keys | Where-Object { -not $Ctx.AskShown[$_] })
        if ($new.Count) {
            $Ctx.AskNews = [pscustomobject]@{ Ask = $Ctx.Ask; Keys = $new }
            Add-ChatqAskShown -Keys $new
            foreach ($k in $new) { $Ctx.AskShown[$k] = $true }
            $n = [int]$Ctx.Ask.Count
            $ids = (@($Ctx.Ask.Items | ForEach-Object { $s = [string]$_.Id; $s.Substring(0, [Math]::Min(8, $s.Length)) }) -join ' ')
            $rn = [int]$Ctx.Ask.Restart
            $after = if ($rn -le 0) { "the $(Format-ChatOverlayAskAt $Ctx.Ask.ResetsAt $now) reset" } elseif ($rn -ge $n) { 'a VS Code restart' }
            else { "the $(Format-ChatOverlayAskAt $Ctx.Ask.ResetsAt $now) reset and a VS Code restart" }
            Write-ChatOverlayLog "ask: $n cut-off chat$(if ($n -ne 1) { 's' }) can continue after $after - $ids" -Always
            if ($Ctx.WantPhone) {
                if (-not $Ctx.AskPhone) { $Ctx.AskPhone = @{} }
                foreach ($k in $new) { $Ctx.AskPhone[$k] = $true }
            }
        }
    }
    # config overlay.askAutoSeconds: the ask continued by itself at its
    # deadline, which the snapshot carries for the native HUD's timer; a
    # -Peek pass carries it too, and acts on nothing
    $askDue = $null
    if ($Ctx.WantAsk) {
        $askDue = Update-ChatOverlayAskTimer $Ctx $now
        if ($askDue -and $act -and $now -ge $askDue) {
            Write-ChatOverlayLog "ask: no answer in $($Ctx.Config.askAutoSeconds) s - continuing them (overlay.askAutoSeconds)" -Always
            $Ctx.AskAnswer = Complete-ChatqResetAsk $Ctx continue @($Ctx.Ask.Keys) -Source timer
            $Ctx.AskDue = $null
            $askDue = $null
        }
    }
    # Windows only: off it, no chip opens a chat to clear a dot, and no
    # window in front is read to spare one, so every chat that finished a
    # turn would carry it for good
    if ($Ctx.WantUnread) { Update-ChatOverlayUnread $Ctx $live @($Ctx.Tabs) }
    if ($Ctx.WantPhone) { try { Update-ChatqLiveAlerts $Ctx $live -Background $bg } catch { } }
    # The reset ask on the phone: one alert for the cut-offs announced here,
    # once you are away. One answered or gone meanwhile drops out; sent or
    # refused, they are done with.
    $ap = $Ctx.AskPhone
    if ($Ctx.WantPhone -and $ap -and $ap.Count) {
        $still = @{}
        if ($Ctx.Ask) { foreach ($k in @($Ctx.Ask.Keys)) { $still[$k] = $true } }
        foreach ($k in @($ap.Keys)) { if (-not $still[$k]) { $ap.Remove($k) } }
        if ($ap.Count) {
            $said = Send-ChatqResetAskAlert $Ctx $Ctx.Ask @($ap.Keys) -Now $now
            if ($said -ne 'wait') { $ap.Clear() }
        }
    }
    # usage heads-ups from the figures above, and quiet hours' summary (src/phone-extras.ps1)
    if ($Ctx.WantPhone) { try { Update-ChatqPhoneExtras $Ctx $usage $jobs $now } catch { } }
    $rows = @(Get-ChatOverlayRows -Sessions $live -Texts $Ctx.Text -Jobs $Ctx.Jobs -Eta $eta -Now $now -CutOff $Ctx.CutOff -Unread $Ctx.Unread `
            -Auto $Ctx.AutoStates -Background $bg -Tabs @($Ctx.Tabs) -SendAt $sendAt)
    # the newest chats not open, less any with a row of its own already -
    # not for the macOS panel, which draws none (Start-ChatOverlayMacHost);
    # cyberdeck -Print lists them there too, from a context of its own
    if (-not $Ctx.WantRecent) { $Ctx.Recent = @(); $Ctx.RecentMore = @() }
    else {
        try { Update-ChatOverlayRecent $Ctx (@($live | ForEach-Object { [string]$_.SessionId }) + @($rows | ForEach-Object { [string]$_.sessionId })) $now }
        catch { $err = "recent: $($_.Exception.Message)" }
    }
    foreach ($i in @($Ctx.Recent) + @($Ctx.RecentMore)) { if ($i -and $i.since) { $i.stateText = Get-ChatAge ([DateTimeOffset]::FromUnixTimeMilliseconds([int64]$i.since).LocalDateTime) } }
    $chats = @($rows | Where-Object { $_.kind -eq 'session' } | ForEach-Object { $_.chat })
    $counts = [pscustomobject]@{
        waiting = @($chats | Where-Object { $_ -eq 'waiting' }).Count; busy = @($chats | Where-Object { $_ -eq 'busy' }).Count
        idle = @($chats | Where-Object { $_ -eq 'idle' }).Count
        running = @($jobs | Where-Object { $_.state -eq 'running' }).Count; queued = $queued.Count
        needsInput = @($jobs | Where-Object { $_.state -eq 'needs-input' }).Count
        cutOff = @($rows | Where-Object { $_.status -eq 'cutoff' }).Count
        unread = @($rows | Where-Object { $_.unread }).Count
        # of the cut off, how many auto-continue has a continue waiting for
        auto = @($rows | Where-Object { $_.status -eq 'cutoff' -and (Get-ChatField $_ 'auto') -and $_.auto.state -in 'armed', 'due' }).Count
    }
    $next = $null
    foreach ($j in $jobs) { if ($j.state -eq 'queued' -and $eta[$j.id]) { $next = [string]$eta[$j.id]; break } }
    $watch = if ($Ctx.Watcher) { 'running' } elseif ($queued) { 'stopped' } else { 'none' }
    $usageText = (@($usage | ForEach-Object {
                $u = $_
                "$($u.provider) " + ((@($u.windows) | ForEach-Object { "$($_.label) $($_.percent)%" }) -join " $($script:ChatqDot) ")
            }) -join "  $($script:ChatqDot)  ")
    if ($err) { Write-ChatOverlayLog $err }
    $short = Get-ChatOverlayRefreshNote $Ctx.Refresh $Ctx.Live $now
    foreach ($u in $usage) {
        $u.status = switch ($u.provider) {
            'Claude' { Get-ChatOverlayUsageStatus $u ([bool]$Ctx.Fetch) $short $(if ($Ctx.HoldKind) { $Ctx.HoldUntil } else { $null }) $now }
            'Copilot' { Get-ChatOverlayUsageStatus $u ([bool]$Ctx.CopilotFetch) $null $null $now }
            'Codex' { Get-ChatOverlayUsageStatus $u ([bool]$Ctx.CodexFetch) $null $(if ($Ctx.CodexWhy) { $Ctx.CodexHoldUntil } else { $null }) $now }
            'Antigravity' { Get-ChatOverlayUsageStatus $u ([bool]$Ctx.AgyFetch) $null $(if ($Ctx.AgyWhy) { $Ctx.AgyHoldUntil } else { $null }) $now }
            default { Get-ChatOverlayUsageStatus $u $false $null $null $now }
        }
    }
    # a reload a window asks about: its notice slides away in seconds, so the
    # overlay says it too, until it is answered there or here - or for 30 s,
    # the notice still in VS Code's notification centre after that
    if ($Ctx.ReloadAnswered -isnot [hashtable]) { $Ctx.ReloadAnswered = @{} }
    if ($Ctx.ReloadSeen -isnot [hashtable]) { $Ctx.ReloadSeen = @{} }
    if ($Ctx.ReloadsAt -isnot [datetime] -or ($now - $Ctx.ReloadsAt).TotalSeconds -ge 2 -or $Ctx.ReloadsAt -gt $now) {
        $Ctx.ReloadsAt = $now
        try { $Ctx.Reloads = @(Read-ChatReloadPending) } catch { $Ctx.Reloads = @(); Write-ChatOverlayLog "reload-pending: $($_.Exception.Message)" }
    }
    foreach ($k in @($Ctx.ReloadAnswered.Keys)) { if (($now - $Ctx.ReloadAnswered[$k]).TotalSeconds -ge 30) { $Ctx.ReloadAnswered.Remove($k) } }
    # an ask the window no longer has is forgotten, so its seen time goes too
    $asked = @($Ctx.Reloads | Where-Object { $_ } | ForEach-Object { "$($_.pid):$($_.id)" })
    foreach ($k in @($Ctx.ReloadSeen.Keys)) { if ($k -notin $asked) { $Ctx.ReloadSeen.Remove($k) } }
    foreach ($k in $asked) { if (-not $Ctx.ReloadSeen.ContainsKey($k) -or $Ctx.ReloadSeen[$k] -gt $now) { $Ctx.ReloadSeen[$k] = $now } }
    $reloads = @($Ctx.Reloads | Where-Object { $_ -and -not $Ctx.ReloadAnswered.ContainsKey("$($_.pid):$($_.id)") -and
            ($now - $Ctx.ReloadSeen["$($_.pid):$($_.id)"]).TotalSeconds -lt 30 })
    # Windows' memory running short: a note here, news for the host's tray -
    # the hosts' passes alone, so -Print compiles no type for it
    # - and a program growing fast, looked at first: memory's top programs
    # read the listing it takes
    $memory = $null
    $leaks = @()
    if ($Ctx.WantAsk) {
        try { $leaks = @(Update-ChatOverlayLeaks $Ctx $now -Act:(-not $Peek)) }
        catch { Write-ChatOverlayLog "leak: $($_.Exception.Message)" }
        try { $memory = Update-ChatOverlayMemory $Ctx $now -Act:(-not $Peek) }
        catch { Write-ChatOverlayLog "memory: $($_.Exception.Message)" }
    }
    $header = [pscustomobject]@{
        usage = @($usage); usageText = $usageText; usageWhy = $(if ($Ctx.Config.liveUsage) { $Ctx.LiveWhy } else { $null })
        reload = @($reloads | ForEach-Object {
                [pscustomobject]@{ pid = [int]$_.pid; window = [string]$_.window; id = [string]$_.id; state = [string]$_.state
                    say = [string]$_.say; text = [string]$_.text; count = [int]$_.count
                    seenAt = (ConvertTo-ChatOverlayMs $Ctx.ReloadSeen["$($_.pid):$($_.id)"]) }
            })
        # a wait the endpoint named, so a restart keeps to it (Restore-ChatOverlayUsage)
        liveHold = $(if ($Ctx.HoldKind -eq 'server' -and $Ctx.HoldUntil -gt $now) { ConvertTo-ChatOverlayMs $Ctx.HoldUntil } else { $null })
        next = $next; watcher = $watch; error = $err; notes = @(); memory = $memory; leaks = @($leaks)
        # the last look's percent while above 85, whether memory is low (memoryWarn)
        # or not, and at any level while a leak is active: the panel's status box
        memoryPct = $(if ($Ctx.WantAsk) { Get-ChatOverlayMemoryPct $Ctx.MemPct @($leaks).Count } else { $null })
        # the reset ask for a renderer to draw: its banner, tray items, menu
        ask = $(if ($Ctx.Ask) {
                [pscustomobject]@{
                    count = [int]$Ctx.Ask.Count; resetsAt = (ConvertTo-ChatOverlayMs $Ctx.Ask.ResetsAt); keys = @($Ctx.Ask.Keys)
                    # of them, how many a VS Code window's restart cut off,
                    # and what it was when all of them say so: oom or crash
                    restart = [int]$Ctx.Ask.Restart; cause = [string]$Ctx.Ask.Cause
                    titles = @($Ctx.Ask.Items | Select-Object -First 5 | ForEach-Object { Format-ChatTitle ([string]$_.Title) 60 })
                    left = @($Ctx.Ask.Left | ForEach-Object { "$(Format-ChatTitle ([string]$_.Title) 60) - open in a terminal; its own claude continues it" })
                }
            }
            else { $null })
        # the switch, on / ask / off, for the Mac menu's check; autoOn as a
        # yes or no beside it
        autoContinue = [string]$Ctx.Config.autoContinue; autoOn = ($Ctx.Config.autoContinue -eq 'on')
    }
    # the epoch ms the ask is continued by itself (Update-ChatOverlayAskTimer)
    if ($askDue -and $header.ask) { $header.ask | Add-Member -NotePropertyName deadline -NotePropertyValue ([int64](ConvertTo-ChatOverlayMs $askDue)) }
    # and the N the watcher runs with where it is more than one: how a Continue's chats go
    if ($header.ask) { $sl = Get-ChatqSlots; if ($sl -gt 1) { $header.ask | Add-Member -NotePropertyName slots -NotePropertyValue $sl } }
    # the live chats whose status word this version does not know, for the
    # note below; no field where there is none
    $odd = @($alive | Where-Object { Get-ChatField $_ 'StatusWord' } | ForEach-Object { [pscustomobject]@{ word = $_.StatusWord; version = $_.Version } })
    if ($odd.Count) { $header | Add-Member -NotePropertyName unknownState -NotePropertyValue $odd }
    $header.notes = @(Get-ChatOverlayNotes $header)
    # recent beside rows, not in them: the macOS panel and any older reader
    # draw rows alone, and pass it by. recentMore - the Windows panel's
    # stretch past them (RecentPool) - only that panel draws.
    $snap = [pscustomobject]@{
        schema = 1; version = $script:ChatVersion; pid = $PID; at = 0
        header = $header; counts = $counts; config = $Ctx.Config; commands = @($Ctx.Commands); rows = @($rows)
        recent = @($Ctx.Recent); recentMore = @($Ctx.RecentMore)
    }
    # A panel in a process of its own (Start-ChatOverlayHeadlessHost): what
    # the WPF host reads off this process - a usage ask out, for its spin -
    # and the host's news until the panel has seen it (Add-ChatOverlayEvent);
    # a close by hand under way, which it hides for; and what an open's
    # child takes (Start-ChatShowFreshProcess (removed at C5), native/overlay/src/open.rs):
    # the script, Claude's home, and VS Code's tabs by chat for an open by
    # its window's name. No other reader's snapshot changes.
    if ($null -ne $Ctx.Events) {
        $tabs = @(@($Ctx.Tabs) | Where-Object { $_ } | ForEach-Object { [pscustomobject]@{ sessionId = [string](Get-ChatField $_ 'SessionId'); window = [string](Get-ChatField $_ 'Window') } })
        # every folder a window has open, chat or no chat (Read-ChatOpenWindows)
        $windows = @(@($Ctx.Windows) | Where-Object { $_ } | ForEach-Object { [pscustomobject]@{ window = [string](Get-ChatField $_ 'Window'); cwd = [string](Get-ChatField $_ 'Cwd') } })
        $snap | Add-Member -NotePropertyName ui -NotePropertyValue ([pscustomobject]@{
                spin = [bool]($Ctx.Fetch -or $Ctx.CopilotFetch -or $Ctx.CodexFetch -or $Ctx.AgyFetch); console = [bool]$Ctx.PanelConsole; closing = [bool]$Ctx.PanelClosing
                script = [string]$script:ChatqScriptPath; claudeHome = $(if ($Ctx.ClaudeHome) { [string]$Ctx.ClaudeHome } else { [string]$script:ChatClaudeHome }); tabs = $tabs; windows = $windows
            })
        $snap | Add-Member -NotePropertyName events -NotePropertyValue @($Ctx.Events)
    }
    $body = ConvertTo-Json $snap -Depth 6 -Compress
    $Ctx.ViewSig = $body
    $snap.at = ConvertTo-ChatOverlayMs (Get-Date)
    # against what was saved, not what was last seen: a -Peek pass - the
    # refresh button's - sees a change first, and the file kept the old one
    # for up to 10 s
    if (-not $Peek -and ($body -ne $Ctx.SavedSig -or ($now - $Ctx.SavedAt).TotalSeconds -ge 10)) {
        try {
            Save-ChatqText $script:ChatOverlayPath (ConvertTo-Json $snap -Depth 6 -Compress); $Ctx.SavedAt = $now; $Ctx.SavedSig = $body
            # what the macOS menu shows, and so what its answer is about
            $Ctx.AskSavedKeys = @(if ($header.ask) { $header.ask.keys })
        }
        catch { Write-ChatOverlayLog "overlay.json: $($_.Exception.Message)" }
    }
    return $snap
}

function Test-ChatOverlayLookDue {
    <#
    The cut-off look's cadence (Invoke-ChatOverlayCycle; the Rust host's
    holds to it, native/overlay/collect/src/host/look.rs): -CutSig, the
    live chats' states and the queue's JobsSig, other than the last pass's
    makes the look due at once (CutAt to MinValue); else it is due a minute
    after the last, or at CutAgain. -On: anything the look serves is on;
    -Hold: a -Peek pass while the crash continue is on, which takes no
    look. Returns off - nothing it serves is on, the scans to be emptied -
    look, CutAt now and CutAgain cleared, or wait. Pure but for $Ctx.
    #>
    param($Ctx, [string]$CutSig, [bool]$On, [datetime]$Now, [switch]$Hold)
    if ($CutSig -ne $Ctx.CutSig) { $Ctx.CutSig = $CutSig; $Ctx.CutAt = [datetime]::MinValue }
    if (-not $On) { return 'off' }
    if ((($Now - $Ctx.CutAt).TotalSeconds -ge 60 -or ($Ctx.CutAgain -and $Now -ge $Ctx.CutAgain)) -and -not $Hold) {
        $Ctx.CutAt = $Now
        $Ctx.CutAgain = $null
        return 'look'
    }
    return 'wait'
}

function Update-ChatOverlayAskTimer {
    <#
    config overlay.askAutoSeconds, 0 (the default) for never: the reset ask
    left unanswered that many seconds is continued by itself. Its deadline
    counts from when this host first had the ask as it is now, so a chat
    joining it starts the wait again, and so does an overlay started
    again. Only an ask of the limit's chats alone: a restart's is asked
    about only where it is not to be continued by itself
    (autoContinueCrash off), so an ask with one in it has no deadline. Returns the deadline, $null for none;
    $Ctx.AskDue keeps it between passes. Pure but for $Ctx.
    #>
    param($Ctx, [datetime]$Now)
    $ask = $Ctx.Ask
    $secs = [int](Get-ChatField $Ctx.Config 'askAutoSeconds')
    if (-not $ask -or $secs -le 0 -or [int](Get-ChatField $ask 'Restart') -gt 0) { $Ctx.AskDue = $null; return $null }
    $sig = @($ask.Keys) -join ','
    if (-not $Ctx.AskDue -or $Ctx.AskDue.Sig -cne $sig) { $Ctx.AskDue = @{ Sig = $sig; At = $Now.AddSeconds($secs) } }
    return $Ctx.AskDue.At
}

# Deferred: DEFERRED.md "A VS Code notification for the reset ask"
function Complete-ChatqResetAsk {
    <#
    Your answer to the reset ask - from the panel's chip or tray, the
    console, or the macOS menu (-Source), or its timer's continue
    (Update-ChatOverlayAskTimer) - carried out. UI-free; never
    throws. -Keys: the cut-offs you were shown; only those still in
    $Ctx.Ask are acted on, and none left is Stale - the answer is about a
    prompt that has changed, so nothing is done. continue: a continue queued
    for each (Invoke-ChatqContinueChats), the watcher asked once; marked
    answered only once it has a job, so one that failed is asked about
    again. leave: all of them marked, nothing queued - a chat the limit
    cut off keeps its magenta row; one a VS Code restart cut off is not
    offered again, and its row goes (Get-ChatRestartCutOffs). A restart's
    chats continued get Get-ChatqRestartPrompt's prompt, and their marker
    says why: restart (Get-ChatqAskExtra). Returns @{ Text; Queued; Fails; Request; Stale }; Text, the
    console's own wording, is left in $Ctx.AskSaid for the host to show.
    #>
    param($Ctx, [ValidateSet('continue', 'leave')][string]$Answer, [string[]]$Keys, [string]$Source = 'overlay')
    $res = [pscustomobject]@{ Text = $null; Queued = @(); Fails = @(); Request = $null; Stale = $false }
    try {
        $ask = $Ctx.Ask
        $want = @{}
        foreach ($k in @($Keys)) { if ($k) { $want[[string]$k] = $true } }
        $items = [System.Collections.Generic.List[object]]::new()
        $itemKeys = [System.Collections.Generic.List[string]]::new()
        if ($ask) {
            $ai = @($ask.Items)
            $ak = @($ask.Keys)
            for ($i = 0; $i -lt $ai.Count -and $i -lt $ak.Count; $i++) {
                if ($ak[$i] -and $want[[string]$ak[$i]]) { $items.Add($ai[$i]); $itemKeys.Add([string]$ak[$i]) }
            }
        }
        if (-not $items.Count) { $res.Stale = $true; return $res }
        # first: a second click finds nothing to answer
        $Ctx.Ask = $null
        $saved = @()
        if ($Answer -eq 'continue') {
            $r = Invoke-ChatqContinueChats -Items $items.ToArray()
            $res.Queued = @($r.Queued)
            $res.Fails = @($r.Fails)
            if ($res.Queued.Count) { $res.Request = Request-ChatqWatcher -Wake poke }
            # the jobs each chat now has: the ones just made, and for one
            # that had one already, those waiting or running
            $seqOf = @{}
            foreach ($j in $res.Queued) { if ($j.sessionId) { $seqOf[[string]$j.sessionId] = @([int]$j.seq) } }
            $had = @($r.Had)
            $older = @($had | Where-Object { -not $seqOf.ContainsKey([string]$_) })
            if ($older.Count) {
                foreach ($j in @(Get-ChatqJobs)) {
                    $sid = [string]$j.sessionId
                    if ($sid -and $j.state -in 'queued', 'running' -and $sid -in $older) { $seqOf[$sid] = @($seqOf[$sid] | Where-Object { $null -ne $_ }) + [int]$j.seq }
                }
            }
            $done = [System.Collections.Generic.List[string]]::new()
            $seqs = @{}
            for ($i = 0; $i -lt $items.Count; $i++) {
                $sid = [string](Get-ChatField $items[$i] 'Id')
                if ($sid -and $seqOf[$sid]) { $done.Add($itemKeys[$i]); $seqs[$itemKeys[$i]] = @($seqOf[$sid]) }
            }
            if ($done.Count) { $saved = @(Save-ChatqAskAnswer -Keys $done.ToArray() -Answer continue -Source $Source -Seqs $seqs -Extra (Get-ChatqAskExtra $items.ToArray() $itemKeys.ToArray())) }
            $n = $res.Queued.Count
            $fails = @($res.Fails)
            if ($n -or $had.Count) {
                $say = Format-ChatqContinueSay $n $had.Count -Restart:(@($items | Where-Object { [string](Get-ChatField $_ 'Why') -ne 'restart' }).Count -eq 0)
                if ($fails.Count) { $say += "; $($fails -join '; ')" }
            }
            else { $say = "could not continue: $($fails -join '; ')" }
            $res.Text = $say
            $nums = (@($res.Queued | ForEach-Object { "#$($_.seq)" }) -join ' ')
            Write-ChatOverlayLog "ask: continued $n$(if ($nums) { " - $nums" })$(if ($had.Count) { "; $($had.Count) had one already" })$(if ($fails.Count) { "; failed: $($fails -join '; ')" })" -Always
        }
        else {
            $saved = @(Save-ChatqAskAnswer -Keys $itemKeys.ToArray() -Answer leave -Source $Source -Extra (Get-ChatqAskExtra $items.ToArray() $itemKeys.ToArray()))
            Write-ChatOverlayLog "ask: left $($items.Count) as they are" -Always
        }
        # in memory too: the next pass reads the folder again only at its
        # next look
        if ($null -eq $Ctx.AskState) { $Ctx.AskState = @{} }
        foreach ($k in $saved) { $Ctx.AskState[$k] = $true }
        if ($saved.Count -lt $(if ($Answer -eq 'leave') { $itemKeys.Count } else { $done.Count })) {
            Write-ChatOverlayLog "ask: $(if ($Answer -eq 'leave') { $itemKeys.Count } else { $done.Count }) to mark answered, $($saved.Count) marked - data/auto" -Always
        }
        # a fresh look at the queue and the cut-offs on the next pass
        $Ctx.CutAt = [datetime]::MinValue
        $Ctx.JobsSig = $null
        $Ctx.AskSaid = $res.Text
    }
    catch {
        Write-ChatOverlayLog "ask: $($_.Exception.Message)" -Always
    }
    return $res
}

# Deferred: DEFERRED.md "Continue the chats a reload stopped"
function Invoke-ChatqCrashContinue {
    <#
    config autoContinueCrash, on unless turned off
    (Get-ChatqAutoContinueCrash): each chat a VS Code restart cut off -
    every Get-ChatRestartCutOffs row, whatever took the window: a reload, a
    window closed, a crash, out of memory - continued there and then, as the
    reset ask's Continue would continue it (Invoke-ChatqContinueChats), and
    marked answered with source crash. No limit on how many, how old or how
    often: what the ask would offer is continued. Left are a chat with a job
    waiting or running, one answered, one set to never, and one open where
    its own claude continues it (-Held, the reset ask's: a terminal's),
    which the ask names and leaves be - a continue queued into it would be a
    second writer.
    The hosts' own passes alone (Invoke-ChatOverlayCycle). Returns the keys
    continued, which are no row and no ask; one that failed stays both.
    Never throws.
    #>
    param($Ctx, [object[]]$Rows, [object[]]$Jobs, [hashtable]$Held)
    $out = [System.Collections.Generic.List[string]]::new()
    try {
        $busy = @{}
        foreach ($j in @($Jobs)) { if ($j -and $j.state -in 'queued', 'running' -and $j.sessionId) { $busy[[string]$j.sessionId] = $true } }
        $items = [System.Collections.Generic.List[object]]::new()
        $keys = [System.Collections.Generic.List[string]]::new()
        $cfg = $null
        foreach ($r in @($Rows)) {
            if (-not $r -or [string](Get-ChatField $r 'Why') -ne 'restart') { continue }
            $sid = [string](Get-ChatField $r 'Id')
            $key = Get-ChatqCutKey $r
            if (-not $sid -or -not $key -or $busy[$sid] -or ($Ctx.AskState -and $Ctx.AskState[$key]) -or ($Held -and $Held[$sid])) { continue }
            if (-not $cfg) { $cfg = Get-ChatqAutoConfig }
            if ($cfg.Chats[$sid] -and $cfg.Chats[$sid].auto -eq 'never') { continue }
            $items.Add($r); $keys.Add($key)
        }
        if (-not $items.Count) { return @() }
        $res = Invoke-ChatqContinueChats -Items $items.ToArray()
        $seqs = @{}
        for ($i = 0; $i -lt $items.Count; $i++) {
            $sid = [string](Get-ChatField $items[$i] 'Id')
            $j = @($res.Queued | Where-Object { [string]$_.sessionId -eq $sid }) | Select-Object -First 1
            if ($j) { $out.Add($keys[$i]); $seqs[$keys[$i]] = @([int]$j.seq) }
        }
        if ($out.Count) {
            try { $null = Request-ChatqWatcher -Wake poke } catch { Write-ChatOverlayLog "crash: the watcher: $($_.Exception.Message)" }
            $saved = @(Save-ChatqAskAnswer -Keys $out.ToArray() -Answer continue -Source crash -Seqs $seqs -Extra (Get-ChatqAskExtra $items.ToArray() $keys.ToArray()))
            if ($null -eq $Ctx.AskState) { $Ctx.AskState = @{} }
            foreach ($k in $saved) { $Ctx.AskState[$k] = $true }
            # the queue read again on the next pass
            $Ctx.JobsSig = $null
            Write-ChatOverlayLog "crash: continued $($out.Count) - $(@($res.Queued | ForEach-Object { "#$($_.seq)" }) -join ' ')" -Always
        }
        if (@($res.Fails).Count) { Write-ChatOverlayLog "crash: could not continue: $(@($res.Fails) -join '; ')" }
    }
    catch { Write-ChatOverlayLog "crash: $($_.Exception.Message)" -Always }
    return $out.ToArray()
}

function Send-ChatOverlayCommand {
    # a line for the running overlay to act on: "<utc time> <verb>"
    param([string]$Verb)
    New-ChatqDir $script:ChatqData
    [System.IO.File]::AppendAllText($script:ChatOverlayCmdPath, "$(Get-ChatqStamp) $Verb`n", (New-Object System.Text.UTF8Encoding $false))
}

function Receive-ChatOverlayCommands {
    # What shells asked for since the last pass. The file is renamed away
    # first, which is atomic, so a line appended meanwhile starts a new file
    # instead of being lost. Lines older than 5 minutes are dropped: left
    # over from a time the overlay was not running to hear them. One that
    # cannot be taken - held open, or its folder's rights - is left, tried
    # again each pass and said once, and no wait between passes wakes for
    # it meanwhile (Test-ChatOverlayCmdWaiting): it would wake at once, each
    # time, until it went.
    $p = $script:ChatOverlayCmdPath
    if (-not (Test-Path -LiteralPath $p)) { $script:ChatOverlayCmdStuck = $false; return @() }
    $take = "$p.$PID"
    try {
        if (Test-Path -LiteralPath $take) { Remove-Item -LiteralPath $take -Force }
        [System.IO.File]::Move($p, $take)
    }
    catch {
        if (-not $script:ChatOverlayCmdStuck) { Write-ChatOverlayLog "overlay-cmd cannot be taken - tried again each pass: $($_.Exception.Message)" }
        $script:ChatOverlayCmdStuck = $true
        return @()
    }
    $script:ChatOverlayCmdStuck = $false
    $lines = try { [System.IO.File]::ReadAllLines($take) } catch { @() }
    Remove-Item -LiteralPath $take -Force -EA SilentlyContinue
    $cut = (Get-Date).ToUniversalTime().AddMinutes(-5)
    # a verb's words, when it has any, as Test-ChatOverlayVerbArg allows
    # them, one space apart; a line whose words do not fit is dropped whole
    return @(foreach ($l in @($lines)) {
            if ($l -notmatch '^(\S+)\s+([a-z-]+)(?:\s+(\S.*?))?\s*$') { continue }
            $verb = $Matches[2]
            $arg = $Matches[3]
            $at = ConvertTo-ChatqDate $Matches[1]
            if (-not $at -or $at.ToUniversalTime() -lt $cut) { continue }
            if ($arg) {
                $arg = @($arg -split '\s+') -join ' '
                if (-not (Test-ChatOverlayVerbArg $verb $arg)) { continue }
                "$verb $arg"
            }
            else { $verb }
        })
}

function Test-ChatOverlayCmdWaiting {
    # a verb in overlay-cmd for the next pass to take, as the waits between
    # passes look for one - not a file the last pass could not take
    # (Receive-ChatOverlayCommands)
    return (-not $script:ChatOverlayCmdStuck -and [System.IO.File]::Exists($script:ChatOverlayCmdPath))
}

function Test-ChatOverlayVerbArg {
    <#
    Whether a verb takes these words (Receive-ChatOverlayCommands). ask-go
    and ask-leave may name the cut-offs they answer - the macOS menu's
    keys, as it drew them: "ask-go k1,k2". The headless host's panel names
    what its click was on (Invoke-ChatOverlayPanelVerb): "opened <key>
    <exit> [front|behind|none|looking]" or "opened <key> behind|late|nostart",
    "delete <key>", "card <key> [<more>]" (the pages of earlier talk the card is scrolled back to: 1 to 3 digits, which only the Rust host reads), "skin <id>" (a pack's id, written by
    chatq-overlay --skin-import for the panel), "reload-answer <pid>:<id> reload|later",
    "auto-chip <key> dont|continue", and a setting of its box, "config
    opacity|maxRows|theme|recent|hudSize|characterSize|animations|panelLines <value>" - a key as a row's (s:<id>,
    c:<id>, j:<id>, recent:<id>). No other verb takes any. Pure.
    #>
    param([string]$Verb, [string]$Arg)
    $key = '[0-9A-Za-z_.:-]{1,400}'
    switch -CaseSensitive ($Verb) {
        { $_ -cin 'ask-go', 'ask-leave' } { return ($Arg -cmatch '^[0-9A-Za-z_,-]{1,8000}$') }
        'opened' { return ($Arg -cmatch "^$key (-?[0-9]{1,5}( (front|behind|none|looking))?|behind|late|nostart)$") }
        { $_ -cin 'delete', 'skin' } { return ($Arg -cmatch "^$key$") }
        'card' { return ($Arg -cmatch "^$key( [0-9]{1,3})?$") }
        'reload-answer' { return ($Arg -cmatch "^$key (reload|later)$") }
        'auto-chip' { return ($Arg -cmatch "^$key (dont|continue)$") }
        'config' { return ($Arg -cmatch '^(opacity [0-9.]{1,6}|maxRows [0-9]{1,2}|theme (dark|light|system|vscode)|recent [0-9]{1,2}|hudSize (50|100|150|200)|characterSize (50|100|150|200)|animations (on|off|windows)|panelLines (on|off))$') }
    }
    return $false
}

function Get-ChatOverlayRaisePlan {
    <#
    Whether an open's end brings a VS Code window to the front, by its
    child's exit code (Show-ChatFresh): By folder or name, Seconds to look
    again for a window not there yet, and Words - the code whose words it
    says once in front. $null: no window asked for. Pure.
      0, 10, 16, 21   code -n ran on the folder: by folder, for up to 5 s,
                      as a new window takes a moment to get its title
      40, 41          the request was written, but code was not found or
                      failed: a window already on the folder, now - and in
                      front, it opened (0)
      42, 43          the same for a chat Claude Code never lists: 21's
      25, 26          its window has other folders too: by the name its tab
                      file gives (Ctx.Tabs Window), now - in front, 0's
                      and 21's
      15, 20, 30, 50, a crash, and no answer in 60 s, asked no window.
    Here, not with the WPF panel that raises the window: the headless
    host's panel answers an open with the same words
    (Invoke-ChatOverlayPanelVerb), and that launch leaves the WPF parts out.
    #>
    param([int]$Code)
    if ($Code -in 0, 10, 16, 21) { return @{ By = 'folder'; Seconds = 5; Words = $Code } }
    if ($Code -in 40, 41) { return @{ By = 'folder'; Seconds = 0; Words = 0 } }
    if ($Code -in 42, 43) { return @{ By = 'folder'; Seconds = 0; Words = 21 } }
    if ($Code -eq 25) { return @{ By = 'name'; Seconds = 0; Words = 0 } }
    if ($Code -eq 26) { return @{ By = 'name'; Seconds = 0; Words = 21 } }
    return $null
}

function Invoke-ChatOverlayCollectLoop {
    # The collector on its own - for the macOS host, and the tests: a pass
    # every -IntervalMs until a stop or restart comes in, -OnCycle returns a
    # reason to end, or -MaxCycles passes have run. Returns why it ended.
    # -WakeMs: between passes, a look that often for a command, which starts
    # the next pass at once - the headless host's, whose panel's clicks come
    # in as commands. $Ctx.PassNow, set by -OnCycle, starts it at once too:
    # a click acted on, whose outcome the panel is to draw. $Ctx.WakeAt, a
    # UTC time, ends a wait sooner: a close by hand's 4 s.
    param($Ctx, [int]$IntervalMs = 2000, [int]$MaxCycles = 0, [scriptblock]$OnCycle, [int]$WakeMs = 0)
    $n = 0
    while ($true) {
        $snap = $null
        try { $snap = Invoke-ChatOverlayCycle $Ctx }
        catch { Write-ChatOverlayLog "pass: $($_.Exception.Message)" }
        if (@($Ctx.Verbs) -contains 'stop') { return 'stop' }
        if (@($Ctx.Verbs) -contains 'restart') { return 'restart' }
        if ($OnCycle) {
            $why = & $OnCycle $snap
            if ($why) { return [string]$why }
        }
        $n++
        if ($MaxCycles -gt 0 -and $n -ge $MaxCycles) { return 'max' }
        if ($Ctx.PassNow) { $Ctx.PassNow = $false; continue }
        if ($WakeMs -le 0) { Start-Sleep -Milliseconds $IntervalMs; continue }
        $until = [datetime]::UtcNow.AddMilliseconds($IntervalMs)
        if ($Ctx.WakeAt -is [datetime] -and $Ctx.WakeAt -lt $until) { $until = $Ctx.WakeAt }
        while ([datetime]::UtcNow -lt $until -and -not (Test-ChatOverlayCmdWaiting)) {
            Start-Sleep -Milliseconds ([int][Math]::Max(1, [Math]::Min($WakeMs, ($until - [datetime]::UtcNow).TotalMilliseconds)))
        }
    }
}

function Format-ChatOverlayReset {
    # when a usage window resets: a countdown inside a day, a weekday after
    param($ResetsAt, [datetime]$Now = (Get-Date))
    if (-not $ResetsAt) { return '' }
    $at = [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$ResetsAt).LocalDateTime
    $s = ($at - $Now).TotalSeconds
    if ($s -le 0) { return 'reset' }
    if ($s -ge 86400) { return $at.ToString('ddd HH:mm', [System.Globalization.CultureInfo]::InvariantCulture) }
    $m = [int][Math]::Floor($s / 60)
    if ($m -ge 60) { return "$([int][Math]::Floor($m / 60))h $($m % 60)m" }
    if ($m -ge 1) { return "${m}m" }
    return "$([int][Math]::Ceiling($s))s"
}

# Deferred: DEFERRED.md "Row tiles on macOS, in -Print and on the phone's board"
function Write-ChatOverlayPrint {
    # cyberdeck -Print: one pass, drawn in the console. Linux's only view,
    # and the way to see what the panel would show. ASCII marks only - a
    # CP949 console draws the round ones two cells wide. A wait the endpoint
    # named, or a live figure a running overlay just got, holds here too.
    $ctx = New-ChatOverlayContext
    # one pass, nothing drawn meanwhile: the slice a panel's pass keeps to
    # would list one Recent chat of five here, and no next pass goes on
    $ctx.RecentWhole = $true
    Restore-ChatOverlayUsage $ctx
    $snap = Invoke-ChatOverlayCycle $ctx -Sync -Peek
    $now = Get-Date
    $sev = @{ normal = 'Cyan'; warning = 'Yellow'; critical = 'Red' }
    Write-Host ''
    foreach ($u in @($snap.header.usage)) {
        if ($snap.config.usageView -ne 'bars') {
            # one line a provider, its time at the end, as the panel has it
            Write-Host ('  {0,-8}' -f $u.provider) -NoNewline -ForegroundColor $(if ($u.stale) { 'DarkGray' } else { 'Gray' })
            $first = $true
            # the one window whose reset the line shows (Get-ChatOverlayResetWindow)
            $rw = Get-ChatOverlayResetWindow @($u.windows) $now
            foreach ($w in @($u.windows)) {
                if (-not $first) { Write-Host " $($script:ChatqDot) " -NoNewline -ForegroundColor DarkGray }
                $first = $false
                Write-Host "$($w.label) " -NoNewline -ForegroundColor DarkGray
                Write-Host "$($w.percent)%" -NoNewline -ForegroundColor $(if ($w.limited -or $w.severity -eq 'critical') { 'Red' } elseif ($w.severity -eq 'warning') { 'Yellow' } else { 'Gray' })
                if ($rw -and [string]$w.label -eq $rw) {
                    $at = Format-ChatOverlayResetAt $w.resetsAt $now
                    if ($at) { Write-Host " resets $at" -NoNewline -ForegroundColor DarkGray }
                }
            }
            Write-Host "   $($u.status)" -ForegroundColor DarkGray
            continue
        }
        $first = $true
        foreach ($w in @($u.windows)) {
            $name = if ($first) { $u.provider } else { '' }
            $first = $false
            $fill = [int][Math]::Round([Math]::Min(100, [Math]::Max(0, $w.percent)) / 10)
            Write-Host ('  {0,-7}{1,-12}' -f $name, $w.label) -NoNewline -ForegroundColor $(if ($u.stale) { 'DarkGray' } else { 'Gray' })
            Write-Host ('[' + ('#' * $fill) + ('-' * (10 - $fill)) + ']') -NoNewline -ForegroundColor $sev[[string]$w.severity]
            Write-Host (' {0,4}%' -f $w.percent) -NoNewline -ForegroundColor $(if ($w.limited) { 'Red' } else { 'Gray' })
            Write-Host ('   ' + (Format-ChatOverlayReset $w.resetsAt $now) + $(if ($name -and $u.status) { "   $($u.status)" })) -ForegroundColor DarkGray
        }
    }
    foreach ($n in @($snap.header.notes)) {
        Write-Host "  $($n.text)" -ForegroundColor $(switch ($n.tone) { 'warn' { 'Yellow' } 'error' { 'Red' } default { 'DarkGray' } })
    }
    Write-Host ''
    $rows = @($snap.rows)
    if (-not $rows) { Write-Host '  no chats open' -ForegroundColor DarkGray }
    $width = Get-ChatqWidth
    $color = @{ waiting = 'Yellow'; 'needs-input' = 'Yellow'; cutoff = 'DarkYellow'; busy = 'Green'; running = 'Blue'; idle = 'DarkGray'; queued = 'Magenta' }
    foreach ($r in $rows) {
        $right = [string]$r.stateText
        # a cut-off row in full here: the console has the width the panel has not
        $au = Get-ChatField $r 'auto'
        if ($au -and $au.long) { $right = [string]$au.long }
        $proj = if ($r.project) { "$($r.project)  " } else { '' }
        # a chat in a terminal is marked, and one a print-mode run - a
        # queued prompt - is going into; one in VS Code is what most are
        $term = switch ([string](Get-ChatField $r 'where')) { 'terminal' { '>_ ' } 'run' { '|> ' } default { '' } }
        $room = $width - 6 - (Get-ChatCells $right) - (Get-ChatCells $proj) - $term.Length
        Write-Host ('  ' + $(if ($r.status -eq 'queued') { 'o' } else { '*' }) + ' ') -NoNewline -ForegroundColor $color[[string]$r.status]
        if ($term) { Write-Host $term -NoNewline -ForegroundColor DarkGray }
        Write-Host $proj -NoNewline -ForegroundColor Cyan
        Write-Host (Format-ChatCell ([string]$r.title) $room) -NoNewline
        Write-Host " $right" -ForegroundColor $(if ($r.rank -eq 0) { 'Yellow' } else { 'DarkGray' })
        if ($r.prompt -and $snap.config.prompts) { Write-Host ('      ' + (Format-ChatCell ([string]$r.prompt) ($width - 8) -NoPad)) -ForegroundColor DarkGray }
    }
    # what VS Code's windows run or have queued, and what ended there and is
    # not read yet: rows of the Windows panel, which this pass makes none of
    foreach ($h in @(Read-ChatHostFiles -Dir $script:ChatTasksDir)) {
        foreach ($st in 'running', 'queued', 'ended') {
            foreach ($k in @(Get-ChatField $h.Data $st | Where-Object { $_ })) {
                $code = Get-ChatField $k 'exitCode'
                $say, $as = if ($st -ne 'ended') { $st, $st } elseif ($code -eq 0) { 'done', 'idle' } else { "failed, exit $code", 'cutoff' }
                Write-Host ('  ' + $(if ($st -eq 'queued') { 'o' } else { '*' }) + ' ') -NoNewline -ForegroundColor $color[$as]
                Write-Host '[task] ' -NoNewline -ForegroundColor DarkGray
                Write-Host "$(Get-ChatField $k 'folder')  " -NoNewline -ForegroundColor Cyan
                Write-Host (Format-ChatCell ([string](Get-ChatField $k 'name')) ($width - 24) -NoPad) -NoNewline
                Write-Host " $say" -ForegroundColor DarkGray
            }
        }
    }
    # the newest chats not open, as the panel has them under the rows
    $recent = @($snap.recent | Where-Object { $_ })
    if ($recent) {
        Write-Host ''
        Write-Host '  Recent' -ForegroundColor DarkGray
        foreach ($r in $recent) {
            $right = [string]$r.stateText
            $proj = if ($r.project) { "$($r.project)  " } else { '' }
            $room = $width - 6 - (Get-ChatCells $right) - (Get-ChatCells $proj)
            Write-Host '  - ' -NoNewline -ForegroundColor DarkGray
            Write-Host $proj -NoNewline -ForegroundColor DarkCyan
            Write-Host (Format-ChatCell ([string]$r.title) $room) -NoNewline -ForegroundColor Gray
            Write-Host " $right" -ForegroundColor DarkGray
        }
    }
    Write-Host ''
}

#endregion

#region overlay: the hover card ------------------------------------------------
# What a row's card says while the pointer rests on it (Windows): what the
# chat is doing or waits on, its last few tool calls, your newest prompt and
# the end of Claude's last reply. Read from the transcript's tail as a card
# opens, and again only while one shows and the transcript grew
# - never by a pass of its own.

# The input keys that say what a tool call works on, tried in this order and
# the first one there winning. A key nested deeper - an option's description
# inside a question - comes after the one wanted, so question goes first.
$script:ChatOverlayToolKeys = @('command', 'file_path', 'notebook_path', 'pattern', 'url', 'query', 'question', 'plan',
    'skill', 'subject', 'description', 'summary', 'reason', 'task_id', 'to', 'label')
$script:ChatOverlayToolRx = [regex]'"id":"([^"]+)","name":"([^"]+)","input":'
$script:ChatOverlayTextRx = [regex]'"text":"([^"\\]*(?:\\.[^"\\]*)*)"'
$script:ChatOverlayStringRx = [regex]'\G"([^"\\]*(?:\\.[^"\\]*)*)"'
# the control and format characters a card's title and prompt lose: a bidi
# override would turn the line around. White space stays (a tab or a line
# feed is the words' own, squashed already by the time it reaches a card),
# and the zero-width joiner, which joins an emoji's parts
$script:ChatOverlayControlRx = [regex]'[\p{Cc}\p{Cf}-[\s\u200D]]'
$script:ChatOverlayLastPromptRx = [regex]'"lastPrompt":"([^"\\]*(?:\\.[^"\\]*)*)"'
# a card's talk before the newest prompt and reply (Read-ChatOverlayCardTail):
# ten turns in all, which the card scrolls
$script:ChatOverlayCardTalk = 8
# the tool calls a tail keeps for the chat's stream, the newest of them: they
# join the talk in time order and count nowhere toward its eight. The model
# leaves out the call at work, which the foot shows, so a busy chat's stream
# has 39 of them at most.
$script:ChatOverlayCardCalls = 40

function Get-ChatOverlayJsonText {
    # The first line of a JSON string as it sits between its quotes, escapes
    # and all: unescaped, its spaces run together. Only -Max characters are
    # taken - a command, a plan, a file's text can run long, and a card has
    # room for a line - and an escape the cut split is dropped. Pure.
    param([string]$Raw, [int]$Max = 600)
    if (-not $Raw) { return '' }
    if ($Raw.Length -gt $Max) { $Raw = $Raw.Substring(0, $Max) }
    $Raw = $Raw -replace '(?<!\\)((?:\\\\)*)\\(?:u[0-9a-fA-F]{0,3})?$', '$1'
    foreach ($l in ((Convert-ChatJsonEscaped $Raw) -split '\r?\n')) {
        $l = ($l -replace '\s+', ' ').Trim()
        if ($l) { return $l }
    }
    return ''
}

function Get-ChatOverlayToolArg {
    # What one tool call works on, in a line: the value of its input's first
    # telling key (ChatOverlayToolKeys) - a command, a path, a pattern, a
    # question - else its input's first string. -Json: the raw input from
    # its { on, as much of it as was read. A workflow run from a script
    # says the name in it. Pure.
    param([string]$Name, [string]$Json)
    if (-not $Json) { return '' }
    if ($Name -eq 'Workflow' -and $Json.IndexOf('"description":"', [StringComparison]::Ordinal) -lt 0 -and
        $Json -match 'name:\s*(?:''([^'']+)''|\\"([^"\\]+)\\")') { return "$($Matches[1])$($Matches[2])" }
    foreach ($k in $script:ChatOverlayToolKeys) {
        $i = $Json.IndexOf("""$k"":""", [StringComparison]::Ordinal)
        if ($i -lt 0) { continue }
        $v = Get-ChatOverlayJsonText ([regex]::Match($Json.Substring($i + $k.Length + 4), '^[^"\\]*(?:\\.[^"\\]*)*').Value)
        if ($v) { return $v }
    }
    $m = [regex]::Match($Json, '^\{"[^"]+":"([^"\\]*(?:\\.[^"\\]*)*)')
    if ($m.Success) { return (Get-ChatOverlayJsonText $m.Groups[1].Value) }
    return ''
}

function Get-ChatOverlayCardStamp {
    # The "timestamp" of the transcript line at [-Start, -End) of -Text, as
    # epoch ms; $null for none. A user record carries its own ahead of the
    # tool result that can hold more, an assistant record last of all,
    # after the tool input that can (-Last). Pure.
    param([string]$Text, [int]$Start, [int]$End, [switch]$Last)
    if ($End -le $Start) { return $null }
    $key = '"timestamp":"'
    $i = if ($Last) { $Text.LastIndexOf($key, $End - 1, $End - $Start, [StringComparison]::Ordinal) }
    else { $Text.IndexOf($key, $Start, $End - $Start, [StringComparison]::Ordinal) }
    if ($i -lt 0) { return $null }
    $v = $i + $key.Length
    $j = $Text.IndexOf([char]34, $v, $End - $v)
    if ($j -lt 0) { return $null }
    $at = [DateTimeOffset]::MinValue
    if (-not [DateTimeOffset]::TryParse($Text.Substring($v, $j - $v), [cultureinfo]::InvariantCulture,
            [System.Globalization.DateTimeStyles]::AssumeUniversal, [ref]$at)) { return $null }
    return $at.ToUnixTimeMilliseconds()
}

function Get-ChatOverlayCardPrompt {
    # What the user record at [-Start, -End) of -Text says: its string, or
    # its list's text blocks joined, past the ones VS Code sends ahead of
    # what was typed - the file open in the editor, the lines selected in it
    # - and a system-reminder. Found by pattern, not parsed: a pasted
    # picture puts hundreds of KB on the line. $null for no words - a
    # picture alone - and, unless -Typed, for words that read as Claude
    # Code's own (Test-ChatNoise). Pure.
    param([string]$Text, [int]$Start, [int]$End, [switch]$Typed)
    $ord = [StringComparison]::Ordinal
    $c = $Text.IndexOf('"content":', $Start, $End - $Start, $ord)
    if ($c -lt 0) { return $null }
    $c += 10
    $words = [System.Collections.Generic.List[string]]::new()
    # on a cut of -Text: Regex.Match(s, i, n) on the whole window is slow
    # on pwsh 7.4 (Read-ChatOverlayCardTail)
    $m = $script:ChatOverlayStringRx.Match($Text.Substring($c, $End - $c))
    if ($m.Success) { $words.Add((Convert-ChatJsonEscaped $m.Groups[1].Value)) }
    else {
        # the record's own keys follow its message, its uuid first
        $u = $Text.IndexOf('"uuid":"', $c, $End - $c, $ord)
        if ($u -lt 0) { $u = $End }
        $m = $script:ChatOverlayTextRx.Match($Text.Substring($c, $u - $c))
        while ($m.Success) {
            $w = Convert-ChatJsonEscaped $m.Groups[1].Value
            if ($w -notmatch '^\s*<(?:ide_[a-z_]+|system-reminder)>') { $words.Add($w) }
            $m = $m.NextMatch()
        }
    }
    $p = (($words -join ' ') -replace '\s+', ' ').Trim()
    if (-not $p -or (-not $Typed -and (Test-ChatNoise $p))) { return $null }
    return $p
}

function Get-ChatOverlayCardAnswers {
    # What the user answered to AskUserQuestion, on its result's line:
    # toolUseResult.answers - question text to the label picked, the labels
    # joined by ", ", or the words typed under Other - one a line, in the
    # order of toolUseResult.questions, then any the questions do not name.
    # No question, header or note. $null for no answers: a declined call's
    # toolUseResult is a string. Pure.
    param([string]$Line)
    $o = try { $Line | ConvertFrom-Json } catch { $null }
    $res = if ($o) { $o.toolUseResult }
    $ans = if ($res -is [pscustomobject]) { $res.answers }
    if ($ans -isnot [pscustomobject]) { return $null }
    $used = @{}
    $order = [System.Collections.Generic.List[object]]::new()
    foreach ($q in @($res.questions)) {
        $text = if ($q -is [pscustomobject]) { $q.question }
        $p = if ($text -is [string] -and $text) { $ans.PSObject.Properties[$text] }
        if ($p -and -not $used.ContainsKey($p.Name)) { $used[$p.Name] = $true; $order.Add($p) }
    }
    foreach ($p in @($ans.PSObject.Properties)) {
        if (-not $used.ContainsKey($p.Name)) { $used[$p.Name] = $true; $order.Add($p) }
    }
    $lines = @(foreach ($p in $order) { $w = (([string]$p.Value) -replace '\s+', ' ').Trim(); if ($w) { $w } })
    if ($lines.Count) { return ($lines -join "`n") }
    return $null
}

function Read-ChatOverlayCardTail {
    <#
    What a hover card says of one Claude chat, out of the last -Size bytes of
    its transcript: the newest reply and tool calls are nearly always within
    256 KB, even of a long chat - and four times as much, up to 4 MB, while
    that holds no whole line: a file read whole into a tool's output can
    make one that long. The lines are read back from the end one at a time,
    each told by what it starts with, and only as far as needed; a reply's
    text and a prompt are taken out of theirs, never a tool's output. A
    window cut mid-line drops that first part, and a last line with no
    newline yet is still being written. Times are epoch ms.
      Steps      the newest tool calls since your newest prompt, newest
                 first, at most 4: @{ Id; Name; Arg; At }
      Calls      the tool calls of every turn the window reaches, the
                 older first, at most $ChatOverlayCardCalls of the newest,
                 TodoWrite's left out: the same @{ Id; Name; Arg; At }. They
                 count nowhere toward Talk's limit
      Open       one of those still going: no result yet, and nothing after
                 it but its batch's results. A chat at work runs it, one
                 waiting on you asks to; only the registry tells which.
      Reply      Claude's newest text - the turn before's while this one has
                 said nothing - never the limit's or an error's own words;
                 ReplyAt, when
      Prompt     your newest prompt, when it is in the window - a long
                 turn's tool calls can put it megabytes back - in its words
                 (Get-ChatOverlayCardPrompt): none for a picture alone;
                 PromptAt, when, words or none. LastPrompt: Claude Code's
                 own copy of it, the newest last-prompt record's, cut at
                 200 characters.
      Talk       the talk before those two, the older first, at most
                 $ChatOverlayCardTalk: @{ Who; Text; At }, Who YOU for a
                 prompt in words, CLAUDE for a turn's last text - as far
                 back as the window reaches, which grows four times at a
                 time, up to 4 MB, while it holds fewer
      Stopped    the newest record is you stopping it: Esc, Stop, a tool call
                 turned down; StoppedAt, when
      Todo       the newest todo list in the window: @{ Done; Count; Active;
                 Items }, Items the list in its own order, as written:
                 @{ Text; State }, Text a todo's content, State done, doing
                 or todo for completed, in_progress or pending
    A side chat's lines - a subagent's - are passed over.
    #>
    param([string]$Path, [int]$Size = 262144, [switch]$Grown)
    $out = [pscustomobject]@{ Length = [int64]0; Steps = @(); Calls = @(); Open = $null; Reply = $null; ReplyAt = $null; Prompt = $null; PromptAt = $null
        LastPrompt = $null; Stopped = $false; StoppedAt = $null; Todo = $null; Talk = @(); Answers = @() }
    try { $fs = Open-ChatRead $Path } catch { return $out }
    try {
        $out.Length = $fs.Length
        # four times as much, up to 4 MB, until a whole line is in it
        while ($true) {
            $n = [int][Math]::Min([int64]$Size, $fs.Length)
            $t = if ($n -gt 0) { Read-ChatTextAt $fs (-$n) $n End } else { '' }
            $stop = if ($n -lt $out.Length) { $t.IndexOf([char]10) + 1 } else { 0 }
            if ($n -ge $out.Length -or ($stop -gt 0 -and $t.LastIndexOf([char]10) -ge $stop) -or $Size -ge 4194304) { break }
            $Size = [Math]::Min($Size * 4, 4194304)
        }
    }
    finally { $fs.Dispose() }
    $script:ChatOverlayCardReads++
    $ord = [StringComparison]::Ordinal
    if ($n -lt $out.Length -and $stop -eq 0) { return $out }
    $k = $t.LastIndexOf('"type":"last-prompt"', $ord)
    if ($k -ge $stop) {
        # matched on a cut of the window, never on the window with a start:
        # pwsh 7.4 takes 10-25 ms a call to hand a 1 MB string to
        # Regex.Match(s, i, n) or [string]::CompareOrdinal (5.1 takes
        # microseconds), and the card step, which runs on pwsh 7, ran past
        # its 30 s on a long chat. Instance IndexOf and Substring stay fast
        $m = $script:ChatOverlayLastPromptRx.Match($t.Substring($k, [Math]::Min(4096, $t.Length - $k)))
        if ($m.Success) {
            $lp = ((Convert-ChatJsonEscaped $m.Groups[1].Value) -replace '\s+', ' ').Trim()
            if ($lp -and -not (Test-ChatNoise $lp)) { $out.LastPrompt = $lp }
        }
    }
    # Claude Code writes the whole list at every change
    $k = $t.LastIndexOf('"name":"TodoWrite","input":', $ord)
    if ($k -ge $stop) {
        $ls = $t.LastIndexOf([char]10, $k) + 1
        $le = $t.IndexOf([char]10, $k)
        if ($le -gt $ls -and $le - $ls -le 65536) {
            $o = try { $t.Substring($ls, $le - $ls) | ConvertFrom-Json } catch { $null }
            $todos = @(if ($o -and $o.message) { foreach ($b in @($o.message.content)) { if ($b -and $b.name -eq 'TodoWrite' -and $b.input) { @($b.input.todos) } } })
            $todos = @($todos | Where-Object { $_ })
            if ($todos.Count) {
                $doing = @($todos | Where-Object { [string]$_.status -eq 'in_progress' }) | Select-Object -First 1
                $out.Todo = [pscustomobject]@{
                    Done = @($todos | Where-Object { [string]$_.status -eq 'completed' }).Count; Count = $todos.Count
                    Active = $(if ($doing) { if ($doing.activeForm) { [string]$doing.activeForm } else { [string]$doing.content } } else { $null })
                    Items = @(foreach ($i in $todos) {
                            $s = [string]$i.status
                            [pscustomobject]@{ Text = [string]$i.content; State = $(if ($s -eq 'completed') { 'done' } elseif ($s -eq 'in_progress') { 'doing' } else { 'todo' }) }
                        })
                }
            }
        }
    }
    $seen = [System.Collections.Generic.HashSet[string]]::new()
    $steps = [System.Collections.Generic.List[object]]::new()
    $calls = [System.Collections.Generic.List[object]]::new()
    $front = $true      # nothing met yet but tool calls and their results
    $newest = $true     # no record met yet that says anything
    $turn = $true       # still in the newest turn: no prompt met
    $said = $false      # this turn's last text met already
    $talk = [System.Collections.Generic.List[object]]::new()
    # the user's answers to AskUserQuestion in the newest turn: newer than
    # the newest prompt, which the talk never is
    $answers = [System.Collections.Generic.List[object]]::new()
    $e = $t.LastIndexOf([char]10)
    while ($e -ge $stop) {
        $s = if ($e -gt 0) { $t.LastIndexOf([char]10, $e - 1) + 1 } else { 0 }
        $end = $e
        $ln = $end - $s
        $e = $s - 1
        if ($ln -le 0 -or $t.IndexOf('"isSidechain":true', $s, [Math]::Min($ln, 200), $ord) -ge 0) { continue }
        $head = [Math]::Min($ln, 600)
        # a record that names its kind first and is no message: Claude Code's
        # api-request-blob replays a request's messages, roles and all, after
        # their results, so a finished call would read as open
        $other = [string]::CompareOrdinal($t, $s, '{"type":"', 0, 9) -eq 0 -and
            [string]::CompareOrdinal($t, $s, '{"type":"assistant"', 0, 19) -ne 0 -and
            [string]::CompareOrdinal($t, $s, '{"type":"user"', 0, 14) -ne 0
        if (-not $other -and $t.IndexOf('"role":"assistant"', $s, $head, $ord) -ge 0) {
            $newest = $false
            # one block a line: thinking, text or a tool call - or the words
            # of a limit or an error, which Claude Code writes itself
            $c = $t.IndexOf('"content":[{"type":"', $s, $head, $ord)
            if ($c -lt 0 -or $t.IndexOf('"model":"<synthetic>"', $s, $head, $ord) -ge 0) { $front = $false; continue }
            $c += 20
            # the kind at $c: IndexOf, not CompareOrdinal (the Match above)
            if ($t.IndexOf('tool_use"', $c, [Math]::Min(9, $end - $c), $ord) -eq $c) {
                $m = $script:ChatOverlayToolRx.Match($t.Substring($c, [Math]::Min($end - $c, 1024)))
                if (-not $m.Success) { continue }
                $id = $m.Groups[1].Value
                # a batch's calls each get a line, its results after them all
                $open = $front -and -not $seen.Contains($id)
                $wantStep = $turn -and ($steps.Count -lt 4 -or $open)
                # a todo list's call says nothing TASKS does not
                $wantCall = $calls.Count -lt $script:ChatOverlayCardCalls -and $m.Groups[2].Value -ne 'TodoWrite'
                if ($wantStep -or $wantCall) {
                    $j = $c + $m.Index + $m.Length
                    $step = [pscustomobject]@{ Id = $id; Name = $m.Groups[2].Value; At = (Get-ChatOverlayCardStamp $t $s $end -Last)
                        Arg = (Get-ChatOverlayToolArg $m.Groups[2].Value $t.Substring($j, [Math]::Min(6000, $end - $j)))
                    }
                    if ($wantCall) { $calls.Add($step) }
                    if ($wantStep) {
                        if ($steps.Count -lt 4) { $steps.Add($step) }
                        # read from the end, the batch's oldest unanswered is
                        # met last and kept, the first one started; the rest
                        # still unanswered stay calls in the stream
                        if ($open) { $out.Open = $step }
                    }
                }
                continue
            }
            $front = $false
            # a turn's last text is its reply; the ones before it in the
            # turn were said on the way
            if (-not $said -and $t.IndexOf('text"', $c, [Math]::Min(5, $end - $c), $ord) -eq $c) {
                $m = $script:ChatOverlayTextRx.Match($t.Substring($c, $end - $c))
                $r = if ($m.Success) { (Convert-ChatJsonEscaped $m.Groups[1].Value).Trim() } else { '' }
                if ($r) {
                    $said = $true
                    $at = Get-ChatOverlayCardStamp $t $s $end -Last
                    if (-not $out.Reply) { $out.Reply = $r; $out.ReplyAt = $at }
                    else { $talk.Add([pscustomobject]@{ Who = 'CLAUDE'; Text = $r; At = $at }) }
                }
            }
        }
        elseif ($t.IndexOf('"type":"user"', $s, [Math]::Min($ln, 400), $ord) -ge 0) {
            if ($t.IndexOf('"tool_result"', $s, [Math]::Min($ln, 1000), $ord) -ge 0) {
                $newest = $false
                # an id quoted in a result's text is escaped, and never matches
                $k = $t.IndexOf('"tool_use_id":"', $s, $ln, $ord)
                while ($k -ge 0) {
                    $q = $t.IndexOf([char]34, $k + 15, $end - $k - 15)
                    if ($q -lt 0) { break }
                    [void]$seen.Add($t.Substring($k + 15, $q - $k - 15))
                    $k = $t.IndexOf('"tool_use_id":"', $q, $end - $q, $ord)
                }
                # the user's answers to AskUserQuestion: words they said, often
                # a prompt typed under Other. Quoted in a result's text the key
                # is escaped, and never matches
                if ($ln -le 65536 -and $t.IndexOf('"answers":{', $s, $ln, $ord) -ge 0) {
                    $w = Get-ChatOverlayCardAnswers $t.Substring($s, $ln)
                    if ($w) {
                        $ya = [pscustomobject]@{ Who = 'YOU'; Text = $w; At = (Get-ChatOverlayCardStamp $t $s $end) }
                        if ($turn) { $answers.Add($ya) } else { $talk.Add($ya) }
                    }
                }
                continue
            }
            # Claude Code's own: a skill's text, a compaction's summary
            if ($t.IndexOf('"isMeta":true', $s, $ln, $ord) -ge 0 -or $t.IndexOf('"isCompactSummary":true', $s, $ln, $ord) -ge 0) { continue }
            $first = $newest
            $newest = $false
            if ($t.IndexOf('"text":"[Request interrupted', $s, $head, $ord) -ge 0 -or $t.IndexOf('"content":"[Request interrupted', $s, $head, $ord) -ge 0) {
                if ($first) { $out.Stopped = $true; $out.StoppedAt = Get-ChatOverlayCardStamp $t $s $end }
                $front = $false
                continue
            }
            # not typed: a background task's news, a command's own output.
            # Typed, Claude Code says since 2.1.263; any record left is too.
            # A slash command typed is marked typed too (2.1.334 does), its
            # words still the tags: read as the command when they lead
            $typed = $t.IndexOf('"origin":{"kind":"human"}', $s, $ln, $ord) -ge 0
            $cmd = $t.IndexOf('<command-name>/', $s, [Math]::Min($ln, 4096), $ord) -ge 0 -and
                (-not $typed -or $t.IndexOf('"content":"<command-', $s, $head, $ord) -ge 0)
            if (-not $typed -and -not $cmd -and $t.IndexOf('"content":"<', $s, $head, $ord) -ge 0) { continue }
            $front = $false
            $said = $false
            $p = if (-not $cmd) { Get-ChatOverlayCardPrompt $t $s $end -Typed:$typed }
            elseif ($ln -le 65536) { Read-ClaudeSlashCommand $t.Substring($s, $ln) }
            if ($turn) {
                $turn = $false
                $out.Prompt = $p
                $out.PromptAt = Get-ChatOverlayCardStamp $t $s $end
            }
            elseif ($p) { $talk.Add([pscustomobject]@{ Who = 'YOU'; Text = $p; At = (Get-ChatOverlayCardStamp $t $s $end) }) }
        }
        if ($out.Reply -and -not $turn -and $talk.Count -ge $script:ChatOverlayCardTalk) { break }
    }
    # a tool-heavy chat's 256 KB can hold one prompt: read four times as
    # much, up to 4 MB, while the talk is short of its ten turns. A -Size
    # given is the window asked for, and kept
    $grow = $Grown -or -not $PSBoundParameters.ContainsKey('Size')
    if ($grow -and $talk.Count -lt $script:ChatOverlayCardTalk -and $n -lt $out.Length -and $Size -lt 4194304) {
        return Read-ChatOverlayCardTail -Path $Path -Size ([Math]::Min($Size * 4, 4194304)) -Grown
    }
    $out.Steps = $steps.ToArray()
    $calls.Reverse()
    $out.Calls = $calls.ToArray()
    $talk.Reverse()
    $out.Talk = $talk.ToArray()
    $answers.Reverse()
    $out.Answers = $answers.ToArray()
    return $out
}

function Format-ChatOverlayCardTime {
    # When something on a card happened: 14:05 today, Tue 14:05 within the
    # week, Oct 3 before. Pure.
    param($Ms, [datetime]$Now)
    if (-not $Ms) { return '' }
    $at = [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$Ms).LocalDateTime
    if (($Now.Date - $at.Date).TotalDays -ge 7) { return $at.ToString('MMM d', [cultureinfo]::InvariantCulture) }
    return (Format-ChatqClockTime $at $Now)
}

function Format-ChatOverlayCardArg {
    # A tool call's words on a card. A file by its path from the chat's
    # folder, and a long one by its end, where its name is: the folders
    # nearest it that fit the 28 characters a card's line has room for,
    # else its name alone. Anything else with what looks like a secret
    # hidden (Hide-ChatqSecrets): a command can carry a token, and the card
    # shows it to whoever is at the screen. A path in one kind of slash, the
    # way one from the folder reads. Pure.
    param([string]$Name, [string]$Arg, [string]$Cwd)
    if (-not $Arg) { return '' }
    if ($Name -notin 'Read', 'Write', 'Edit', 'MultiEdit', 'NotebookEdit') { return (Hide-ChatqSecrets $Arg) }
    $Arg = $Arg -replace '\\', '/'
    $c = ($Cwd -replace '\\', '/').TrimEnd('/') + '/'
    if ($Cwd -and $Arg.StartsWith($c, [StringComparison]::OrdinalIgnoreCase)) { $Arg = $Arg.Substring($c.Length) }
    $parts = $Arg.Split('/')
    if ($Arg.Length -gt 28 -and $parts.Count -gt 1) {
        $keep = $parts[-1]
        for ($i = $parts.Count - 2; $i -ge 0 -and $keep.Length + $parts[$i].Length + 3 -le 28; $i--) { $keep = "$($parts[$i])/$keep" }
        $Arg = "$($script:ChatqEllipsis)/$keep"
    }
    return $Arg
}

# Deferred: DEFERRED.md "The hover card: what it leaves out"
function Get-ChatOverlayCardSource {
    # Where a row's card reads from, and prompts known for it already:
    # @{ Path; Prompt; Known }, each prompt @{ Text; At }. An open chat's
    # transcript, and its newest prompt as the pass found it
    # (Update-ChatOverlayText) - Known; a cut-off row's own transcript; a
    # job's chat's, and its prompt file - what it sends, Prompt, which beats
    # anything a transcript says; a Recent chat's, looked for by its id. A
    # Codex job's rollout is no Claude transcript, and goes unread.
    param($Ctx, $Row)
    $out = @{ Path = $null; Prompt = $null; Known = $null }
    $sid = [string]$Row.sessionId
    switch ([string]$Row.kind) {
        'session' {
            $tx = if ($sid -and $Ctx.Text) { $Ctx.Text[$sid] } else { $null }
            if ($tx) {
                $out.Path = $tx.Path
                if ($tx.Prompt) { $out.Known = @{ Text = [string]$tx.Prompt; At = $tx.TypedAt } }
            }
        }
        'cutoff' { $out.Path = [string](Get-ChatField $Row 'path') }
        'recent' { if ($sid) { $out.Path = Find-ChatOverlayTranscript $Ctx.ClaudeHome ([string]$Row.cwd) $sid } }
        'job' {
            $jw = @($Ctx.Jobs | Where-Object { $_ -and $_.Job -and "j:$($_.Job.id)" -eq [string]$Row.key }) | Select-Object -First 1
            if ($jw) {
                if ([string]$jw.Job.provider -eq 'claude' -and $jw.Job.path) { $out.Path = [string]$jw.Job.path }
                $p = try { Read-ChatqPrompt $jw.Job } catch { $null }
                if ($p) { $out.Prompt = @{ Text = ($p -replace '\s+', ' ').Trim(); At = (ConvertTo-ChatOverlayMs (ConvertTo-ChatqDate $jw.Job.createdAt)) } }
            }
        }
    }
    if ($out.Path -and -not (Test-Path -LiteralPath $out.Path)) { $out.Path = $null }
    return $out
}

# The Rust card's words::whole (native/overlay/collect/src/card/words.rs): a
# reply as the card shows it, all of it - each paragraph one line with one
# blank line between, a header's # marks dropped, a fenced block one line of
# its own, [code, N lines], as the phone's chat view draws it.
function Get-ChatOverlayCardWhole {
    param([string]$Text)
    if (-not $Text) { return '' }
    $t = [regex]::Replace($Text, '```[\s\S]*?```', {
            param($m)
            # N: the lines between the fences, the info string after the
            # opening ones not a line; a block with no line break is one
            $inner = $m.Value.Substring(3, $m.Value.Length - 6)
            $nl = $inner.IndexOf("`n")
            $body = if ($nl -ge 0) { $inner.Substring($nl + 1) } else { $inner }
            $n = 0
            if ($body) {
                if ($body.EndsWith("`n")) { $body = $body.Substring(0, $body.Length - 1) }
                $n = ($body.Length - $body.Replace("`n", '').Length) + 1
            }
            "`n`n[code, $n line$(if ($n -eq 1) { '' } else { 's' })]`n`n"
        })
    $paras = @($t -split '\r?\n\s*\r?\n' | ForEach-Object { ($_ -replace '(?m)^\s*#+\s*', '' -replace '\s+', ' ').Trim() } | Where-Object { $_ })
    return ($paras -join "`n`n")
}

# Deferred: DEFERRED.md "The hover card: what it leaves out"
function Get-ChatOverlayCardModel {
    <#
    What a row's hover card shows, from the row,
    its transcript's tail (Read-ChatOverlayCardTail; $null for none) and the
    prompts known for it (Get-ChatOverlayCardSource). Pure.
      Project, Title         whose it is: the panel's row is a tile alone
      Label, Tone            the state line's word - NOW, WAITS, RUNNING,
                             FINISHED, STOPPED, CUT OFF, QUEUED - and the
                             palette key its colour is
      Tool, What             what it is doing or waits on: a tool call's
                             name, bold, and what that works on; or words
      From                   when that call began, epoch ms, for its clock
                             (Format-ChatOverlayRowClock); At, when a chat
                             done for now was done
      Steps                  the calls before it, newest first, at most 3:
                             @{ Tool; What }
      Tasks                  its todo list, while it has items left
      Todos                  that list itself, for the character view's quest
                             tracker, in its order, at most 20: @{ Text; State }
                             with State done, doing or todo; Text hidden of
                             secrets and cut at 120 characters. Under Tasks'
                             condition; else $null
      Turns                  the chat in the order it happened: your prompt
                             and Claude's reply, the older first, the tail's
                             Talk before them - @{ Who; At; Text }, at most
                             ten - and the tail's Calls among them, each
                             after the last of those said at or before it:
                             @{ Who = 'CALL'; At; Tool; What }, formatted as
                             Steps are. The call shown as Tool and What is
                             not repeated among them, nor is a todo list's
    A row's own state says whether it works or waits - the transcript cannot
    tell a call that runs from one that asks you.
    #>
    param($Row, $Tail, $Source, [int64]$NowMs)
    $now = [DateTimeOffset]::FromUnixTimeMilliseconds($NowMs).LocalDateTime
    $st = [string]$Row.status
    $cwd = [string]$Row.cwd
    $open = if ($Tail) { $Tail.Open } else { $null }
    # an MCP tool by its own name, not its server's too
    $name = { param($n) if ($n -like 'mcp__*') { ($n -split '__')[-1] } else { [string]$n } }
    $label = 'NOW'; $tone = $st; $tool = $null; $what = ''; $from = $null; $at = ''; $shown = $null
    switch ($st) {
        { $_ -in 'busy', 'running' } {
            if ($st -eq 'running') { $label = 'RUNNING' }
            if ($open) { $shown = $open; $tool = & $name $open.Name; $what = Format-ChatOverlayCardArg $open.Name $open.Arg $cwd; $from = $open.At }
            elseif ($st -eq 'busy') { $what = if ($Row.detail) { [string]$Row.detail } else { 'working' } }
            else { $what = [string](Get-ChatField $Row 'stateWords') }
        }
        { $_ -in 'waiting', 'needs-input' } {
            $label = 'WAITS'; $tone = 'waiting'
            if ($open -and $st -eq 'waiting') {
                $shown = $open; $from = $open.At
                switch ([string]$open.Name) {
                    'AskUserQuestion' { $tool = 'Asks'; $what = Hide-ChatqSecrets $open.Arg }
                    'ExitPlanMode' { $tool = 'Plan to approve'; $what = Hide-ChatqSecrets $open.Arg }
                    default { $tool = "Allow $(& $name $open.Name)"; $what = Format-ChatOverlayCardArg $open.Name $open.Arg $cwd }
                }
            }
            else { $what = if ($Row.detail) { [string]$Row.detail } else { 'needs you' } }
        }
        'cutoff' { $label = 'CUT OFF'; $what = ([string]$Row.detail) -replace '^cut off - ', '' }
        'queued' { $label = 'QUEUED'; $what = [string](Get-ChatField $Row 'stateWords') }
        default {
            # idle, or a Recent chat: done for now, or stopped by you
            $tone = if ($st -eq 'recent') { 'recent' } else { 'idle' }
            if ($Tail -and $Tail.Stopped) { $label = 'STOPPED'; $at = Format-ChatOverlayCardTime $Tail.StoppedAt $now }
            else { $label = 'FINISHED'; $at = Format-ChatOverlayCardTime $(if ($Tail -and $Tail.ReplyAt) { $Tail.ReplyAt } else { $Row.since }) $now }
        }
    }
    # a todo list's call says nothing TASKS does not
    $steps = @(foreach ($s in @(if ($Tail) { $Tail.Steps })) {
            if (-not $s -or ($shown -and $s.Id -eq $shown.Id) -or $s.Name -eq 'TodoWrite') { continue }
            [pscustomobject]@{ Tool = (& $name $s.Name); What = (Format-ChatOverlayCardArg $s.Name $s.Arg $cwd) }
        })
    $tasks = $null; $todos = $null
    $td = if ($Tail) { $Tail.Todo } else { $null }
    if ($td -and $td.Done -lt $td.Count) {
        $tasks = "$($td.Done) of $($td.Count)"
        if ($td.Active) { $tasks += " $($script:ChatqDot) $($td.Active)" }
        $todos = @(foreach ($i in @($td.Items | Select-Object -First 20)) {
                [pscustomobject]@{ Text = (Limit-ChatqText ((Hide-ChatqSecrets ([string]$i.Text)) -replace '\s+', ' ').Trim() 120 -Ellipsis); State = [string]$i.State }
            })
    }
    # a job's own prompt is what it sends; else the newest the tail holds -
    # in no words, a picture alone, it is shown as none, never as an older
    # prompt's - else the one the pass found, else Claude Code's cut copy
    $you = $null
    if ($Source -and $Source.Prompt) { $you = $Source.Prompt }
    elseif ($Tail -and ($Tail.Prompt -or $Tail.PromptAt)) { if ($Tail.Prompt) { $you = @{ Text = $Tail.Prompt; At = $Tail.PromptAt } } }
    elseif ($Source -and $Source.Known) { $you = $Source.Known }
    elseif ($Tail -and $Tail.LastPrompt) { $you = @{ Text = $Tail.LastPrompt; At = $null } }
    $turns = [System.Collections.Generic.List[object]]::new()
    # $turnMs: the time each turn item was said, in step with $turns, for the
    # calls to sit among them
    $turnMs = [System.Collections.Generic.List[object]]::new()
    if ($you -and $you.Text) {
        $turns.Add([pscustomobject]@{ Who = 'YOU'; At = (Format-ChatOverlayCardTime $you.At $now); Text = $script:ChatOverlayControlRx.Replace([string]$you.Text, '') })
        $turnMs.Add($you.At)
    }
    if ($Tail -and $Tail.Reply) {
        $c = [pscustomobject]@{ Who = 'CLAUDE'; At = (Format-ChatOverlayCardTime $Tail.ReplyAt $now); Text = (Get-ChatOverlayCardWhole $Tail.Reply) }
        # a prompt sent after it, not yet answered: the reply came first
        if ($turns.Count -and $you.At -and $Tail.ReplyAt -and [int64]$you.At -gt [int64]$Tail.ReplyAt) { $turns.Insert(0, $c); $turnMs.Insert(0, $Tail.ReplyAt) }
        else { $turns.Add($c); $turnMs.Add($Tail.ReplyAt) }
    }
    # what the user answered to a question in the newest turn, among its items
    # by time: each after the last said at or before it, an item with no time
    # counting as before
    foreach ($a in @(if ($Tail -and $turns.Count) { $Tail.Answers })) {
        if (-not $a) { continue }
        $slot = 0
        for ($i = $turns.Count - 1; $i -ge 0; $i--) {
            if (-not $turnMs[$i] -or ($a.At -and [int64]$turnMs[$i] -le [int64]$a.At)) { $slot = $i + 1; break }
        }
        $turns.Insert($slot, [pscustomobject]@{ Who = 'YOU'; At = (Format-ChatOverlayCardTime $a.At $now); Text = $script:ChatOverlayControlRx.Replace([string]$a.Text, '') })
        $turnMs.Insert($slot, $a.At)
    }
    # the talk before them, as far back as the tail reached
    $olderMs = [System.Collections.Generic.List[object]]::new()
    $older = @(foreach ($u in @(if ($Tail -and $turns.Count) { $Tail.Talk })) {
            if (-not $u) { continue }
            $text = if ($u.Who -eq 'YOU') { $script:ChatOverlayControlRx.Replace([string]$u.Text, '') } else { Get-ChatOverlayCardWhole $u.Text }
            $olderMs.Add($u.At)
            [pscustomobject]@{ Who = [string]$u.Who; At = (Format-ChatOverlayCardTime $u.At $now); Text = $text }
        })
    if ($older.Count) { $turns.InsertRange(0, [object[]]$older); $turnMs.InsertRange(0, $olderMs) }
    # the calls among them, oldest first: each after the last turn item said
    # at or before it, an item with no time counting as before; a call with
    # no time of its own is taken to be at the time of the call before it.
    # The call at the foot ($shown) and a todo list's are not in the stream
    $after = @{}
    $prev = $null
    foreach ($k in @(if ($Tail) { $Tail.Calls })) {
        if (-not $k -or ($shown -and $k.Id -eq $shown.Id) -or $k.Name -eq 'TodoWrite') { continue }
        $when = if ($k.At) { $k.At } else { $prev }
        $prev = $when
        $slot = 0
        for ($i = $turns.Count - 1; $i -ge 0; $i--) {
            if (-not $turnMs[$i] -or ($when -and [int64]$turnMs[$i] -le [int64]$when)) { $slot = $i + 1; break }
        }
        if (-not $after.ContainsKey($slot)) { $after[$slot] = [System.Collections.Generic.List[object]]::new() }
        $after[$slot].Add([pscustomobject]@{ Who = 'CALL'; At = (Format-ChatOverlayCardTime $k.At $now); Tool = (& $name $k.Name); What = (Format-ChatOverlayCardArg $k.Name $k.Arg $cwd) })
    }
    $stream = [System.Collections.Generic.List[object]]::new()
    for ($i = 0; $i -le $turns.Count; $i++) {
        if ($i -gt 0) { $stream.Add($turns[$i - 1]) }
        if ($after.ContainsKey($i)) { $stream.AddRange($after[$i]) }
    }
    return [pscustomobject]@{
        Project = [string](Get-ChatField $Row 'project'); Title = $script:ChatOverlayControlRx.Replace([string](Get-ChatField $Row 'title'), '')
        Label = $label; Tone = $tone; Tool = $tool; What = [string]$what; From = $from; At = $at
        Steps = @($steps | Select-Object -First 3); Tasks = $tasks; Todos = $todos; Turns = $stream.ToArray()
    }
}

#endregion

#region overlay: memory --------------------------------------------------------
# A VS Code window dies when Windows has no memory left to give it - RAM and
# the page file together, the commit limit - and every chat it ran goes with
# it: "renderer process gone (reason: oom)" in its log, as on 2026-10-14. So
# the panel says when that runs short, while there is time to close
# something.

# Windows' commit figures in one call: what GlobalMemoryStatusEx names
# ullTotalPageFile - the commit limit - and ullAvailPageFile, what is left of
# it. Compiled with the panel's other types (Initialize-ChatOverlayNative (removed at C5)).
$script:ChatMemStatusCode = @'
using System;
using System.Runtime.InteropServices;

public static class ChatMemStatus {
    [StructLayout(LayoutKind.Sequential)]
    class Status {
        public uint dwLength = (uint)Marshal.SizeOf(typeof(Status));
        public uint dwMemoryLoad;
        public ulong ullTotalPhys, ullAvailPhys, ullTotalPageFile, ullAvailPageFile, ullTotalVirtual, ullAvailVirtual, ullAvailExtendedVirtual;
    }
    [DllImport("kernel32.dll")] [return: MarshalAs(UnmanagedType.Bool)] static extern bool GlobalMemoryStatusEx([In, Out] Status s);
    // the commit limit and what is left of it, in bytes; null when Windows will not say
    public static ulong[] Commit() {
        Status s = new Status();
        if (!GlobalMemoryStatusEx(s)) { return null; }
        return new ulong[] { s.ullTotalPageFile, s.ullAvailPageFile };
    }
}
'@

function Get-ChatMemoryCommit {
    # @{ Limit; Free } in bytes - the commit limit and what is left of it
    # (ChatMemStatus) - or $null: off Windows, or Windows would not say
    if ($script:ChatMemorySeam) { return (& $script:ChatMemorySeam) }   # tests
    if (-not $script:ChatqIsWindows) { return $null }
    try {
        if (-not ('ChatMemStatus' -as [type])) { Invoke-ChatCompile { Add-Type -TypeDefinition $script:ChatMemStatusCode } }
        $v = [ChatMemStatus]::Commit()
        if ($null -eq $v -or $v.Count -lt 2) { return $null }
        return @{ Limit = [double]$v[0]; Free = [double]$v[1] }
    }
    catch { return $null }
}

function Get-ChatMemorySums {
    # Each program's memory: every process's own bytes summed by its name,
    # with each process's by its pid - @{ <name> = @{ Bytes; Procs = @{
    # <pid> = bytes } } } - or $null off Windows. One walk of Windows'
    # processes.
    if ($script:ChatMemorySumsSeam) { return (& $script:ChatMemorySumsSeam) }   # tests
    if (-not $script:ChatqIsWindows) { return $null }
    $sum = @{}
    $all = if ($script:ChatMemoryProcsSeam) { @(& $script:ChatMemoryProcsSeam) } else { @([System.Diagnostics.Process]::GetProcesses()) }   # tests
    foreach ($p in @($all)) {
        try {
            $b = [double]$p.PrivateMemorySize64
            $s = $sum[$p.ProcessName]
            if (-not $s) { $s = @{ Bytes = 0.0; Procs = @{} }; $sum[$p.ProcessName] = $s }
            $s.Bytes += $b
            $s.Procs[[int]$p.Id] = $b
        }
        catch {}
        finally { $p.Dispose() }
    }
    return $sum
}

function Get-ChatOverlayProcessSums {
    # Get-ChatMemorySums at most once a minute for a context: the leak look
    # and memory's top programs read the same listing, so a minute never
    # walks Windows' processes twice, whichever of them asks first
    param($Ctx, [datetime]$Now = (Get-Date))
    if (-not ($Ctx.SumsAt -is [datetime] -and $Ctx.SumsAt -le $Now -and ($Now - $Ctx.SumsAt).TotalSeconds -lt 60)) {
        # emptied first: a walk that threw leaves no older listing under
        # this minute's time
        $Ctx.SumsAt = $Now
        $Ctx.Sums = $null
        $Ctx.Sums = Get-ChatMemorySums
    }
    return $Ctx.Sums
}

function Get-ChatMemoryTop {
    # The programs holding the most memory, the most first, from -Sums
    # (Get-ChatMemorySums), as "Code 9.8 GB". -Count of them.
    param($Sums, [int]$Count = 3)
    if ($script:ChatMemoryTopSeam) { return @(& $script:ChatMemoryTopSeam) }   # tests
    if ($Sums -isnot [hashtable]) { return @() }
    return @($Sums.GetEnumerator() | Sort-Object { [double]$_.Value.Bytes } -Descending | Select-Object -First $Count | ForEach-Object { "$($_.Key) $([Math]::Round([double]$_.Value.Bytes / 1GB, 1)) GB" })
}

function Update-ChatOverlayLeaks {
    <#
    A program growing fast, whether memory is low yet or not: on
    2026-10-19 a Word that File Explorer's preview started grew 0.25 to
    0.45 GB a minute for an hour, to 21.5 GB, until a VS Code window died
    of it - and the memory warning, which reads a level, said it once as
    the level was reached and then nothing, a program growing 6 GB in 11
    minutes looking the same as one standing still. So once a minute each
    process's bytes (Get-ChatOverlayProcessSums), by its pid and name, are
    kept, 15 minutes of them, and each is held against the newest kept at
    least 10 minutes back: grown config overlay.leakGB or more since, its
    program is growing. A process each, not a program's sum: VS Code's
    windows, the chats' claudes and a build's compilers start new
    processes of a name all day, and their sum grows 2 GB in 10 minutes
    with nothing leaking. A process not in that sample does not count - one
    just started has grown from nothing. -Act, a pass not -Peek: each
    growing program is said once in 30 minutes - a line in the log, and
    $Ctx.LeakNews for the host's tray (Show-ChatOverlayMemory). Returns the
    growing programs, the most grown first, each @{ name; grewGB; nowGB;
    pid; minutes } for its process that grew the most; 0 is never.
    #>
    param($Ctx, [datetime]$Now = (Get-Date), [switch]$Act)
    $gb = [double]$Ctx.Config.leakGB
    if ($gb -le 0) { $Ctx.LeakSamples = @(); $Ctx.Leaks = @(); return @() }
    if (-not ($Ctx.LeakAt -is [datetime] -and $Ctx.LeakAt -le $Now -and ($Now - $Ctx.LeakAt).TotalSeconds -lt 60)) {
        $Ctx.LeakAt = $Now
        $sums = Get-ChatOverlayProcessSums $Ctx $Now
        if ($sums -isnot [hashtable]) { $Ctx.LeakSamples = @(); $Ctx.Leaks = @() }
        else {
            # when the listing was taken, which memory's top programs may
            # have asked for first
            $at = $Ctx.SumsAt
            # "<pid>|<name>": a pid Windows gave again to another program
            # is a process not seen before
            $bytes = @{}
            foreach ($k in @($sums.Keys)) {
                $ps = $sums[$k].Procs
                if ($ps -is [hashtable]) { foreach ($i in @($ps.Keys)) { $bytes["$i|$k"] = [double]$ps[$i] } }
            }
            $kept = @(@($Ctx.LeakSamples) | Where-Object { $_ -and $_.At -le $at -and ($at - $_.At).TotalMinutes -le 15 })
            $old = @($kept | Where-Object { ($at - $_.At).TotalMinutes -ge 10 } | Select-Object -Last 1)[0]
            if (-not $kept.Count -or $kept[-1].At -lt $at) { $kept += @(@{ At = $at; Bytes = $bytes }) }
            $Ctx.LeakSamples = $kept
            # a program's process that grew the most, should two of its own
            $most = @{}
            if ($old) {
                foreach ($key in @($bytes.Keys)) {
                    if (-not $old.Bytes.ContainsKey($key)) { continue }
                    $d = $bytes[$key] - $old.Bytes[$key]
                    if ($d -lt $gb * 1GB) { continue }
                    $i, $n = $key -split '\|', 2
                    if ($most[$n] -and $most[$n].d -ge $d) { continue }
                    $most[$n] = @{ d = $d; b = $bytes[$key]; p = [int]$i }
                }
            }
            $grow = @(foreach ($n in @($most.Keys)) {
                    [pscustomobject]@{ name = [string]$n; grewGB = [Math]::Round($most[$n].d / 1GB, 1); nowGB = [Math]::Round($most[$n].b / 1GB, 1)
                        pid = $most[$n].p; minutes = [int][Math]::Round(($at - $old.At).TotalMinutes) }
                })
            $Ctx.Leaks = @($grow | Sort-Object grewGB -Descending)
        }
    }
    if ($Act) {
        if ($Ctx.LeakToldAt -isnot [hashtable]) { $Ctx.LeakToldAt = @{} }
        foreach ($k in @($Ctx.LeakToldAt.Keys)) { if ($Ctx.LeakToldAt[$k] -gt $Now -or ($Now - $Ctx.LeakToldAt[$k]).TotalMinutes -ge 30) { $Ctx.LeakToldAt.Remove($k) } }
        foreach ($l in @($Ctx.Leaks)) {
            if ($Ctx.LeakToldAt.ContainsKey($l.name)) { continue }
            $Ctx.LeakToldAt[$l.name] = $Now
            Write-ChatOverlayLog (Format-ChatOverlayLeakText $l) -Always
            $Ctx.LeakNews = @(@($Ctx.LeakNews) + @($l) | Where-Object { $_ })
        }
    }
    return @($Ctx.Leaks)
}

function Format-ChatOverlayLeakText {
    # one of Update-ChatOverlayLeaks' growing programs in words, for the
    # panel's note, the tray's balloon and the log: "WINWORD grew 6.1 GB in
    # 10 min, now 15.8 GB (pid 33188) - it may be leaking". Pure.
    param($Leak)
    $p = [int](Get-ChatField $Leak 'pid')
    return "$(Get-ChatField $Leak 'name') grew $(Get-ChatField $Leak 'grewGB') GB in $([int](Get-ChatField $Leak 'minutes')) min, now $(Get-ChatField $Leak 'nowGB') GB$(if ($p) { " (pid $p)" }) - it may be leaking"
}

function Get-ChatOverlayMemoryPct {
    # The header's memoryPct: the last look's percent above 85, or at any
    # level while a leak is active (the status box then needs it for its ring).
    param($Pct, [int]$LeakCount)
    if ($null -ne $Pct -and ($LeakCount -gt 0 -or $Pct -gt 85)) { return [int]$Pct }
    return $null
}

function Update-ChatOverlayMemory {
    <#
    Whether Windows' memory runs short, looked at 10 s apart at most: the
    share of the commit limit in use (Get-ChatMemoryCommit). At config
    overlay.memoryWarn percent it is low, and it stays low until under 3
    less, so a figure on the line does not come and go; 0 is never (the
    percent is still read, for MemPct, but nothing is said). While
    low, the programs holding the most are named (Get-ChatMemoryTop), a
    minute apart, from the listing the leak look takes too
    (Get-ChatOverlayProcessSums). -Act, a pass not -Peek: going low is said
    once - a line in the log, and $Ctx.MemNews for the host's tray
    (Show-ChatOverlayMemory), which is not said again within 15 minutes -
    and going back, a line.
    Returns @{ percent; freeGB; top } while low, else $null.
    #>
    param($Ctx, [datetime]$Now = (Get-Date), [switch]$Act)
    $warn = [int]$Ctx.Config.memoryWarn
    if ($Ctx.MemAt -is [datetime] -and $Ctx.MemAt -le $Now -and ($Now - $Ctx.MemAt).TotalSeconds -lt 10) { return $Ctx.MemLow }
    $Ctx.MemAt = $Now
    $was = $Ctx.MemLow
    $m = Get-ChatMemoryCommit
    if (-not $m -or [double]$m.Limit -le 0) { $Ctx.MemLow = $null; $Ctx.MemPct = $null; return $null }
    $pct = [int][Math]::Floor(100 * ([double]$m.Limit - [double]$m.Free) / [double]$m.Limit)
    $Ctx.MemPct = $pct
    # (a memoryWarn of 0 is never low: only the percent, for the status box, is read)
    if ($warn -le 0) { $Ctx.MemLow = $null; return $null }
    if ($pct -lt $(if ($was) { $warn - 3 } else { $warn })) {
        if ($Act -and $Ctx.MemSaid) { $Ctx.MemSaid = $false; Write-ChatOverlayLog "memory: back to $pct% used" -Always }
        $Ctx.MemLow = $null
        return $null
    }
    $top = if ($was -and $Ctx.MemTopAt -is [datetime] -and $Ctx.MemTopAt -le $Now -and ($Now - $Ctx.MemTopAt).TotalSeconds -lt 60) { @($was.top) }
    else { $Ctx.MemTopAt = $Now; @(try { Get-ChatMemoryTop (Get-ChatOverlayProcessSums $Ctx $Now) } catch { }) }
    $Ctx.MemLow = [pscustomobject]@{ percent = $pct; freeGB = [Math]::Round([double]$m.Free / 1GB, 1); top = @($top) }
    if ($Act -and -not $Ctx.MemSaid) {
        $Ctx.MemSaid = $true
        Write-ChatOverlayLog (Format-ChatOverlayMemoryText $Ctx.MemLow) -Always
        if (-not ($Ctx.MemToldAt -is [datetime] -and $Ctx.MemToldAt -le $Now -and ($Now - $Ctx.MemToldAt).TotalMinutes -lt 15)) {
            $Ctx.MemNews = $Ctx.MemLow
            $Ctx.MemToldAt = $Now
        }
    }
    return $Ctx.MemLow
}

function Format-ChatOverlayMemoryText {
    # Update-ChatOverlayMemory's answer in words, for the panel's note, the
    # tray's balloon and the log: "memory low: 96% used, 1.2 GB left - most:
    # Code 9.8 GB, claude 3.1 GB". Pure.
    param($Memory)
    $t = "memory low: $([int](Get-ChatField $Memory 'percent'))% used, $(Get-ChatField $Memory 'freeGB') GB left"
    $top = @(@(Get-ChatField $Memory 'top') | Where-Object { $_ })
    if ($top.Count) { $t += " - most: $($top -join ', ')" }
    return $t
}

#endregion

#region overlay: the peek step --------------------------------------------------
# The overlay's PowerShell steps (native/SPEC.md 3.9): what the native
# collector starts, as src/overlay-step.ps1, for a piece of the look still
# written in PowerShell. H1 has the shadow's peek look alone.

function Get-ChatOverlayPeekCutOffs {
    <#
    The cut-off rows Invoke-ChatOverlayCycle's look would show now - its
    CutOff, the 12 hours' keep and all - worked out and nothing written: no
    marker pruned (Read-ChatqAskState -NoPrune), no host-work note kept (no
    -Prune), no crash continue, no log line. -Carry: the look's caches,
    CutCache and RestartCache, kept by the caller from one look to the
    next. -Procs: the claude and node processes by pid, in place of
    Get-Process. Empty while config cutOff is off, as the cycle's CutOff is.
    #>
    param([hashtable]$Carry, [hashtable]$Procs, [datetime]$Now = (Get-Date))
    $cfg = Get-ChatOverlayConfig
    if (-not $cfg.cutOff) { return @() }
    foreach ($n in 'CutCache', 'RestartCache') { if ($Carry[$n] -isnot [hashtable]) { $Carry[$n] = @{} } }
    $entries = @(Read-ChatqSessionRegistry (Join-Path $script:ChatClaudeHome 'sessions') @{})
    $alive = @($entries | Where-Object { $_.SessionId -and (Test-ChatqSessionAlive $_ $Procs) })
    $live = @($alive | Where-Object { -not $_.Kind -or $_.Kind -eq 'interactive' })
    $jobs = @(Get-ChatqJobs | Where-Object { $_.state -in 'queued', 'running', 'needs-input' })
    $working = @($live | Where-Object { $_.Status -in 'busy', 'waiting' } | ForEach-Object { [string]$_.SessionId })
    $scan = @(Get-ChatqCutOffChats @() -Hours 168 -Cache $Carry.CutCache -Skip $working)
    $asked = Read-ChatqAskState -NoPrune
    $restart = @(Get-ChatRestartCutOffs -Live $alive -Asked $asked -Jobs $jobs -Cache $Carry.RestartCache -Pending @{} -Now $Now)
    $keep = $Now.AddHours(-12)
    return @(
        $scan | Where-Object { $_ -and (($_.ResetsAt -and $_.ResetsAt -gt $keep) -or ($_.At -and $_.At -gt $keep)) }
        $restart | Where-Object { $_ -and $_.At -and $_.At -gt $keep }
    )
}

function ConvertTo-ChatOverlayStepTime {
    # a time as a step sends it: the snapshot's epoch ms (ConvertTo-ChatOverlayMs)
    # as an ISO UTC string, which every edition reads back the same
    param($When)
    $ms = ConvertTo-ChatOverlayMs $When
    if ($null -eq $ms) { return $null }
    return [DateTimeOffset]::FromUnixTimeMilliseconds($ms).UtcDateTime.ToString('o')
}

function Invoke-ChatOverlayStep {
    <#
    One overlay step's op (native/SPEC.md 3.9), from src/overlay-step.ps1:
    In read - {v, op, version, hostPid, args} - the op run, and Out written,
    {v, ok, error, w, result}, times as ISO strings. A missing In, another v
    or an op not known is 'bad step input'; a version not this script's is
    said in error, and nothing is run. The parent is checked before and
    after the op (ChatqStepParent): with the collector gone, the step ends
    itself at once.
      ping   {version}
      look   (args.peek, which H1 always sends) the peek look's cut-off
             rows (Get-ChatOverlayPeekCutOffs) and the compiles and WMI
             queries it was refused (src/overlay-step.ps1), its caches kept
             in data/native/overlay-carry-look.clixml from one look to the
             next, tagged with the version and dropped under another
      delete, archive, reload-answer, config, card, auto-on, auto-ask, auto-off,
      auto-notice, crash-on, crash-off, answered-jobs, auto-chip,
      live-alert, phone-extras, act-look, look-queue, ask-answer, ask-phone, ask-watch,
      startup, console-index, console-send, console-job, console-auto, saver-plugin
             the Rust host's acting verbs and its own acts: -Act's, the step's load having
             the parts they reach (src/overlay-step.ps1 names it
             Invoke-ChatOverlayActStep), given the op and args; {done, say,
             request}. With no -Act, 'bad step input'. saver-plugin is the token
             saver switch's (docs/maintenance-spec.md 8.4, decided as Q12 in 11.3),
             run by native/overlay/src/maint/hook/saver.rs
    #>
    param([string]$In, [string]$Out, [scriptblock]$Act)
    $r = [ordered]@{ v = 1; ok = $false; error = 'bad step input'; w = $null; result = $null }
    $q = Read-ChatqJson $In
    $op = if ($q) { ConvertFrom-ChatqStepText $q.op } else { $null }
    $acts = 'delete', 'archive', 'reload-answer', 'config', 'auto-on', 'auto-ask', 'auto-off', 'auto-notice', 'crash-on', 'crash-off', 'answered-jobs', 'auto-chip', 'live-alert', 'phone-extras', 'act-look', 'look-queue', 'ask-answer', 'ask-phone', 'ask-watch', 'startup', 'console-index', 'console-send', 'console-job', 'console-auto', 'saver-plugin'
    if (-not $q -or (Get-ChatqNativeInt $q.v) -ne 1 -or $op -isnot [string] -or ($op -cnotin 'ping', 'look' -and ($op -cnotin $acts -or -not $Act))) {
        Save-ChatqText $Out ($r | ConvertTo-Json -Depth 6); return
    }
    $want = [string](ConvertFrom-ChatqStepText $q.version)
    if ($want -cne $script:ChatVersion) {
        $r.error = "version $script:ChatVersion is not $want"
        Save-ChatqText $Out ($r | ConvertTo-Json -Depth 6); return
    }
    if ($script:ChatqStepParent -and -not (& $script:ChatqStepParent)) { Stop-Process -Id $PID -Force }
    $a = $q.args
    $r.error = $null
    $res = $null
    $carry = $null
    try {
        switch -CaseSensitive ($op) {
            'ping' { $res = [ordered]@{ version = $script:ChatVersion } }
            'look' {
                $carry = Import-ChatOverlayStepCarry 'look'
                $procs = @{}
                foreach ($p in @($a.procs)) {
                    if (-not $p) { continue }
                    $start = ConvertTo-ChatqDate (ConvertFrom-ChatqStepText $p.start)
                    $procs[[int]$p.pid] = [pscustomobject]@{ Id = [int]$p.pid; ProcessName = [string]$p.name; StartTime = $(if ($start) { $start.ToLocalTime() } else { $null }) }
                }
                $rows = @(Get-ChatOverlayPeekCutOffs -Carry $carry -Procs $procs)
                $refused = $script:ChatOverlayStepRefused
                $res = [ordered]@{
                    cutOff   = @($rows | ForEach-Object {
                            [ordered]@{
                                id = [string]$_.Id; title = [string]$_.Title; why = [string]$_.Why
                                resetsAt = ConvertTo-ChatOverlayStepTime $_.ResetsAt; at = ConvertTo-ChatOverlayStepTime $_.At
                                cwd = [string]$_.Cwd; path = [string]$_.Path; cause = [string](Get-ChatField $_ 'Cause')
                            }
                        })
                    compiles = $(if ($refused) { [int]$refused.compiles } else { 0 })
                    wmi      = $(if ($refused) { [int]$refused.wmi } else { 0 })
                }
            }
            default { $res = & $Act $op $a }
        }
        $r.ok = $true
    }
    catch { $r.error = "$($_.Exception.Message) @ $(($_.ScriptStackTrace -split "`r?`n")[0])" }
    if ($script:ChatqStepParent -and -not (& $script:ChatqStepParent)) { Stop-Process -Id $PID -Force }
    if ($carry) { Export-ChatOverlayStepCarry 'look' $carry }
    if ($r.ok) { $r.result = $res }
    Save-ChatqText $Out ($r | ConvertTo-Json -Depth 6)
}

function Import-ChatOverlayStepCarry {
    # data/native/overlay-carry-<Name>.clixml's caches, by name, as
    # Export-ChatOverlayStepCarry kept them; none - none kept, one that will
    # not read, or one another version kept - is an empty set, to start again
    param([string]$Name)
    $out = @{}
    $p = Get-ChatqNativeFile "overlay-carry-$Name.clixml"
    if (-not [System.IO.File]::Exists($p)) { return $out }
    $c = try { Import-Clixml -LiteralPath $p } catch { $null }
    if ($c -isnot [hashtable] -or [string]$c['Version'] -cne $script:ChatVersion -or $c['Caches'] -isnot [hashtable]) { return $out }
    foreach ($k in @($c['Caches'].Keys)) {
        $v = try { ConvertFrom-ChatqCarryValue $c['Caches'][$k] } catch { $null }
        if ($v -is [hashtable]) { $out[$k] = $v }
    }
    return $out
}

function Export-ChatOverlayStepCarry {
    # the caches into data/native/overlay-carry-<Name>.clixml with this
    # version, for the next step; one of a type the carry does not know is
    # left out, to start again
    param([string]$Name, [hashtable]$Caches)
    $keep = @{}
    foreach ($k in @($Caches.Keys)) { try { $keep[$k] = ConvertTo-ChatqCarryValue $Caches[$k] } catch {} }
    try {
        New-ChatqDir (Join-Path $script:ChatqData 'native')
        Export-Clixml -LiteralPath (Get-ChatqNativeFile "overlay-carry-$Name.clixml") -InputObject @{ Version = $script:ChatVersion; Caches = $keep } -Depth 64
    }
    catch {}
}

#endregion
