Section 'overlay host: the verbs its panel sends and the collector'
# src/overlay-host.ps1: what an overlay host does whatever draws its panel
# (the Rust host's launch, Start-ChatOverlayProcess, loads these parts). The
# usage endpoint, the watcher's start and the sign-in stand in; every file it
# writes is put back.
# The state a panel verb runs on (Invoke-ChatOverlayPanelVerb: its events and
# its context) is what the PowerShell headless host kept, before the WPF
# console's process was removed; the Rust host's acting step builds the same
# shape inline (Invoke-ChatOverlayActStep). Kept here, as the tests' own, so
# the verbs are tried on it.
$hsStateFn = @'
function New-ChatOverlayHeadlessState {
    # what the retired headless host kept: the names the
    # moved news functions read off a WPF host's,
    # and its own
    $now = Get-Date
    @{
        Ctx = $null; Tray = $null; Menu = @{}; Closing = $false
        BalloonKind = $null; BalloonKeys = @(); AskRequest = $null; AskMenuKeys = @()
        Events = [System.Collections.Generic.List[object]]::new(); EventBase = (ConvertTo-ChatOverlayMs $now); EventN = 0; Snap = $null
        # the console's own process keeps this state too, Standalone: its
        # window (Console), its waits' timer (ConWake)
        Standalone = $false; Console = $null; ConWake = $null
    }
}
'@
. ([scriptblock]::Create($hsStateFn))
$hsWas = @{ Usage = $script:ChatOverlayUsageSeam; Spawn = $script:ChatqSpawn; SignIn = $script:ChatqSignInSeam; OvSpawn = $script:ChatOverlaySpawn
    LiveFn = ${function:Get-ChatqLiveSessions}; RmFn = ${function:Remove-ChatSessionById}; AnsFn = ${function:Write-ChatReloadAnswer}
    Copilot = $script:ChatOverlayCopilotSeam; Codex = $script:ChatOverlayCodexUsageSeam; Agy = $script:ChatOverlayAgyUsageSeam }
