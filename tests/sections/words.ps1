# tests/sections/words.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# --- chatq-cli's words for the VS Code extension ------------------------------
Section 'words: what the extension asks chatq-cli'
# Each word of native/overlay/cli/src/words, on the sandbox's data, with
# processes this section starts and ends by id. Under CHATQ_CLI_TEST_ROOT the
# exe starts nothing: what it would start goes to data/spawned.txt. Without
# -Cli the section is skipped.

if (-not $suiteCli) {
    Write-Host '  skip  words: every check runs chatq-cli - no -Cli <exe> given' -ForegroundColor Yellow
    return
}

function Invoke-WdWord([string[]]$ArgList, [string]$Root = $script:ChatRoot) {
    $wdEap = $ErrorActionPreference
    try {
        $ErrorActionPreference = 'Continue'
        $wdO = @(& $suiteCli $ArgList[0] --root $Root @($ArgList | Select-Object -Skip 1) 2>&1 | ForEach-Object { "$_" })
        $wdCode = $LASTEXITCODE
    }
    finally { $ErrorActionPreference = $wdEap }
    $wdJson = $null
    if ($wdCode -eq 0 -and $wdO.Count -eq 1) { try { $wdJson = $wdO[0] | ConvertFrom-Json } catch { } }
    [pscustomobject]@{ Code = $wdCode; Out = $wdO -join "`n"; Json = $wdJson }
}
function Get-WdSpawned { if (Test-Path -LiteralPath $wdSpawned) { @(Get-Content -LiteralPath $wdSpawned) } else { @() } }
function Clear-WdSpawned { Remove-Item -LiteralPath $wdSpawned -Force -EA SilentlyContinue }
function Lock-WdFile([string]$Path) {
    $null = [System.IO.Directory]::CreateDirectory((Split-Path -Parent $Path))
    [System.IO.File]::Open($Path, 'OpenOrCreate', 'ReadWrite', 'None')
}