$hsFiles = @{}
foreach ($p in $script:ChatOverlayStatePath, $script:ChatOverlayUiPath, $script:ChatOverlayPath, $script:ChatOverlayCardPath) { $hsFiles[$p] = Read-TestFile $p }
$script:ChatOverlayUsageSeam = { @{ Ok = $true; Status = 200; Windows = @([pscustomobject]@{ Label = '5h'; Percent = 10; ResetsAt = (Get-Date).AddHours(3); Severity = 'normal' }) } }
$script:ChatqSpawn = { $true }
$script:ChatqSignInSeam = { [int64]1700000000000 }
$script:ChatOverlaySpawn = { $true }
try {
    Remove-Item -LiteralPath $script:ChatOverlayUiPath -Force -EA SilentlyContinue
    # a balloon, on a host's state, is an event for its panel
    $hsH = New-ChatOverlayHeadlessState
    $hsH.Ctx = New-ChatOverlayContext
    Show-ChatOverlayBalloon $hsH 'two chats can continue' -Title 'Mk.5 - the 5h reset' -Kind ask -Keys @('k1', '', 'k2') -Ms 10000
    $hsE = @($hsH.Events)
    Check 'a balloon on a host''s state: one event, its title, text, click and keys' (
        $hsE.Count -eq 1 -and $hsE[0].kind -eq 'balloon' -and $hsE[0].title -eq 'Mk.5 - the 5h reset' -and $hsE[0].click -eq 'ask' -and
        (@($hsE[0].keys) -join ',') -eq 'k1,k2' -and $hsE[0].id -eq "$($hsH.EventBase)-1" -and $hsH.BalloonKind -eq 'ask') "$($hsE | ConvertTo-Json -Compress)"

    # the snapshot carries them, and a spin, only for a context that holds events
    $hsCx = New-ChatOverlayContext
    $hsCx.Events = $hsH.Events
    $hsSnap = Invoke-ChatOverlayCycle $hsCx -Peek
    $hsBack = (ConvertTo-Json $hsSnap -Depth 6 -Compress) | ConvertFrom-Json
    $hsText = ConvertTo-Json $hsSnap -Depth 6 -Compress -WarningAction SilentlyContinue
    Check 'and nothing in the sandbox''s snapshot goes past Depth 6: no value written as its .NET name' (
        $hsText -notmatch '"@\{' -and $hsText -notmatch 'System\.Collections\.') "$($hsText.Length) chars"
    $hsPlain = Invoke-ChatOverlayCycle (New-ChatOverlayContext) -Peek
    Check 'the headless snapshot: events and ui.spin, whole through Depth 6; a plain one has neither' (
        @($hsBack.events).Count -eq 1 -and (@($hsBack.events[0].keys) -join ',') -eq 'k1,k2' -and $hsBack.ui.spin -is [bool] -and
        -not $hsPlain.PSObject.Properties['events'] -and -not $hsPlain.PSObject.Properties['ui']) "$(ConvertTo-Json $hsBack.events -Compress -Depth 4)"

    # the host's own verbs stay out of the commands its panel reads; the
    # WPF and macOS hosts' snapshots keep them
    Send-ChatOverlayCommand 'close'
    Send-ChatOverlayCommand 'phone'
    Send-ChatOverlayCommand 'lock'
    $hsCxV = New-ChatOverlayContext
    $hsCxV.Events = [System.Collections.Generic.List[object]]::new()
    $hsSv = Invoke-ChatOverlayCycle $hsCxV
    Send-ChatOverlayCommand 'close'
    $hsSp = Invoke-ChatOverlayCycle (New-ChatOverlayContext)
    Check 'close and phone are the headless host''s, not in its panel''s commands; lock is; a plain context keeps close' (
        (@($hsSv.commands | ForEach-Object { $_.verb }) -join ',') -eq 'lock' -and (@($hsSp.commands | ForEach-Object { $_.verb }) -join ',') -eq 'close') "$(@($hsSv.commands | ForEach-Object { $_.verb }) -join ',') / $(@($hsSp.commands | ForEach-Object { $_.verb }) -join ',')"

    # a command between passes starts the next at once (-WakeMs)
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
    $script:HsPass = 0
    $hsSw = [System.Diagnostics.Stopwatch]::StartNew()
    $hsWake = Invoke-ChatOverlayCollectLoop (New-ChatOverlayContext) -IntervalMs 6000 -MaxCycles 2 -WakeMs 50 -OnCycle {
        param($s) $script:HsPass++; if ($script:HsPass -eq 1) { Send-ChatOverlayCommand 'lock' } }
    $hsMs = $hsSw.ElapsedMilliseconds
    Check 'the collector loop with -WakeMs: a command come in between passes starts the next at once, not after the interval' ($hsWake -eq 'max' -and $hsMs -lt 5000) "$hsWake $hsMs ms"
    # an overlay-cmd no pass can take (held open, no sharing) wakes no wait:
    # the passes keep their interval, said once in overlay.log, and once it
    # is let go the next pass takes it
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
    Send-ChatOverlayCommand 'lock'
    foreach ($k in @($script:ChatOverlayLogSeen.Keys)) { if ("$k" -like 'overlay-cmd cannot be taken*') { $script:ChatOverlayLogSeen.Remove($k) } }
    $hsStuckLog = { @([System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'overlay.log'), $utf8) | Where-Object { $_ -like '*overlay-cmd cannot be taken - tried again each pass:*' }).Count }
    $hsStuck0 = & $hsStuckLog
    $hsHeld = [System.IO.File]::Open($script:ChatOverlayCmdPath, 'Open', 'ReadWrite', 'None')
    try {
        $hsSw = [System.Diagnostics.Stopwatch]::StartNew()
        $hsWakeL = Invoke-ChatOverlayCollectLoop (New-ChatOverlayContext) -IntervalMs 1500 -MaxCycles 3 -WakeMs 50
        $hsLockMs = $hsSw.ElapsedMilliseconds
        $hsWaitL = Test-ChatOverlayCmdWaiting
    }
    finally { $hsHeld.Dispose() }
    $hsStuckN = (& $hsStuckLog) - $hsStuck0
    $hsTaken = @(Receive-ChatOverlayCommands)
    Check 'an overlay-cmd no pass can take: no wait wakes for it, the passes keep their interval, said once; let go, the next pass takes it' (
        $hsWakeL -eq 'max' -and $hsLockMs -ge 2800 -and -not $hsWaitL -and $hsStuckN -eq 1 -and ($hsTaken -join ',') -eq 'lock' -and
        -not $script:ChatOverlayCmdStuck -and -not (Test-Path -LiteralPath $script:ChatOverlayCmdPath)) "$hsWakeL $hsLockMs ms / waiting $hsWaitL / said $hsStuckN / $($hsTaken -join ',')"

    # the Rust host's exe (Get-ChatOverlayPanelExe): staged beside the script
    # as chatqd is, under the version the script on disk says, and only
    # there - a checkout's own cargo build under native/overlay/target is
    # never picked, however new. None is '', and Start-ChatOverlayProcess
    # says why (Get-ChatOverlayPanelMissing).
    $hsCb = @{ Root = $script:ChatRoot; Win = $script:ChatqIsWindows }
    $hsVer = Get-ChatOverlayPanelVersion
    $hsCbRoot = Join-Path $script:ChatqData 'panel-build'
    $hsCbExe = [System.IO.Path]::Combine($hsCbRoot, 'bin', $hsVer, 'x86_64-pc-windows-msvc', 'chatq-overlay.exe')
    $hsCbBuild = [System.IO.Path]::Combine($hsCbRoot, 'native', 'overlay', 'target', 'x86_64-pc-windows-msvc', 'release', 'chatq-overlay.exe')
    try {
        $script:ChatqIsWindows = $true
        $script:ChatRoot = $hsCbRoot
        $hsCbNone = Get-ChatOverlayPanelExe
        # a checkout with a cargo build and nothing staged: none, and the Fix
        # is stage.ps1; the build is no fallback
        New-ChatqDir (Split-Path -Parent $hsCbBuild)
        [System.IO.File]::WriteAllBytes($hsCbBuild, [byte[]]@(1))
        [System.IO.File]::WriteAllText((Join-Path $hsCbRoot 'native\overlay\Cargo.toml'), '')
        $hsCbBuildOnly = Get-ChatOverlayPanelExe
        $hsCbRepoMiss = Get-ChatOverlayPanelMissing $hsVer
        # staged for this version: it, whatever the build's age
        New-ChatqDir (Split-Path -Parent $hsCbExe)
        [System.IO.File]::WriteAllBytes($hsCbExe, [byte[]]@())
        [System.IO.File]::SetLastWriteTimeUtc($hsCbExe, [datetime]::UtcNow.AddMinutes(1))
        $hsCbBin = Get-ChatOverlayPanelExe
        [System.IO.File]::SetLastWriteTimeUtc($hsCbBuild, [datetime]::UtcNow.AddMinutes(5))
        $hsCbBinNewerBuild = Get-ChatOverlayPanelExe
        # none staged for this version, a hand-staged bin/ of the version
        # before: none
        Remove-Item -LiteralPath (Join-Path $hsCbRoot "bin\$hsVer") -Recurse -Force
        $hsCbOldBin = Join-Path $hsCbRoot 'bin\0.0.1\x86_64-pc-windows-msvc\chatq-overlay.exe'
        New-ChatqDir (Split-Path -Parent $hsCbOldBin)
        [System.IO.File]::WriteAllBytes($hsCbOldBin, [byte[]]@())
        $hsCbOldBinGot = Get-ChatOverlayPanelExe
        $hsCbOldBinMiss = Get-ChatOverlayPanelMissing $hsVer
        # another version's bin/ alone, no checkout: said, with where to put one
        Remove-Item -LiteralPath (Join-Path $hsCbRoot 'native') -Recurse -Force
        $hsCbBinOnly = Get-ChatOverlayPanelMissing $hsVer
        # a zip root: no bin/, no build
        Remove-Item -LiteralPath (Join-Path $hsCbRoot 'bin') -Recurse -Force
        $hsCbZip = Get-ChatOverlayPanelExe
        $hsCbZipMiss = Get-ChatOverlayPanelMissing $hsVer
        # not Windows: none, whatever is staged
        New-ChatqDir (Split-Path -Parent $hsCbExe)
        [System.IO.File]::WriteAllBytes($hsCbExe, [byte[]]@())
        $script:ChatqIsWindows = $false
        $hsCbMac = Get-ChatOverlayPanelExe
    }
    finally {
        $script:ChatRoot = $hsCb.Root
        $script:ChatqIsWindows = $hsCb.Win
        Remove-Item -LiteralPath $hsCbRoot -Recurse -Force -EA SilentlyContinue
    }
    Check 'a git checkout with a cargo build under native/overlay/target and nothing staged: none - the build is never picked; the Fix is native\stage.ps1' (
        $hsCbNone -eq '' -and $hsCbBuildOnly -eq '' -and
        $hsCbRepoMiss.Fix -eq "build and stage it from $hsCbRoot`: powershell -File native\stage.ps1" -and $hsCbRepoMiss.Log -like "no overlay for $hsVer - * is not there - build and stage it from *") "'$hsCbNone' '$hsCbBuildOnly' / $($hsCbRepoMiss.Log)"
    Check 'bin/<version> staged: it, also when a cargo build is newer' (
        $hsCbBin -eq $hsCbExe -and $hsCbBinNewerBuild -eq $hsCbExe) "'$hsCbBin' '$hsCbBinNewerBuild'"
    Check 'a hand-staged bin/ of the version before, none for this one: none, and the log line says what bin has' (
        $hsCbOldBinGot -eq '' -and $hsCbOldBinMiss.Log -like "no overlay for $hsVer - * is not there and bin has 0.0.1 - build and stage it from $hsCbRoot`: powershell -File native\stage.ps1") "'$hsCbOldBinGot' / $($hsCbOldBinMiss.Log)"
    Check 'another version''s bin/ alone, no checkout: said, with where to put one; a zip root - no bin/, no build - says only that; not Windows, none' (
        $hsCbBinOnly.Log -like "no overlay for $hsVer - * is not there and bin has 0.0.1 - install the VS Code extension, or put chatq-overlay.exe at *" -and
        $hsCbBinOnly.Fix -like 'install the VS Code extension, or put chatq-overlay.exe at *' -and
        $hsCbZip -eq '' -and $hsCbZipMiss.Log -like "no overlay for $hsVer - * is not there - install the VS Code extension*" -and $hsCbZipMiss.Log -notlike '* and *' -and
        $hsCbMac -eq '') "$($hsCbBinOnly.Log) / '$hsCbZip' / $($hsCbZipMiss.Log) / '$hsCbMac'"

    # a verb's words: only the ones its verb takes, one space apart; a line
    # whose words do not fit is dropped whole
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
    foreach ($l in 'opened s:abc-1 0', 'opened  s:abc-1   -25 ', 'delete s:abc-1', 'card recent:x.y', 'reload-answer 12:r1 reload',
        'reload-answer 12:r1 now', 'delete s:a b', 'show now', 'ask-go k1,k2', 'opened s:abc 123456', 'card s:a"b', 'delete S:abc') { Send-ChatOverlayCommand $l }
    $hsRx = @(Receive-ChatOverlayCommands)
    Check 'the panel''s verbs keep their words, one space apart; words another verb takes, or that do not fit, drop the line' (
        ($hsRx -join '|') -eq 'opened s:abc-1 0|opened s:abc-1 -25|delete s:abc-1|card recent:x.y|reload-answer 12:r1 reload|ask-go k1,k2|delete S:abc') ($hsRx -join '|')
    Check 'Test-ChatOverlayVerbArg: each verb its own words, case and all' (
        (Test-ChatOverlayVerbArg 'card' 'j:q-1') -and -not (Test-ChatOverlayVerbArg 'card' '') -and -not (Test-ChatOverlayVerbArg 'Card' 's:a') -and
        -not (Test-ChatOverlayVerbArg 'opened' 's:a x') -and -not (Test-ChatOverlayVerbArg 'reload-answer' '12:r1 Reload') -and
        -not (Test-ChatOverlayVerbArg 'lock' 'now') -and (Test-ChatOverlayVerbArg 'ask-leave' 'k1')) ''

    # and they stay out of every host's panel commands
    Send-ChatOverlayCommand 'card s:x'
    Send-ChatOverlayCommand 'lock'
    $hsCk = New-ChatOverlayContext
    $hsSk = Invoke-ChatOverlayCycle $hsCk
    Check 'a panel''s verb reaches the host (Verbs), never a panel''s commands' (
        (@($hsSk.commands | ForEach-Object { $_.verb }) -join ',') -eq 'lock' -and @($hsCk.Verbs) -contains 'card s:x') "$(@($hsSk.commands | ForEach-Object { $_.verb }) -join ',') / $(@($hsCk.Verbs) -join ',')"

    # the verbs carried out (Invoke-ChatOverlayPanelVerb), what is outside
    # the host stood in for, and each says its outcome back as a said event
    ${function:Get-ChatqLiveSessions} = { @() }
    ${function:Remove-ChatSessionById} = { param($SessionId, $Cwd, $Title, $ConfigDir, $Live, [switch]$Archive) if ($Archive) { $script:HsArcLog += $SessionId; @{ Done = $true; Say = "Archived '$Title'." } } else { $script:HsRmLog += $SessionId; @{ Done = $true; Say = "Deleted '$Title'." } } }
    ${function:Write-ChatReloadAnswer} = { param($HostPid, $Id, $Answer) $script:HsAnsLog += "$HostPid/$Id/$Answer" }
    $script:HsRmLog = @()
    $script:HsArcLog = @()
    $script:HsAnsLog = @()
    $hsV = New-ChatOverlayHeadlessState
    $hsV.Ctx = New-ChatOverlayContext
    $hsV.Ctx.Unread = @{ abc = $true; def = $true }
    # the recent list and its file listing just read: a delete makes both due
    $hsV.Ctx.RecentAt = Get-Date
    $hsV.Ctx.RecentListAt = Get-Date
    $hsV.Ctx.Reloads = @([pscustomobject]@{ pid = 12; id = 'r1'; window = 'proj - VS Code' })
    $hsRow = { param($Sid, $St, $Where) [pscustomobject]@{ key = "s:$Sid"; kind = 'session'; status = $St; where = $Where; sessionId = $Sid; title = "chat $Sid"; cwd = 'C:\w\proj' } }
    $hsVs = [pscustomobject]@{ rows = @((& $hsRow 'abc' 'idle' 'vscode'), (& $hsRow 'busy1' 'busy' 'vscode')); recent = @((& $hsRow 'def' 'recent' '')); recentMore = @() }
    $hsV.Snap = [pscustomobject]@{ rows = @((& $hsRow 'old' 'idle' 'vscode')); recent = @(); recentMore = @() }
    $hsVr = @(
        (Invoke-ChatOverlayPanelVerb $hsV 'opened s:abc 0' $hsVs),
        (Invoke-ChatOverlayPanelVerb $hsV 'opened s:old 15' $hsVs),
        (Invoke-ChatOverlayPanelVerb $hsV 'delete s:def' $hsVs),
        (Invoke-ChatOverlayPanelVerb $hsV 'delete s:busy1' $hsVs),
        (Invoke-ChatOverlayPanelVerb $hsV 'delete s:gone' $hsVs),
        (Invoke-ChatOverlayPanelVerb $hsV 'reload-answer 12:r1 later' $hsVs),
        (Invoke-ChatOverlayPanelVerb $hsV 'reload-answer 99:r1 reload' $hsVs),
        (Invoke-ChatOverlayPanelVerb $hsV 'card s:abc' $hsVs))
    $hsSaid = @($hsV.Events | Where-Object { $_.kind -eq 'said' })
    $hsBal = @($hsV.Events | Where-Object { $_.kind -eq 'balloon' } | ForEach-Object { $_.text })
    $hsSaidText = @($hsSaid | ForEach-Object { "$($_.about)=$($_.said)/$($_.tone)/$($_.ms)" })
    Check 'opened: the unread dot gone on 0, the said marker on its row; 15 a balloon and a warning, its row found in the pass before' (
        $hsVr[0] -and $hsVr[1] -and -not $hsV.Ctx.Unread.ContainsKey('abc') -and $hsSaid[0].text -eq "now tracking 'chat abc'" -and
        $hsSaidText[0] -eq 's:abc=done/dim/5000' -and $hsSaidText[1] -eq 's:old=done/warn/20000' -and $hsSaid[1].text -like "'chat old' - A queued prompt*" -and
        $hsBal[0] -like 'A queued prompt is running*') "$($hsSaidText -join ' ') / $($hsBal -join ' | ')"
    Check 'delete: a Recent row deleted, its dot gone, said on the panel, no balloon; one at work, or gone from the panel, kept with a warning' (
        $hsVr[2] -and $hsVr[3] -and $hsVr[4] -and ($script:HsRmLog -join ',') -eq 'def' -and -not $hsV.Ctx.Unread.ContainsKey('def') -and
        $hsV.Ctx.RecentAt -eq [datetime]::MinValue -and $hsV.Ctx.RecentListAt -eq [datetime]::MinValue -and -not @($hsBal | Where-Object { $_ -like '*delete*' }) -and
        $hsSaidText[2] -eq 's:def=delete/dim/5000' -and $hsSaidText[3] -eq 's:busy1=delete/warn/20000' -and $hsSaid[3].text -like 'Nothing deleted - not while*' -and
        $hsSaidText[4] -eq 's:gone=delete/warn/20000' -and $hsSaid[4].text -like '*not on the panel any more.') "$($hsSaidText -join ' ') / $($script:HsRmLog -join ',')"
    Check 'reload-answer: the window''s ask answered and left out; one no window has now is not' (
        $hsVr[5] -and -not $hsVr[6] -and ($script:HsAnsLog -join ',') -eq '12/r1/later' -and $hsV.Ctx.ReloadAnswered.ContainsKey('12:r1') -and
        $hsSaidText[5] -eq 'reload:12=reload/dim/6000' -and $hsSaid[5].text -eq 'left for later - the notice is still in proj - VS Code' -and $hsSaid.Count -eq 6) "$($hsSaidText -join ' ') / $($script:HsAnsLog -join ',')"
    # archive: the same verb on its own state, in archive's words and kind
    $hsA = New-ChatOverlayHeadlessState
    $hsA.Ctx = New-ChatOverlayContext
    $hsA.Ctx.Unread = @{ def = $true }
    $hsA.Ctx.RecentAt = Get-Date
    $hsA.Ctx.RecentListAt = Get-Date
    $hsAr = @(
        (Invoke-ChatOverlayPanelVerb $hsA 'archive s:def' $hsVs),
        (Invoke-ChatOverlayPanelVerb $hsA 'archive s:busy1' $hsVs),
        (Invoke-ChatOverlayPanelVerb $hsA 'archive s:gone' $hsVs),
        (Invoke-ChatOverlayPanelVerb $hsA 'Archive s:def' $hsVs))
    $hsASaid = @($hsA.Events | Where-Object { $_.kind -eq 'said' })
    $hsASaidText = @($hsASaid | ForEach-Object { "$($_.about)=$($_.said)/$($_.tone)/$($_.ms)" })
    Check 'archive: a Recent row archived, its dot gone and the balloon said in archive''s words; one at work, or gone from the panel, kept with a warning; the first word as written' (
        $hsAr[0] -and $hsAr[1] -and $hsAr[2] -and -not $hsAr[3] -and ($script:HsArcLog -join ',') -eq 'def' -and ($script:HsRmLog -join ',') -eq 'def' -and
        -not $hsA.Ctx.Unread.ContainsKey('def') -and $hsA.Ctx.RecentAt -eq [datetime]::MinValue -and $hsA.Ctx.RecentListAt -eq [datetime]::MinValue -and
        @($hsA.Events | Where-Object { $_.kind -eq 'balloon' } | ForEach-Object { $_.text }) -contains "Archived 'chat def'." -and
        $hsASaidText[0] -eq 's:def=archive/dim/5000' -and $hsASaidText[1] -eq 's:busy1=archive/warn/20000' -and $hsASaid[1].text -like 'Nothing archived - not while*' -and
        $hsASaidText[2] -eq 's:gone=archive/warn/20000' -and $hsASaid[2].text -eq 'Nothing archived - that chat is not on the panel any more.' -and $hsASaid.Count -eq 3) "$($hsASaidText -join ' ') / $($script:HsArcLog -join ',')"
    $hsCard = Read-ChatqJson $script:ChatOverlayCardPath
    Check 'card: the row''s hover card written to card.json, with its key; nothing said' (
        -not $hsVr[7] -and $hsCard.key -eq 's:abc' -and $hsCard.model -and [string](Get-ChatField $hsCard.model 'Title') -eq 'chat abc' -and [int64]$hsCard.at -gt 0) "$(ConvertTo-Json $hsCard -Compress -Depth 6)"

    # the native panel's newer words: an open's look for its window,
    # the panel's own ends, a setting of its box, the chip's auto-continue
    $hsKeepCfg = ${function:Set-ChatOverlayConfig}
    $hsKeepAuto = ${function:Invoke-ChatOverlayAutoChip}
    $hsKeepGet = ${function:Get-ChatOverlayConfig}
    ${function:Get-ChatOverlayConfig} = { @{} }
    ${function:Set-ChatOverlayConfig} = { param([hashtable]$Values) $script:HsCfgLog += @($Values.Keys | ForEach-Object { "$_=$($Values[$_])" }) }
    ${function:Invoke-ChatOverlayAutoChip} = { param($H, $Row, [string]$Act) $script:HsAutoLog += "$($Row.key)/$Act" }
    $script:HsCfgLog = @()
    $script:HsAutoLog = @()
    $hsW = New-ChatOverlayHeadlessState
    $hsW.Ctx = New-ChatOverlayContext
    $hsW.Ctx.Unread = @{ abc = $true }
    try {
        $hsWr = @(
            (Invoke-ChatOverlayPanelVerb $hsW 'opened s:abc 25 front' $hsVs),
            (Invoke-ChatOverlayPanelVerb $hsW 'opened s:abc 0 behind' $hsVs),
            (Invoke-ChatOverlayPanelVerb $hsW 'opened s:abc late' $hsVs),
            (Invoke-ChatOverlayPanelVerb $hsW 'opened s:abc nostart' $hsVs),
            (Invoke-ChatOverlayPanelVerb $hsW 'config opacity 0.256' $hsVs),
            (Invoke-ChatOverlayPanelVerb $hsW 'config maxRows 44' $hsVs),
            (Invoke-ChatOverlayPanelVerb $hsW 'config theme light' $hsVs),
            (Invoke-ChatOverlayPanelVerb $hsW 'auto-chip s:abc dont' $hsVs),
            (Invoke-ChatOverlayPanelVerb $hsW 'auto-chip s:gone continue' $hsVs))
    }
    finally {
        ${function:Set-ChatOverlayConfig} = $hsKeepCfg
        ${function:Invoke-ChatOverlayAutoChip} = $hsKeepAuto
        ${function:Get-ChatOverlayConfig} = $hsKeepGet
    }
    $hsWs = @($hsW.Events | Where-Object { $_.kind -eq 'said' } | ForEach-Object { "$($_.said)/$($_.tone)" })
    $hsWb = @($hsW.Events | Where-Object { $_.kind -eq 'balloon' } | ForEach-Object { $_.text })
    Check 'opened with a look: 25 in front says 0''s words, 0 left behind says them too (no warning); late and nostart said, late a balloon too' (
        ($hsWr[0..3] -notcontains $false) -and -not $hsW.Ctx.Unread.ContainsKey('abc') -and
        ($hsWs[0..3] -join ',') -eq 'done/dim,done/dim,late/warn,nostart/warn' -and $hsWb.Count -eq 1 -and $hsWb[0] -like 'The open got no answer in 60 s*') "$($hsWs -join ',') / $($hsWb -join ' | ')"
    Check 'config: the box''s settings saved, in range; auto-chip: the chip''s answer for a row it has, none for one gone' (
        ($script:HsCfgLog -join ',') -eq 'opacity=0.3,maxRows=30,theme=light' -and ($script:HsAutoLog -join ',') -eq 's:abc/dont' -and
        $hsWr[4] -and $hsWr[7] -and -not $hsWr[8]) "$($script:HsCfgLog -join ',') / $($script:HsAutoLog -join ',')"
    Check 'Test-ChatOverlayVerbArg: the native panel''s words - a look, its own ends, a setting, a chip''s answer' (
        (Test-ChatOverlayVerbArg 'opened' 's:a 0 front') -and (Test-ChatOverlayVerbArg 'opened' 's:a late') -and -not (Test-ChatOverlayVerbArg 'opened' 's:a 0 sideways') -and
        (Test-ChatOverlayVerbArg 'config' 'opacity 0.85') -and (Test-ChatOverlayVerbArg 'config' 'theme system') -and (Test-ChatOverlayVerbArg 'config' 'theme vscode') -and -not (Test-ChatOverlayVerbArg 'config' 'hotkey Ctrl+Q') -and
        (Test-ChatOverlayVerbArg 'auto-chip' 's:a continue') -and -not (Test-ChatOverlayVerbArg 'auto-chip' 's:a later')) ''

    # a verb acted on starts the next pass at once ($Ctx.PassNow)
    $hsPn = New-ChatOverlayContext
    $script:HsPnN = 0
    $hsSw = [System.Diagnostics.Stopwatch]::StartNew()
    $hsPw = Invoke-ChatOverlayCollectLoop $hsPn -IntervalMs 6000 -MaxCycles 2 -OnCycle { param($s) if (-not ($script:HsPnN++)) { $hsPn.PassNow = $true } }
    Check 'the collector loop: PassNow set, the next pass starts at once, and is let go' ($hsPw -eq 'max' -and $hsSw.ElapsedMilliseconds -lt 5000 -and -not $hsPn.PassNow) "$hsPw $($hsSw.ElapsedMilliseconds) ms"

    # the Rust host's launch loads only the collector's parts: CHATQ_OVERLAY, no CHATQ_ALLPARTS
    $hsLu = Get-ChatOverlayLaunch -UiExe 'C:\ui\chatq-overlay.exe' -Rust
    $hsLw = Get-ChatOverlayLaunch
    $hsLc = Get-ChatOverlayLaunch -UiExe 'C:\ui\chatq-overlay.exe' -Open console -Rust
    Check 'the Rust host''s launch: CHATQ_OVERLAY, no CHATQ_ALLPARTS; the Mac''s still both; chatconsole''s opens the console' (
        $hsLu.Command -like "*`$env:CHATQ_OVERLAY='1'*" -and $hsLu.Command -notlike '*$env:CHATQ_ALLPARTS=*' -and $hsLu.Command -notlike '*--open console*' -and
        $hsLw.Command -like "*`$env:CHATQ_ALLPARTS='1'*" -and $hsLw.Command -like "*`$env:CHATQ_OVERLAY='1'*" -and
        $hsLc.Command -like "*Watch-ChatOverlayRustStart `$p -UiExe 'C:\ui\chatq-overlay.exe' -Open 'console')*" -and $hsLc.Command -like '*--open console*' -and
        $hsLc.Command -notlike '*$env:CHATQ_ALLPARTS=*') "$($hsLu.Command) / $($hsLw.Command) / $($hsLc.Command)"

    # NoFetch, the console's own process's context: no usage endpoint asked
    $script:HsNf = @{ Usage = 0; Codex = 0; Copilot = 0; Agy = 0 }
    $hsUsageWas = $script:ChatOverlayUsageSeam
    $script:ChatOverlayUsageSeam = { $script:HsNf.Usage++; @{ Ok = $true; Status = 200; Windows = @() } }
    $script:ChatOverlayCodexUsageSeam = { param($h) $script:HsNf.Codex++; @{ Ok = $false; Why = 'none in the tests'; Quiet = $true } }
    $script:ChatOverlayCopilotSeam = { $script:HsNf.Copilot++; @{ Ok = $false; Why = 'none in the tests'; Quiet = $true } }
    $script:ChatOverlayAgyUsageSeam = { $script:HsNf.Agy++; @{ Ok = $false; Status = 0; Why = 'none in the tests'; Quiet = $true } }
    $hcNf = New-ChatOverlayContext
    $hcNf.Config.liveUsage = $true
    $hcNf.Config.codexUsage = $true
    $hcNf.Config.copilotUsage = $true
    $hcNf.NoFetch = $true
    $null = Update-ChatOverlayUsage $hcNf
    $hcNf0 = "$($script:HsNf.Usage) $($script:HsNf.Codex) $($script:HsNf.Copilot) $($script:HsNf.Agy)"
    $hcNf.NoFetch = $false
    $null = Update-ChatOverlayUsage $hcNf
    $hcNf1 = "$($script:HsNf.Usage) $($script:HsNf.Codex) $($script:HsNf.Copilot) $($script:HsNf.Agy)"
    $script:ChatOverlayUsageSeam = $hsUsageWas
    $script:ChatOverlayCodexUsageSeam = $hsWas.Codex
    $script:ChatOverlayCopilotSeam = $hsWas.Copilot
    $script:ChatOverlayAgyUsageSeam = $hsWas.Agy
    Check 'NoFetch, the console''s own process''s context: Claude, Codex, Copilot and Antigravity none asked live, all four asked by one without it' ($hcNf0 -eq '0 0 0 0' -and $hcNf1 -eq '1 1 1 1') "$hcNf0 / $hcNf1"

    # The launch's parts, each run in a Windows PowerShell of its own
    # (Invoke-Sta -Global): the tool loaded as Get-ChatOverlayLaunch loads it,
    # without CHATQ_ALLPARTS, into the global scope, from a copy whose data
    # folder is its own, so the sandbox's is never touched; the sandbox's
    # seams. Each run gives back which of its checks held. A function the
    # launch leaves out fails them by the throw it makes ($Error) or the line
    # it leaves in overlay.log.
    $hsToolDir = Join-Path $sb 'hs-tool'
    Remove-Item -LiteralPath $hsToolDir -Recurse -Force -EA SilentlyContinue
    $null = New-Item -ItemType Directory -Path $hsToolDir -Force
    Copy-Item -LiteralPath (Join-Path $root 'Chat-Session-Agent-Mk5.ps1') -Destination $hsToolDir
    Copy-Item -LiteralPath (Join-Path $root 'src') -Destination $hsToolDir -Recurse
    Copy-SuiteBin $hsToolDir
    $hsTool = (Join-Path $hsToolDir 'Chat-Session-Agent-Mk5.ps1').Replace("'", "''")
    $hsHead = @'
$MaximumErrorCount = 10000
Remove-Item -LiteralPath 'env:CHATQ_ALLPARTS' -EA SilentlyContinue
$env:CHATQ_OVERLAY = '1'
. '@TOOL@'
Set-StrictMode -Off
$global:ChatqToastSeam = { param($t, $x) }
$global:ChatqFooterSeam = { $null }
$global:ChatqIdleSeam = 99999
$global:ChatqNtfySeam = { param($server, $body, $headers) }
$global:ChatqDownSeam = { param($m, $u, $h, $b) $null }
$global:ChatNoGhostWatch = $true
$global:ChatqSpawn = { $true }
$global:ChatStopSeam = { param($e) 'gone' }
$global:ChatParentSeam = { param($e) @{ Pid = 4242; Name = 'Code'; StartTime = [datetime]::MinValue } }
$global:ChatCodeSeam = { param($f) [pscustomobject]@{ Ok = $true; Code = 'ok'; Why = $null; Slow = $false } }
$global:ChatWindowTitlesSeam = { @() }
$global:ChatCodeExesSeam = { @() }
$global:ChatCodeProfilesSeam = { @() }
$global:ChatShowSpawnSeam = { param($c) $null }
$global:ChatOverlayCodexUsageSeam = { param($h) @{ Ok = $false; Why = 'no app-server in the tests'; Quiet = $true } }
$global:ChatOverlayAgyUsageSeam = { @{ Ok = $false; Status = 0; Why = 'no agy in the tests'; Quiet = $true } }
$global:ChatShowHoldSeconds = 0
$global:ChatHandoverOff = $true
$global:ChatHostLogRootsSeam = { @() }
$global:ChatMemorySeam = { @{ Limit = 32GB; Free = 16GB } }
$global:ChatMemoryTopSeam = { @() }
$global:ChatMemorySumsSeam = { @{} }
$global:ChatOverlayUsageSeam = { @{ Ok = $true; Status = 200; Windows = @() } }
$global:ChatqSignInSeam = { [int64]1700000000000 }
$global:ChatOverlaySpawn = { $true }
# windows looked at, never moved or brought forward
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class HsWin {
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int value, int size);
    public static IntPtr Front() { return GetForegroundWindow(); }
    public static int FrontPid() { IntPtr h = GetForegroundWindow(); if (h == IntPtr.Zero) { return 0; } uint pid; GetWindowThreadProcessId(h, out pid); return (int)pid; }
    public static bool Cloaked(IntPtr h) { int v; return DwmGetWindowAttribute(h, 14, out v, 4) == 0 && v != 0; }
}
"@
$global:HsOk = [ordered]@{}
$global:HsSay = [System.Collections.Generic.List[string]]::new()
$global:HsLogPath = Join-Path $global:ChatqLogDir 'overlay.log'
$global:HsNote = { param([string]$Key, [string]$Text) if (-not $global:HsOk[$Key]) { $global:HsSay.Add("${Key}: $Text") } }
'@
    $hsTail = @'