$wdData = $script:ChatqData
$wdSpawned = Join-Path $wdData 'spawned.txt'
$null = New-Item -ItemType Directory -Path $wdData, $script:ChatqQueueDir -Force
$wdKeep = @{}
foreach ($wdP in $script:ChatqConfigPath, $script:ChatOverlayStatePath, $script:ChatqStatePath, $script:ChatOverlayPath) {
    $wdKeep[$wdP] = if (Test-Path -LiteralPath $wdP) { [System.IO.File]::ReadAllBytes($wdP) } else { $null }
}
$wdMine = [System.Collections.Generic.List[int]]::new()
$wdLocks = @()
try {
    Clear-WdSpawned
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath, $script:ChatqRestartPath -Force -EA SilentlyContinue

    # --- hand-over --------------------------------------------------------
    function New-WdJob([string]$Id, [string]$State, [string]$Why) {
        Save-ChatqJob ([pscustomobject]@{ id = $Id; seq = 900; state = $State; sessionId = $Id; title = 'w'; createdAt = (Get-ChatqStamp); history = @()
                deferWhy = $Why; deferUntil = (Get-Date).AddMinutes(5).ToUniversalTime().ToString('o') })
    }
    $wdCases = @(@('wd-a', 'queued', 'in-use'), @('wd-b', 'queued', 'turn'), @('wd-c', 'queued', 'limit'), @('wd-d', 'running', 'turn'))
    $wdBad = @()
    foreach ($wdC in $wdCases) {
        New-WdJob $wdC[0] $wdC[1] $wdC[2]
        # the extension's old command waited for the same: queued, and its tab
        $wdWaits = $wdC[1] -eq 'queued' -and $wdC[2] -in 'in-use', 'turn'
        $wdR = Invoke-WdWord 'hand-over', '--job', $wdC[0]
        $wdJ = Find-ChatqJob $wdC[0] -Exact
        $wdCleared = -not [string](Get-ChatField $wdJ 'deferUntil')
        if ($wdR.Json.word -ne $(if ($wdWaits) { 'now' } else { 'not waiting' }) -or $wdCleared -ne $wdWaits -or $wdJ.deferWhy -ne $wdC[2] -or $wdJ.state -ne $wdC[1]) {
            $wdBad += "$($wdC -join '/'): $($wdR.Out) cleared=$wdCleared"
        }
    }
    $wdNone = Invoke-WdWord 'hand-over', '--job', 'wd-none'
    Check 'hand-over: a job waiting for its chat''s tab has the wait cleared and says now; any other is left, not waiting' (
        -not $wdBad.Count -and $wdNone.Json.word -eq 'not waiting') "$($wdBad -join '; ') $($wdNone.Out)"
    Check 'hand-over: a watcher is started for the two that waited, none for the others, and no other program' (
        @(Get-WdSpawned).Count -eq 2 -and -not @(Get-WdSpawned | Where-Object { $_ -notmatch 'chatqd\.exe|-EncodedCommand' }).Count) ((Get-WdSpawned) -join ' | ')
    foreach ($wdC in $wdCases) { Remove-Item -LiteralPath (Join-Path $script:ChatqQueueDir "$($wdC[0]).json") -Force -EA SilentlyContinue }
    Clear-WdSpawned

    # --- job-stop ---------------------------------------------------------
    $wdR = Invoke-WdWord 'job-stop', '--job', 'wd-none'
    New-WdJob 'wd-q' 'queued' ''
    $wdQ = Invoke-WdWord 'job-stop', '--job', 'wd-q'
    Check 'job-stop: no such job, and one not running is left as it is' (
        $wdR.Json.said -eq 'no such job' -and $wdQ.Json.said -eq 'not running' -and (Find-ChatqJob 'wd-q' -Exact).state -eq 'queued') "$($wdR.Out) $($wdQ.Out)"
    New-WdJob 'wd-r' 'running' ''
    $wdLocks = @(Lock-WdFile $script:ChatqLockPath)
    $wdR = Invoke-WdWord 'job-stop', '--job', 'wd-r'
    $wdCancel = Join-Path $script:ChatqQueueDir 'wd-r.cancel'
    Check 'job-stop: a running job with a live watcher gets the cancel file the watcher reads, and nothing is ended here' (
        $wdR.Json.said -eq 'cancelling' -and (Test-Path -LiteralPath $wdCancel) -and (Find-ChatqJob 'wd-r' -Exact).state -eq 'running') $wdR.Out
    $wdLocks[0].Dispose(); $wdLocks = @()
    Remove-Item -LiteralPath $wdCancel -Force -EA SilentlyContinue
    $wdR = Invoke-WdWord 'job-stop', '--job', 'wd-r'
    $wdJ = Find-ChatqJob 'wd-r' -Exact
    Check 'job-stop: a run whose watcher is gone is failed, its result saying so' (
        $wdR.Json.said -eq 'failed' -and $wdJ.state -eq 'failed' -and [string]$wdJ.result.kind -eq 'failed' -and
        [string]$wdJ.result.reason -eq 'cancelled - its watcher was already gone') "$($wdR.Out) $($wdJ.result | ConvertTo-Json -Compress)"
    foreach ($wdI in 'wd-q', 'wd-r') { Remove-Item -LiteralPath (Join-Path $script:ChatqQueueDir "$wdI.json") -Force -EA SilentlyContinue }

    # --- auto-continue ----------------------------------------------------
    [System.IO.File]::WriteAllText($script:ChatqConfigPath, '{"kept":"yes","overlay":{"skin":"x"}}', $utf8)
    $wdBad = @()
    foreach ($wdV in 'on', 'ask', 'off') {
        $wdR = Invoke-WdWord 'auto-continue', $wdV
        $wdCfg = Get-ChatqConfig
        if ($wdR.Json.result -ne $wdV -or (Get-ChatqAutoContinue $wdCfg) -ne $wdV -or $wdCfg.kept -ne 'yes' -or $wdCfg.overlay.skin -ne 'x') { $wdBad += "$wdV $($wdR.Out)" }
    }
    $wdR = Invoke-WdWord 'auto-continue', 'maybe'
    Check 'auto-continue: on, ask and off written as Get-ChatqAutoContinue reads them, the other keys kept; another word is a failure' (
        -not $wdBad.Count -and $wdR.Code -eq 1 -and (Get-ChatqAutoContinue) -eq 'off') "$($wdBad -join '; ') $($wdR.Out)"

    # --- procs ------------------------------------------------------------
    # the names as Get-Process gives them, without .exe, which the extension's
    # patterns take either way
    $wdR = Invoke-WdWord 'procs', '--pids', "$PID,4294000000"
    $wdCim = Get-CimInstance Win32_Process -Filter "ProcessId = $PID"
    $wdUp = Get-CimInstance Win32_Process -Filter "ProcessId = $($wdCim.ParentProcessId)"
    $wdMe = $wdR.Json.procs."$PID"
    Check 'procs: a process''s start, parent, parent''s start and both names, as Win32_Process has them; a pid with no process is left out' (
        $wdMe.start -eq [string](Get-Process -Id $PID).StartTime.ToFileTimeUtc() -and [int]$wdMe.ppid -eq [int]$wdCim.ParentProcessId -and
        $wdMe.name -eq ($wdCim.Name -replace '\.exe$', '') -and $(if ($wdUp) { $wdMe.parentName -eq ($wdUp.Name -replace '\.exe$', '') } else { $wdMe.parentName -eq '' }) -and
        @($wdR.Json.procs.PSObject.Properties).Count -eq 1) $wdR.Out

    # --- the overlay ------------------------------------------------------
    [System.IO.File]::WriteAllText($script:ChatqConfigPath, '{"overlay":{"autoStart":false}}', $utf8)
    $wdR = Invoke-WdWord 'overlay-auto'
    Check 'overlay-auto: off with autoStart off, and nothing started' (
        $wdR.Json.result -eq 'off' -and -not (Get-WdSpawned).Count) $wdR.Out
    [System.IO.File]::WriteAllText($script:ChatqConfigPath, '{}', $utf8)
    $wdLocks = @(Lock-WdFile $script:ChatOverlayLockPath)
    $wdR = Invoke-WdWord 'overlay-auto'
    $wdSh = Invoke-WdWord 'overlay-open'
    Check 'overlay-auto and overlay-open with the overlay up: running, and shown by a line in overlay-cmd' (
        $wdR.Json.result -eq 'running' -and $wdSh.Json.result -eq 'shown' -and
        (Get-Content -LiteralPath $script:ChatOverlayCmdPath -Raw) -match ' show\b' -and -not (Get-WdSpawned).Count) "$($wdR.Out) $($wdSh.Out)"
    $wdLocks[0].Dispose(); $wdLocks = @()

    $wdR = Invoke-WdWord 'overlay-stop'
    $wdState = Read-ChatOverlayState
    Check 'overlay-stop with none up: not running, and marked closed by hand so overlay-auto says off' (
        $wdR.Json.result -eq 'not running' -and $null -ne $wdState.closedSignIn -and (Invoke-WdWord 'overlay-auto').Json.result -eq 'off') "$($wdR.Out) $($wdState | ConvertTo-Json -Compress)"
    $wdR = Invoke-WdWord 'overlay-autostart', 'vscode'
    $wdCfg = Get-ChatqConfig
    $wdOk = $wdR.Json.result -eq 'vscode' -and $wdCfg.overlay.autoStart -eq 'vscode' -and $null -eq (Read-ChatOverlayState).closedSignIn
    $wdBad = @()
    # each config.json, and what it is to read as after the word
    $wdSet = '{"overlay":{"autoStart":"vscode"}}'
    foreach ($wdPair in @(@('{"overlay":""}', $wdSet), @('{"overlay":0}', $wdSet), @('{"overlay":[]}', $wdSet),
            @('{"overlay":"x"}', '{"overlay":"x"}'), @('{"overlay":5}', '{"overlay":5}'), @('{"overlay":true}', '{"overlay":true}'),
            @('{"overlay":[1,2]}', '{"overlay":[1,2]}'), @('{"overlay":[{"a":1}]}', '{"overlay":{"a":1,"autoStart":"vscode"}}'),
            @('{"Overlay":{"AutoStart":true,"skin":"s"}}', '{"Overlay":{"AutoStart":"vscode","skin":"s"}}'))) {
        $wdT = $wdPair[0]
        [System.IO.File]::WriteAllText($script:ChatqConfigPath, $wdPair[1], $utf8)
        $wdWant = Get-ChatqConfig | ConvertTo-Json -Depth 8 -Compress
        [System.IO.File]::WriteAllText($script:ChatqConfigPath, $wdT, $utf8)
        $wdA = Invoke-WdWord 'overlay-autostart', 'vscode'
        $wdGot = Get-ChatqConfig | ConvertTo-Json -Depth 8 -Compress
        if ($wdA.Code -ne 0 -or $wdGot -cne $wdWant) { $wdBad += "$wdT word=$wdGot want=$wdWant $($wdA.Out)" }
    }
    Check 'overlay-autostart on a config.json whose overlay is no object: only an overlay that reads as false, or a list of one object, takes the value' (-not $wdBad.Count) ($wdBad -join '; ')
    [System.IO.File]::WriteAllText($script:ChatqConfigPath, '{}', $utf8)
    $wdR = Invoke-WdWord 'overlay-autostart', 'off'
    Check 'overlay-autostart: the value kept in config.json, a close by hand lifted by all but off, and off as written' (
        $wdOk -and $wdR.Json.result -eq 'off' -and (Get-ChatqConfig).overlay.autoStart -eq $false) "$wdOk $($wdR.Out)"
    [System.IO.File]::WriteAllText($script:ChatqConfigPath, '{}', $utf8)

    # a root of its own: with and without a panel program of the loader's version
    $wdRoot = Join-Path $sb 'words-root'
    $null = New-Item -ItemType Directory -Path (Join-Path $wdRoot 'data') -Force
    [System.IO.File]::WriteAllText((Join-Path $wdRoot 'Chat-Session-Agent-Mk5.ps1'), "`$script:ChatVersion = '9.9.9'`r`n", $utf8)
    $wdSpawned = Join-Path $wdRoot 'data\spawned.txt'
    $wdAuto = Invoke-WdWord @('overlay-auto') $wdRoot
    $wdOpen = Invoke-WdWord @('overlay-open') $wdRoot
    $wdPhone = Invoke-WdWord @('phone-setup') $wdRoot
    $wdLog = Get-Content -LiteralPath (Join-Path $wdRoot 'data\logs\overlay.log') -Raw -EA SilentlyContinue
    Check 'with no program for this version: off and noted in overlay.log, open and phone setup say why' (
        $wdAuto.Json.result -eq 'off' -and $wdLog -match 'no overlay for 9\.9\.9' -and $wdOpen.Json.result -eq 'failed' -and $wdOpen.Json.why -match '9\.9\.9' -and
        $wdPhone.Json.result -eq 'failed' -and $wdPhone.Json.why -match 'missing' -and -not (Get-WdSpawned).Count) "$($wdAuto.Out) $($wdOpen.Out) $($wdPhone.Out)"
    $wdExe = Join-Path $wdRoot 'bin\9.9.9\x86_64-pc-windows-msvc\chatq-overlay.exe'
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $wdExe) -Force
    [System.IO.File]::WriteAllText($wdExe, 'x')
    $wdAuto = Invoke-WdWord @('overlay-auto') $wdRoot
    $wdPhone = Invoke-WdWord @('phone-setup') $wdRoot
    $wdSaid = @(Get-WdSpawned)
    Check 'with one: started by --launch, phone setup by --settings phone on the same root' (
        $wdAuto.Json.result -eq 'started' -and $wdPhone.Json.result -eq 'starting' -and $wdSaid.Count -eq 2 -and
        $wdSaid[0] -like "*chatq-overlay.exe --launch $(Join-Path $wdRoot 'data')" -and $wdSaid[1] -like "*chatq-overlay.exe --settings phone --root $wdRoot") ($wdSaid -join ' | ')
    $wdLocks = @(Lock-WdFile (Join-Path $wdRoot 'data\setup\window.up'))
    $wdPhone = Invoke-WdWord @('phone-setup') $wdRoot
    Check 'phone-setup with its window up: already' ($wdPhone.Json.result -eq 'already') $wdPhone.Out
    $wdLocks[0].Dispose(); $wdLocks = @()
    $env:CHATQ_CLI_TEST_SPAWN = 'blocked by policy'
    try {
        $wdAuto = Invoke-WdWord @('overlay-auto') $wdRoot
        $wdPhone = Invoke-WdWord @('phone-setup') $wdRoot
    }
    finally { Remove-Item env:CHATQ_CLI_TEST_SPAWN -EA SilentlyContinue }
    Check 'a program that does not start: failed, Windows'' words in overlay.log, phone setup says why' (
        $wdAuto.Json.result -eq 'failed' -and (Get-Content -LiteralPath (Join-Path $wdRoot 'data\logs\overlay.log') -Raw) -match 'blocked by policy' -and
        $wdPhone.Json.result -eq 'failed' -and $wdPhone.Json.why -match 'blocked by policy' -and $wdPhone.Json.why -match 'chatnotify -\? lists') "$($wdAuto.Out) $($wdPhone.Out)"
    Clear-WdSpawned
    $null = Invoke-WdWord @('overlay-stop') $wdRoot
    $wdAuto = Invoke-WdWord @('overlay-auto') $wdRoot
    Check 'closed by hand since this sign-in: overlay-auto says off and starts nothing, though it has the program' (
        $wdAuto.Json.result -eq 'off' -and -not (Get-WdSpawned).Count) "$($wdAuto.Out) $((Get-WdSpawned) -join ' | ')"
    $wdOut = Invoke-WdWord @('overlay-auto') (Split-Path -Parent $sb)
    Check 'under the tests a root outside the sandbox is refused' ($wdOut.Code -eq 1 -and $wdOut.Out -match 'test guard') $wdOut.Out
    $wdSpawned = Join-Path $wdData 'spawned.txt'

    # --- restart-background ----------------------------------------------
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath, $script:ChatqRestartPath -Force -EA SilentlyContinue
    $wdR = Invoke-WdWord 'restart-background'
    Check 'restart-background with nothing up: nothing asked, no file written' (
        $wdR.Json.watcher -eq 'not running' -and $wdR.Json.overlay -eq 'not running' -and -not (Test-Path -LiteralPath $script:ChatqRestartPath) -and
        -not (Test-Path -LiteralPath $script:ChatOverlayCmdPath)) $wdR.Out
    $wdLocks = @((Lock-WdFile $script:ChatqLockPath), (Lock-WdFile $script:ChatOverlayLockPath))
    [System.IO.File]::WriteAllText($script:ChatqStatePath, '{"version":"999.0.0"}', $utf8)
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, '{"version":"999.0.0"}', $utf8)
    $wdR = Invoke-WdWord 'restart-background'
    Check 'restart-background never asks one running a newer version onto this one' (
        $wdR.Json.watcher -eq 'newer' -and $wdR.Json.overlay -eq 'newer' -and -not (Test-Path -LiteralPath $script:ChatqRestartPath) -and
        -not (Test-Path -LiteralPath $script:ChatOverlayCmdPath)) $wdR.Out
    [System.IO.File]::WriteAllText($script:ChatqStatePath, '{"version":"0.0.1"}', $utf8)
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, '{"version":"0.0.1"}', $utf8)
    $wdR = Invoke-WdWord 'restart-background'
    Check 'restart-background: the watcher asked by data/restart, which it reads after its job; the overlay by overlay-cmd' (
        $wdR.Json.watcher -eq 'asked' -and $wdR.Json.overlay -eq 'asked' -and (Get-Content -LiteralPath $script:ChatqRestartPath -Raw).Trim() -eq 'restart' -and
        (Get-Content -LiteralPath $script:ChatOverlayCmdPath -Raw) -match ' restart\b') $wdR.Out
    foreach ($wdL in $wdLocks) { $wdL.Dispose() }
    $wdLocks = @()
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath, $script:ChatqRestartPath -Force -EA SilentlyContinue

    # --- host-work --------------------------------------------------------
    # this shell stands for a window's extension host, its node children for
    # that window's claude processes
    $wdHome = Join-Path $sb 'claude-words'
    $wdSess = Join-Path $wdHome 'sessions'
    $wdCwd = Join-Path (Join-Path $sb 'work') 'projW'
    $null = New-Item -ItemType Directory -Path $wdSess, $wdCwd -Force
    $wdSids = 'a1a1a1a1-a1a1-4a1a-8a1a-a1a1a1a1a1a1', 'b2b2b2b2-b2b2-4b2b-8b2b-b2b2b2b2b2b2', 'c3c3c3c3-c3c3-4c3c-8c3c-c3c3c3c3c3c3'
    $wdStatus = 'busy', 'waiting', 'idle'
    $wdFiles = @()
    for ($wdI = 0; $wdI -lt 3; $wdI++) {
        $wdFiles += New-FakeChat $wdCwd $wdSids[$wdI] "words $wdI" 2 @('go') -HomeDir $wdHome
        $wdKid = Start-Process -FilePath node -ArgumentList '-e', 'setTimeout(function(){},180000)' -PassThru -WindowStyle Hidden
        $wdMine.Add($wdKid.Id)
        $wdAt = [DateTimeOffset]::new($wdKid.StartTime.ToUniversalTime()).ToUnixTimeMilliseconds()
        $wdO = [ordered]@{ pid = $wdKid.Id; sessionId = $wdSids[$wdI]; cwd = $wdCwd; startedAt = $wdAt; kind = 'interactive'; entrypoint = 'claude-vscode'
            pidDomain = "win32:$([Environment]::MachineName)"; status = $wdStatus[$wdI]; updatedAt = $wdAt }
        [System.IO.File]::WriteAllText((Join-Path $wdSess "$($wdKid.Id).json"), ($wdO | ConvertTo-Json -Compress), $utf8)
    }
    $wdStartMs = [DateTimeOffset]::new((Get-Process -Id $PID).StartTime.ToUniversalTime()).ToUnixTimeMilliseconds()
    $wdR = Invoke-WdWord 'host-work', '--host-pid', "$PID", '--host-start', "$wdStartMs", '--claude', $wdHome
    function Get-WdChats($J) { (@($J.chats | Sort-Object sessionId | ForEach-Object { "$($_.sessionId.Substring(0, 2))|$($_.why)|$($_.written)|$(@($_.pids | Sort-Object) -join ',')|$($_.file)" }) -join '; ') }
    # busy is a turn, waiting a prompt, idle with nothing running nothing; the
    # transcripts are two hours old, so none counts as written just now
    $wdWant = (@(0..2 | ForEach-Object { "$($wdSids[$_].Substring(0, 2))|$(@('turn', 'prompt', '')[$_])|False|$($wdMine[$_])|$($wdFiles[$_])" }) -join '; ')
    $wdNote = Join-Path $script:ChatHostWorkDir "$PID.json"
    $wdA = Read-ChatqJson $wdNote
    $wdGotNote = "$($wdA.v)|$($wdA.hostPid)|" + (@($wdA.chats | Sort-Object sessionId | ForEach-Object { "$($_.sessionId.Substring(0, 2)) $($_.why) $($_.size) $($_.cwd) $($_.file)" }) -join '; ')
    # the idle chat, with nothing left running, is not at work
    $wdWantNote = "1|$PID|" + (@(0, 1 | ForEach-Object { "$($wdSids[$_].Substring(0, 2)) $(@('turn', 'prompt')[$_]) $((Get-Item -LiteralPath $wdFiles[$_]).Length) $wdCwd $($wdFiles[$_])" }) -join '; ')
    $wdTimes = $wdA -and [DateTimeOffset]::new(([datetime]$wdA.hostStart).ToUniversalTime()).ToUnixTimeMilliseconds() -eq $wdStartMs -and
        -not @($wdA.chats | Where-Object { -not $_.since }).Count
    Check 'host-work leaves a note of the chats at work: their size, folder, transcript and oldest start' (
        $wdGotNote -eq $wdWantNote -and $wdTimes) "$wdGotNote / $wdWantNote / $($wdA | ConvertTo-Json -Compress -Depth 4)"
    # a snapshot that failed, or gave nothing, is not "no chats"
    $null = Invoke-WdWord 'host-work', '--host-pid', "$PID", '--host-start', "$wdStartMs", '--claude', $wdHome
    $wdWas = [string](Get-Content -LiteralPath $wdNote -Raw -EA SilentlyContinue)
    $wdBad = @()
    foreach ($wdSeam in 'none', 'empty') {
        $env:CHATQ_CLI_TEST_PROCS = $wdSeam
        try {
            $wdH = Invoke-WdWord 'host-work', '--host-pid', "$PID", '--host-start', "$wdStartMs", '--claude', $wdHome
            $wdP = Invoke-WdWord 'procs', '--pids', "$PID"
        }
        finally { Remove-Item env:CHATQ_CLI_TEST_PROCS -EA SilentlyContinue }
        if ($wdH.Code -ne 1 -or $wdP.Code -ne 1 -or -not $wdWas -or [string](Get-Content -LiteralPath $wdNote -Raw -EA SilentlyContinue) -cne $wdWas) {
            $wdBad += "$wdSeam host-work=$($wdH.Code) $($wdH.Out) procs=$($wdP.Code) $($wdP.Out)"
        }
    }
    Check 'processes that cannot be listed: host-work and procs fail, and the window''s note stays' (-not $wdBad.Count) ($wdBad -join '; ')
    Remove-Item -LiteralPath $wdNote -Force -EA SilentlyContinue
}
finally {
    foreach ($wdL in $wdLocks) { if ($wdL) { $wdL.Dispose() } }
    foreach ($wdId in $wdMine) { Stop-Process -Id $wdId -Force -EA SilentlyContinue }
    foreach ($wdP in $wdKeep.Keys) {
        if ($null -eq $wdKeep[$wdP]) { Remove-Item -LiteralPath $wdP -Force -EA SilentlyContinue }
        else { [System.IO.File]::WriteAllBytes($wdP, $wdKeep[$wdP]) }
    }
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath, $script:ChatqRestartPath, (Join-Path $wdData 'spawned.txt') -Force -EA SilentlyContinue
}