# a function the launch left out, called: its throw, caught or not, and its log line
$hsMiss = [System.Collections.Generic.List[string]]::new()
foreach ($hsE in @($global:Error)) {
    if (-not $hsE -or [string]$hsE.FullyQualifiedErrorId -like '*GetCommandCommand') { continue }
    $hsX = if ($hsE -is [System.Management.Automation.ErrorRecord]) { $hsE.Exception } else { $hsE }
    while ($hsX) {
        if ($hsX -is [System.Management.Automation.CommandNotFoundException] -and [string]$hsX.CommandName -like '*-Chat*' -and -not $hsMiss.Contains([string]$hsX.CommandName)) { $hsMiss.Add([string]$hsX.CommandName) }
        $hsX = $hsX.InnerException
    }
}
$global:HsOk.missing = $hsMiss.Count -eq 0
if ($hsMiss.Count) { $global:HsSay.Add("missing: $($hsMiss -join ', ')") }
$hsLines = @()
if (Test-Path -LiteralPath $global:HsLogPath) { $hsLines = @([System.IO.File]::ReadAllLines($global:HsLogPath) | Where-Object { $_ }) }
$hsBad = @($hsLines | Where-Object { $_ -match '''\w+-Chat\w*''' -or $_ -like '*is not recognized*' -or $_ -like '*overlay failed*' })
$global:HsOk.log = $hsBad.Count -eq 0
if ($hsBad.Count) { $global:HsSay.Add("log: $($hsBad -join ' | ')") }
if ($global:HsSay.Count -or @($global:HsOk.Values) -contains $false) { $global:HsSay.Add("log tail: $(@($hsLines | Select-Object -Last 6) -join ' | ')") }
ConvertTo-Json ([ordered]@{ ok = $global:HsOk; say = @($global:HsSay) }) -Compress -Depth 4
'@
    # Every branch of the panel's verbs (Invoke-ChatOverlayPanelVerb) on what
    # the Rust host's launch loads, with nothing past the sandbox's seams
    # stood in: a function they reach that the launch leaves out fails here.
    # Then the unread dot (B10): the window in front read for real, by a type
    # of the launch's own parts (Get-ChatForegroundPid), the chat under it spared.
    $hsPartsBody = $hsStateFn + "`r`n" + @'
& {
    try {
        $global:ChatProcessTableSeam = { @() }
        $global:HsOk.parts = -not ${function:New-ChatOverlayWindow} -and -not ${function:New-ChatConsole} -and -not ${function:Show-ChatOverlayMacNotice} -and
            -not ('ChatOverlayNative' -as [type]) -and $null -eq $global:ChatOverlayNativeCode -and [bool]${function:Invoke-ChatOverlayPanelVerb}
        New-ChatqDir $global:ChatqData
        $v = New-ChatOverlayHeadlessState
        $v.Ctx = New-ChatOverlayContext
        $v.Ctx.Unread = @{ 'hs-a' = $true }
        $v.Ctx.Reloads = @([pscustomobject]@{ pid = 999999; id = 'r1'; window = 'proj - VS Code' })
        $row = { param($Sid, $St, $Where) [pscustomobject]@{ key = "s:$Sid"; kind = 'session'; status = $St; where = $Where; sessionId = $Sid; title = "chat $Sid"; cwd = 'C:\w\hs-proj' } }
        $snap = [pscustomobject]@{ rows = @((& $row 'hs-a' 'idle' 'vscode'), (& $row 'hs-busy' 'busy' 'vscode')); recent = @((& $row 'hs-rec' 'recent' '')); recentMore = @() }
        $v.Snap = $snap
        # one verb: what it returns, the said marker and the balloon it makes
        $verb = {
            param([string]$Line, [bool]$Want, [string]$Said, [string]$Balloon, [string]$Text)
            $n0 = $v.Events.Count
            $r = Invoke-ChatOverlayPanelVerb $v $Line $snap
            $new = @($v.Events | Select-Object -Skip $n0)
            $s = @($new | Where-Object { $_.kind -eq 'said' })
            $b = @($new | Where-Object { $_.kind -eq 'balloon' })
            $ok = $r -is [bool] -and $r -eq $Want
            if ($Said) { $ok = $ok -and $s.Count -eq 1 -and "$($s[0].said)/$($s[0].tone)" -eq $Said -and $s[0].text -like $Text } else { $ok = $ok -and $s.Count -eq 0 }
            if ($Balloon) { $ok = $ok -and $b.Count -eq 1 -and $b[0].text -like $Balloon } else { $ok = $ok -and $b.Count -eq 0 }
            if (-not $ok) { $global:HsSay.Add("${Line}: gave $r; said $(@($s | ForEach-Object { "$($_.said)/$($_.tone) $($_.text)" }) -join ' | '); balloon $(@($b | ForEach-Object { $_.text }) -join ' | ')") }
            $ok
        }
        $global:HsOk.opened = @(
            (& $verb 'opened s:hs-a 0' $true 'done/dim' '' "now tracking 'chat hs-a'"),
            (& $verb 'opened s:hs-a 25 front' $true 'done/dim' '' "now tracking 'chat hs-a'"),
            (& $verb 'opened s:hs-a 0 behind' $true 'done/dim' '' "now tracking 'chat hs-a'"),
            (& $verb 'opened s:hs-a 15' $true 'done/warn' 'A queued prompt is running*' "'chat hs-a' - A queued prompt*"),
            (& $verb 'opened s:hs-a late' $true 'late/warn' 'The open got no answer in 60 s*' '*no answer in 60 s*'),
            (& $verb 'opened s:hs-a nostart' $true 'nostart/warn' '' '*its helper did not start*'),
            (& $verb 'opened s:hs-a behind' $true 'done/dim' '' "now tracking 'chat hs-a'")) -notcontains $false -and -not $v.Ctx.Unread.ContainsKey('hs-a')
        $cf = @(
            (& $verb 'config opacity 0.5' $true '' '' ''),
            (& $verb 'config maxRows 12' $true '' '' ''),
            (& $verb 'config theme light' $true '' '' ''),
            (& $verb 'config recent 3' $true '' '' '')) -notcontains $false
        $c = $v.Ctx.Config
        $global:HsOk.config = $cf -and $c.opacity -eq 0.5 -and $c.maxRows -eq 12 -and $c.theme -eq 'light' -and $c.recent -eq 3
        & $global:HsNote 'config' "opacity $($c.opacity), maxRows $($c.maxRows), theme $($c.theme), recent $($c.recent)"
        $global:HsOk.chip = (& $verb 'auto-chip s:hs-a dont' $true '' 'That continue is gone already.' '') -and (& $verb 'auto-chip s:gone continue' $false '' '' '')
        $global:HsOk.delete = @(
            (& $verb 'delete s:hs-rec' $true 'delete/warn' '' '*is not on disk any more.'),
            (& $verb 'delete s:hs-busy' $true 'delete/warn' '' 'Nothing deleted - not while*'),
            (& $verb 'delete s:gone' $true 'delete/warn' '' '*not on the panel any more.')) -notcontains $false
        $ra = (& $verb 'reload-answer 999999:r1 later' $true 'reload/dim' '' 'left for later - the notice is still in proj - VS Code') -and (& $verb 'reload-answer 1:x later' $false '' '' '')
        $rf = Read-ChatqJson (Join-Path $global:ChatReloadAnswerDir '999999.json')
        $global:HsOk.reload = $ra -and $rf.answer -eq 'later' -and $rf.id -eq 'r1' -and $v.Ctx.ReloadAnswered -is [hashtable] -and $v.Ctx.ReloadAnswered.ContainsKey('999999:r1')
        & $global:HsNote 'reload' "the file's $($rf.id) $($rf.answer)"
        $k1 = & $verb 'card s:hs-a' $false '' '' ''
        $c1 = Read-ChatqJson $global:ChatOverlayCardPath
        $k2 = & $verb 'card s:gone' $false '' '' ''
        $c2 = Read-ChatqJson $global:ChatOverlayCardPath
        $global:HsOk.card = $k1 -and $k2 -and $c1.key -eq 's:hs-a' -and $c1.model -and [string](Get-ChatField $c1.model 'Title') -eq 'chat hs-a' -and $c2.key -eq 's:gone' -and $null -eq $c2.model
        & $global:HsNote 'card' "$($c1.key) $([string](Get-ChatField $c1.model 'Title')), then $($c2.key) $($null -eq $c2.model)"
        # B10: the window in front now, asked again should it change meanwhile
        $entry = { param($Sid, $St, $P) [pscustomobject]@{ SessionId = $Sid; Status = $St; Pid = $P; ProcStart = 1; StartedAt = 1 } }
        $done = $false
        for ($i = 0; $i -lt 3 -and -not $done; $i++) {
            $fp = [HsWin]::FrontPid()
            $me = if ($fp -gt 0) { $fp } else { 4 }
            $u = New-ChatOverlayContext
            Update-ChatOverlayUnread $u @((& $entry 'hs-front' 'busy' $me), (& $entry 'hs-away' 'busy' 999999))
            Update-ChatOverlayUnread $u @((& $entry 'hs-front' 'idle' $me), (& $entry 'hs-away' 'idle' 999999))
            if ([HsWin]::FrontPid() -ne $fp) { continue }
            $done = $true
            $want = if ($fp -gt 0) { 'hs-away' } else { 'hs-away,hs-front' }
            $got = @($u.Unread.Keys | Sort-Object) -join ','
            $global:HsOk.b10 = $got -eq $want -and [bool]('ChatForeground' -as [type]) -and -not ('ChatOverlayNative' -as [type])
            & $global:HsNote 'b10' "front $fp, unread $got, want $want"
        }
        if (-not $done) { $global:HsOk.b10 = $false; $global:HsSay.Add('b10: the window in front kept changing') }
        $global:ChatForegroundSeam = { 0 }
    }
    catch { $global:HsSay.Add("threw: $($_.Exception.Message) @ $($_.ScriptStackTrace)") }
} 2>$null | Out-Null
'@
    $hsStaRun = {
        param([string]$Name, [string]$Body, [string]$Head = $hsHead)
        Remove-Item -LiteralPath (Join-Path $hsToolDir 'data') -Recurse -Force -EA SilentlyContinue
        $text = $Head.Replace('@TOOL@', $hsTool) + "`r`n" + $Body + "`r`n" + $hsTail
        $raw = try { Invoke-Sta $Name $text -Global } catch { "threw: $($_.Exception.Message)" }
        [pscustomobject]@{ Raw = "$raw"; O = $(try { "$raw" | ConvertFrom-Json } catch { $null }) }
    }
    $hsStaCheck = {
        param($R, [string]$Name, [string[]]$Keys)
        $bad = if ($R.O) { @($Keys | Where-Object { $R.O.ok.$_ -ne $true }) } else { @($Keys) }
        Check $Name ($bad.Count -eq 0) "not $($bad -join ', ') // $(if ($R.O) { @($R.O.say) -join ' / ' } else { $R.Raw })"
    }
    $hsStaB = & $hsStaRun 'hs-parts' $hsPartsBody
    & $hsStaCheck $hsStaB 'the Rust host''s launch parts: none of the WPF panel''s, the console''s or the macOS host''s, no WPF type; the host''s own there' 'parts'
    & $hsStaCheck $hsStaB 'the panel''s opened on the Rust host''s launch: every outcome said, the unread dot gone' 'opened'
    & $hsStaCheck $hsStaB 'the panel''s config, auto-chip, delete, reload-answer and card on the Rust host''s launch: each done and said' 'config', 'chip', 'delete', 'reload', 'card'
    & $hsStaCheck $hsStaB 'the unread dot on the Rust host''s launch: the chat in front spared, the window in front read by a type of its own' 'b10'
    & $hsStaCheck $hsStaB 'the Rust host''s launch run calls no function it leaves out' 'missing', 'log'

    # the check day's collector (Start-ChatOverlayCheckHost): writes its snapshot
    # whole, takes no command, saves no overlay.json
    $hcFile = Get-ChatqNativeFile 'overlay-ps-check.json'
    $hcCfgFile = $script:ChatqConfigPath
    $hcWas = @{ File = Read-TestFile $hcFile; Cfg = Read-TestFile $hcCfgFile; Seam = $script:ChatOverlayCheckInSeam }
    try {
        $script:ChatOverlayCheckInSeam = { '' }
        Remove-Item -LiteralPath $hcFile -Force -EA SilentlyContinue
        [System.IO.File]::WriteAllText($script:ChatOverlayPath, '{"keep":1}', $utf8)
        $hcOv0 = [System.IO.File]::ReadAllText($script:ChatOverlayPath)
        [System.IO.File]::WriteAllText($script:ChatOverlayCmdPath, '{"cmd":"planted"}', $utf8)
        $hcEnd = Start-ChatOverlayCheckHost -HostPid $PID -IntervalMs 50 -MaxCycles 2
        $hcJ = if (Test-Path -LiteralPath $hcFile) { Get-Content -LiteralPath $hcFile -Raw | ConvertFrom-Json } else { $null }
        Check 'the check day''s collector: ends on its cycle cap, its snapshot written whole - pid, a fresh at, ui, events, config, rows' (
            $hcEnd -eq 'max' -and $hcJ -and $hcJ.pid -eq $PID -and [math]::Abs(([datetimeoffset]::UtcNow.ToUnixTimeMilliseconds()) - [int64]$hcJ.at) -lt 60000 -and
            $null -ne $hcJ.ui -and $null -ne $hcJ.events -and $null -ne $hcJ.config -and $null -ne $hcJ.rows)
        Check 'the check day''s collector: overlay.json byte for byte as it was, a planted command still there' (
            [System.IO.File]::ReadAllText($script:ChatOverlayPath) -eq $hcOv0 -and (Test-Path -LiteralPath $script:ChatOverlayCmdPath))
        Remove-Item -LiteralPath $hcFile -Force -EA SilentlyContinue
        $hcGone = Start-ChatOverlayCheckHost -HostPid 2147483000 -IntervalMs 50 -MaxCycles 5
        Check 'the check day''s collector: its host gone, it ends on the first cycle' ($hcGone -eq 'host')
        Remove-Item -LiteralPath $hcFile -Force -EA SilentlyContinue
        # its stdin ended (the seam's $null): it ends at once, 'eof'
        $script:ChatOverlayCheckInSeam = { $null }
        $hcEof = Start-ChatOverlayCheckHost -HostPid $PID -IntervalMs 50 -MaxCycles 5
        Check 'the check day''s collector: its stdin ended, it ends as eof' ($hcEof -eq 'eof')
        Remove-Item -LiteralPath $hcFile -Force -EA SilentlyContinue
        $script:HcCycle = 0
        $script:ChatOverlayCheckInSeam = {
            $script:HcCycle++
            if ($script:HcCycle -eq 2) { Set-ChatOverlayConfig @{ theme = 'light' } }
            ''
        }
        $null = Start-ChatOverlayCheckHost -HostPid $PID -IntervalMs 400 -MaxCycles 3
        $hcJ2 = Get-Content -LiteralPath $hcFile -Raw | ConvertFrom-Json
        Check 'the check day''s collector: a config.json rewritten between cycles is seen in the next snapshot' ($hcJ2.config.theme -eq 'light')
    }
    finally {
        $script:ChatOverlayCheckInSeam = $hcWas.Seam
        Restore-TestFile $hcFile $hcWas.File
        Restore-TestFile $hcCfgFile $hcWas.Cfg
    }
}
finally {
    $script:ChatOverlayUsageSeam = $hsWas.Usage
    $script:ChatqSpawn = $hsWas.Spawn
    $script:ChatqSignInSeam = $hsWas.SignIn
    $script:ChatOverlaySpawn = $hsWas.OvSpawn
    ${function:Get-ChatqLiveSessions} = $hsWas.LiveFn
    ${function:Remove-ChatSessionById} = $hsWas.RmFn
    ${function:Write-ChatReloadAnswer} = $hsWas.AnsFn
    $script:ChatOverlayCopilotSeam = $hsWas.Copilot
    $script:ChatOverlayCodexUsageSeam = $hsWas.Codex
    $script:ChatOverlayAgyUsageSeam = $hsWas.Agy
    Remove-Item -LiteralPath (Join-Path $sb 'hs-tool') -Recurse -Force -EA SilentlyContinue
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
    foreach ($p in @($hsFiles.Keys)) { Restore-TestFile $p $hsFiles[$p] }
}
