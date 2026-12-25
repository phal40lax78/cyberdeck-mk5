<#
VS Code tasks on the panel, against a real VS Code: the tiles, Delete, Open,
Go on, Clear and Queue a task... (TESTING.md, "VS Code extension").
A real VS Code window with a profile of its own runs this repo's extension
code (real-tasks-probe.js) on a throwaway folder with stand-in tasks; the real
`chatq-overlay.exe --host` and its panel run cloaked on a sandbox, and a click
is a line of the panel's CHATQ_PANEL_DRIVE pipe. No real mouse or keyboard.

Run:   powershell -NoProfile -ExecutionPolicy Bypass -File tests/live/real-tasks.ps1 -Real [-Only real-tasks.1] [-List] [-Exe <chatq-overlay.exe>] [-Code <Code.exe>]
Without -Real nothing is started: a VS Code window comes up on the screen, and
Queue a task... asks Windows to bring it to the front. The scenarios share
nothing, so each can run in a process of its own at the same time.
The exe is the live target dir's (built first when older than the sources).

Stays by hand: a real mouse click, the window seen coming to the front, and
the repo's own Package and Install. Exit code = the number of FAIL lines.
#>
param([string[]]$Only, [switch]$List, [switch]$Real, [string]$Exe, [string]$Code = "$env:LOCALAPPDATA\Programs\Microsoft VS Code\Code.exe")
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')
# overlay-host-a.ps1's functions, none of its scenarios
$ast = [Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot 'overlay-host-a.ps1'), [ref]$null, [ref]$null)
foreach ($f in $ast.FindAll({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] }, $false)) { . ([scriptblock]::Create($f.Extent.Text)) }
$script:Exe = $Exe
$script:HaRoot = Get-LiveRoot
$script:HaRigs = [System.Collections.ArrayList]::new()
$script:HaNtfys = [System.Collections.ArrayList]::new()

# ---- the window and the panel --------------------------------------------------

function Put($Path, $Text) { [IO.File]::WriteAllText($Path, $Text, [Text.UTF8Encoding]::new($false)) }

# a task through tools\task.ps1, as this repo's own
function New-RtTask($Label, $Run) {
    [ordered]@{ label = $Label; type = 'process'; command = 'powershell'
        args = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', "& tools\task.ps1 { & .\$Run }")
        options = @{ cwd = '${workspaceFolder}' }; problemMatcher = @(); presentation = @{ reveal = 'always'; panel = 'shared'; clear = $true } }
}

# the folder with its tasks, VS Code on it, the host and its panel; $script:rig,
# $ws, $io, $vs and $ov are the running scenario's
function Start-Rt([string]$Id) {
    $script:rig = New-HaRig $Id @{ recent = 3; hudSize = 50 } @{ autoContinue = 'off' }
    $root = $rig.Root
    $script:io = Join-Path $root 'io'; $script:ws = Join-Path $rig.Work 'web'; $script:asked = 0; $script:vs = $null
    $probe = Join-Path $root 'probe'
    foreach ($d in $io, $probe, "$ws\.vscode", "$ws\tools", "$ws\out", "$root\ud\User") { $null = New-Item -ItemType Directory -Force $d }
    Copy-Item (Join-Path $PSScriptRoot 'real-tasks-probe.js') "$probe\run.js"
    Put "$probe\main.js" 'exports.activate = () => {};'
    Put "$probe\package.json" '{"name":"real-tasks","publisher":"probe","version":"0.0.1","engines":{"vscode":"^1.90.0"},"main":"./main.js","activationEvents":["*"]}'
    Put "$probe\cfg.json" (ConvertTo-Json @{ ext = (Join-Path $script:HaRoot 'extension'); data = $rig.Data; io = $io })
    Copy-Item (Join-Path $script:HaRoot 'tools\task.ps1') "$ws\tools"
    Put "$ws\slow.ps1" "`$ErrorActionPreference = 'Stop'`n'began' | Set-Content out\package-began`nping -n 90 127.0.0.1 | Out-Null`nif (`$LASTEXITCODE) { throw 'ping' }`n'end' | Set-Content out\package-ended`n"
    Put "$ws\install.ps1" "'ran' | Add-Content out\install-ran`nStart-Sleep 3`n"
    Put "$ws\plain.ps1" "Start-Sleep 4`n"
    Put "$ws\bad.ps1" "Start-Sleep 1`nexit 3`n"
    Put "$ws\deaf.js" "process.on('SIGINT', () => {}); setTimeout(() => {}, 90000);"
    # run with -File, whose 0 holds the queue; and one that ignores Ctrl+C
    $plain = New-RtTask 'Plain' 'x'; $plain.args = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'plain.ps1')
    $deaf = New-RtTask 'Deaf' 'x'; $deaf.command = 'node'; $deaf.args = @('deaf.js')
    $tasks = @((New-RtTask '$(package) Package' 'slow.ps1'), (New-RtTask '$(beaker) Install' 'install.ps1'), (New-RtTask 'Bad' 'bad.ps1'),
        (New-RtTask '$(package) Ask' 'slow.ps1 ${input:which}'), $plain, $deaf)
    Put "$ws\.vscode\tasks.json" (ConvertTo-Json -Depth 8 ([ordered]@{ version = '2.0.0'; tasks = $tasks
                inputs = @(@{ id = 'which'; type = 'pickString'; description = 'which'; options = @('one', 'two') }) }))
    Put "$root\ud\User\settings.json" '{"telemetry.telemetryLevel":"off","update.mode":"none","extensions.autoUpdate":false,"extensions.autoCheckUpdates":false,"workbench.startupEditor":"none","chat.disableAIFeatures":true,"terminal.integrated.confirmOnExit":"never","terminal.integrated.confirmOnKill":"never","git.enabled":false,"task.allowAutomaticTasks":"off","terminal.integrated.enablePersistentSessions":false}'

    $script:vs = Start-Process $Code -PassThru -ArgumentList @("--extensionDevelopmentPath=`"$probe`"", "--extensionTestsPath=`"$probe\run.js`"",
        "--user-data-dir=`"$root\ud`"", "--extensions-dir=`"$root\xd`"", '--disable-workspace-trust', '--disable-gpu', '--skip-welcome', '--skip-release-notes', '--disable-updates', "`"$ws`"")
    if (-not (Wait-HaFor { Test-Path "$io\ready.json" } 90000)) { throw "VS Code is not ready $(Get-RtFatal)" }
    $script:web = New-HaChat $rig 'Web chat' 'web' 30; Set-HaSession $rig $web (Start-HaFakeProc $rig 'claude') 'idle' -SecondsAgo 1800
    $busy = New-HaChat $rig 'Busy chat' 'app' 1; Set-HaSession $rig $busy (Start-HaFakeProc $rig 'claude') 'busy'
    $script:ov = Start-HaHost $rig @{ disguise = $true }
    Write-Host "NOTE $Id : VS Code $((Get-Content "$io\ready.json" -Raw | ConvertFrom-Json).version), rows: $(Get-RtOrder)"
}

function Stop-Rt {
    try { $null = Ask 'quit' $null 8000 } catch { }
    if ($script:vs -and -not $script:vs.WaitForExit(15000)) { $null = taskkill /PID $script:vs.Id /T /F }
    foreach ($f in 'overlay-panel.log', 'overlay.log') {
        $p = Join-Path $rig.Data "logs\$f"
        if (Test-Path $p) { Write-Host "--- $f"; (Read-LiveFile $p) -split "`r?`n" | Where-Object { $_ -match 'task|open:|error|panic|drive' } | Select-Object -Last 30 | ForEach-Object { Write-Host $_ } }
    }
    Remove-HaRig $rig
}

function Get-RtFatal { if (Test-Path "$io\fatal.txt") { Get-Content "$io\fatal.txt" -Raw } }

# one ask of real-tasks-probe.js, answered
function Ask([string]$Do, $Arg, [int]$Timeout = 30000) {
    $n = ++$script:asked
    Put "$io\ask-$n.tmp" (ConvertTo-Json @{ do = $Do; arg = $Arg } -Compress); Move-Item "$io\ask-$n.tmp" "$io\ask-$n.json"
    if (-not (Wait-HaFor { Test-Path -LiteralPath "$io\ans-$n.json" } $Timeout)) { throw "VS Code did not answer '$Do' $(Get-RtFatal)" }
    $a = Get-Content -LiteralPath "$io\ans-$n.json" -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($a.error) { throw "$Do`: $($a.error)" }
    $a.ok
}

# ---- what the panel shows ------------------------------------------------------

function Get-RtRows { @((Get-HaSnap $rig).rows) }
function Get-RtTasks { @(Get-RtRows | Where-Object { $_.kind -eq 'task' }) }
function Row([string]$Title, [string]$Status) { Get-RtTasks | Where-Object { $_.title -eq $Title -and (-not $Status -or $_.status -eq $Status) } | Select-Object -First 1 }
function Get-RtOrder { (Get-RtRows | ForEach-Object { "$($_.title)[$($_.status)]" }) -join ' > ' }
function Wait-RtNone([int]$Ms = 12000) { Wait-HaFor { (Get-RtTasks).Count -eq 0 } $Ms }

# VS Code itself has nothing running or queued, and then no tile: a task has
# none for its first 2 s, so no tile alone says too little
function Wait-RtQuiet([int]$Ms) {
    $script:heard = @()
    $q = Wait-HaFor { $l = Ask 'look'; $script:heard += @($l.logs); -not $l.busy -and -not @($l.runs).Count } $Ms
    $q -and (Wait-RtNone 6000)
}
function Format-RtLog($Logs) { "log: $(@($Logs | Where-Object { $_ -match 'task' }) -join ' / ')" }

# Install has run and ended well: its tile stays as done, unread, till $Read is
# done to it. Another terminal in front first, whose own look reads it
function Test-RtDone([string]$Id, [scriptblock]$Read) {
    $ran = Wait-HaFor { Test-Path "$ws\out\install-ran" } 10000
    $null = Ask 'other'
    $ok = Wait-HaFor { Row 'Install' 'idle' } 12000
    $r = Row 'Install'
    Check "$Id-done" ($ran -and $ok -and $r.unread -and $r.stateWords -eq 'done' -and $r.exitCode -eq 0) "Install ended, its tile stays: $($r.stateWords), unread $($r.unread): $(Get-RtOrder)"
    # the panel draws a change a little after the snapshot has it
    Start-Sleep 2
    if ($r) { & $Read $r.key }
}

# a click on the card of the row of $Key: the pointer rested on it, by the
# panel's own seam, until its card is up
function Hit([string]$Key, [string]$Line) {
    $up = $false
    for ($i = 0; $i -lt 6 -and -not $up; $i++) {
        $null = Send-HaDrive $ov 'hover -' -SettleMs 200
        $null = Send-HaDrive $ov "hover $Key" -SettleMs 500
        $up = Wait-HaFor { [string](Get-LiveUi $ov).drawn.chip -eq $Key } 3000
    }
    if (-not $up) { Write-Host "NOTE no card for $Key" }
    $null = Send-HaDrive $ov $Line -SettleMs 100
}

# a pick of the row's menu: the row swiped open, its dots clicked, once the
# panel has drawn it: the snapshot has a new row a little earlier
function Pick([string]$Key, [string]$Act) {
    if (-not (Wait-HaFor { $u = (Get-LiveUi $ov).drawn; $Key -in (@($u.items) + @($u.quests)) } 10000)) { Write-Host "NOTE $Key is not drawn" }
    Start-Sleep -Milliseconds 500
    foreach ($l in "row-press $Key", "row-move $Key 100 0", "row-move $Key 260 0", 'row-release') { $null = Send-HaDrive $ov $l -SettleMs 300 }
    $null = Send-HaDrive $ov "more-click $Key" -SettleMs 500
    $null = Send-HaDrive $ov "menu $Act $Key" -SettleMs 300
}

function Clear-Rt { Remove-Item "$ws\out\*" -Force -ErrorAction SilentlyContinue; $null = Ask 'look' }

# ---- the scenarios ---------------------------------------------------------------

# $Run on a window and a panel of its own; a HAND line without -Real
function Use-Rt([string]$Id, [scriptblock]$Run) {
    if (-not $Real) { Hand $Id 'run with -Real (opens a real VS Code window)'; return }
    try { Start-Rt $Id; & $Run } finally { Stop-Rt }
}

function Test-RtView([string]$Id, [string]$View) {
    if ($View -eq 'Character') { $null = Send-HaDrive $ov 'hotkey disguise' -SettleMs 3000 }
    Check "$Id.view" ([bool](Get-LiveUi $ov).drawn.hud -eq ($View -eq 'Character')) "$View view is up"

    Clear-Rt
    $null = Ask 'queue' @('$(package) Package', '$(beaker) Install')
    $ok = Wait-HaFor { (Row 'Package' 'running') -and (Row 'Install' 'queued') -and (Test-Path "$ws\out\package-began") } 20000
    Check "$Id.rows" $ok "a running and a queued task are rows: $(Get-RtOrder)"
    $t = @(Get-RtRows | ForEach-Object { [string]$_.title }) -join ','
    Check "$Id.order" ($t -match '^Package,Install,.*Busy chat.*Web chat') "tasks first, then the busy chat, then the idle one: $t"
    Start-Sleep -Milliseconds 1200
    $rows = Get-RtRows
    $u = (Get-LiveUi $ov).drawn
    $seen = @(@($u.items) + @($u.quests) | Where-Object { $_ -in @($rows.key) } | Select-Object -Unique)
    Check "$Id.drawn" ($seen.Count -ge 4 -and $seen[0] -eq (Row 'Package').key -and $seen[1] -eq (Row 'Install').key) "drawn in that order: $(@($seen | ForEach-Object { $k = $_; ($rows | Where-Object { $_.key -eq $k }).title }) -join ' > ')"

    Hit (Row 'Package').key 'key key:delete'
    $w = [Diagnostics.Stopwatch]::StartNew(); $gone = Wait-RtNone; $ms = $w.ElapsedMilliseconds
    Start-Sleep 4
    $l = Ask 'look'
    Check "$Id.delete" ($gone -and -not $l.busy -and -not @($l.runs).Count) "Delete stopped Package and both tiles went, $ms ms"
    Check "$Id.delete-ran" (-not (Test-Path "$ws\out\package-ended") -and -not (Test-Path "$ws\out\install-ran")) 'Package did not finish, Install never ran'
    Check "$Id.delete-said" (@($l.warned | Where-Object { $_ -match 'Package was stopped\. Not run: Install' }).Count -eq 1 -and -not (@($l.logs) -match 'handed to the overlay|terminated')) "by Ctrl+C, Install named as not run, no alert. $(Format-RtLog $l.logs)"

    Clear-Rt
    $null = Ask 'queue' @('$(package) Package', '$(beaker) Install')
    $null = Wait-HaFor { (Row 'Package' 'running') -and (Row 'Install' 'queued') } 20000
    Hit (Row 'Install').key 'key key:delete'
    Check "$Id.delete-queued" (Wait-HaFor { -not (Row 'Install') -and (Row 'Package' 'running') } 10000) "Delete on queued Install took it out, Package runs on: $(Get-RtOrder)"
    $was = Ask 'other'
    Hit (Row 'Package').key 'key key:open'
    Start-Sleep 3
    $l = Ask 'look'
    Check "$Id.open" ($was -eq 'other' -and $l.active -match 'Package') "Open brought the task's terminal forward: '$was' > '$($l.active)'"
    $null = Wait-HaFor { -not (Get-LiveUi $ov).drawn.opening } 15000
    Hit (Row 'Package').key 'key key:delete'
    Check "$Id.delete-again" (Wait-RtNone) 'and Package stopped again'

    # a queue held after a -File task: Go on, then Clear
    foreach ($act in 'go', 'clear') {
        Clear-Rt
        $null = Ask 'queue' @('Plain', '$(beaker) Install')
        $ok = Wait-HaFor { (Get-RtTasks | Where-Object { $_.status -eq 'waiting' }) -and (Row 'Install' 'queued') } 25000
        $h = Get-RtTasks | Where-Object { $_.status -eq 'waiting' } | Select-Object -First 1
        Check "$Id.held" ($ok -and (Get-RtRows)[0].key -eq $h.key -and -not (Test-Path "$ws\out\install-ran")) "Plain ended, the queue is held at the very top: $(Get-RtOrder)"
        $line = if ($View -eq 'Panel') { "click task-$act" } elseif ($act -eq 'go') { 'key key:read' } else { 'key key:delete' }
        Hit $h.key $line
        if ($act -eq 'go') { Test-RtDone "$Id.$act" { param($k) Hit $k $(if ($View -eq 'Panel') { 'key key:read' } else { 'key key:delete' }) } }
        $gone = Wait-RtQuiet 15000
        Start-Sleep 1
        $ran = Test-Path "$ws\out\install-ran"
        Check "$Id.$act" ($gone -and ($ran -eq ($act -eq 'go')) -and -not (Ask 'look').busy) "'$line': Install $(('did not run', 'ran')[[int]$ran]), tiles gone"
    }
}

$sc = [ordered]@{}
$sc['real-tasks.1'] = @{ What = 'Panel view: the tiles and their order, Delete, Open, Go on, Clear'; Run = { Use-Rt 'real-tasks.1' { Test-RtView $Id 'Panel' } } }
$sc['real-tasks.2'] = @{ What = 'Character view: the same'; Run = { Use-Rt 'real-tasks.2' { Test-RtView $Id 'Character' } } }

$sc['real-tasks.3'] = @{ What = 'Delete on a task deaf to Ctrl+C and on one still asking its question; the question dismissed; a failed task alerts and stays till it is read'; Run = { Use-Rt 'real-tasks.3' {
        $null = Ask 'queue' @(, 'Deaf')
        $null = Wait-HaFor { Row 'Deaf' 'running' } 20000
        Hit (Row 'Deaf').key 'key key:delete'
        $st = Wait-HaFor { (Row 'Deaf').stopping } 6000
        $w = [Diagnostics.Stopwatch]::StartNew(); $gone = Wait-RtNone 20000
        $l = Ask 'look'
        Check "$id.deaf" ($st -and $gone -and @($l.logs) -match 'did not end by Ctrl\+C - terminated') "said to be stopping, ended by Terminate $($w.ElapsedMilliseconds) ms on. $(Format-RtLog $l.logs)"

        Clear-Rt
        $null = Ask 'queue' @(, '$(package) Ask')
        $ok = Wait-HaFor { (Row 'Ask').starting } 15000
        Hit (Row 'Ask').key 'key key:delete'
        $st = Wait-HaFor { (Row 'Ask').stopping } 6000
        $null = Ask 'accept'
        $w = [Diagnostics.Stopwatch]::StartNew(); $gone = Wait-RtQuiet 8000
        Check "$id.asking" ($ok -and $st -and $gone -and -not (Test-Path "$ws\out\package-ended")) "deleted before its question was answered: starting $ok, stopping $st, gone $gone in $($w.ElapsedMilliseconds) ms. $(Format-RtLog $heard)"

        Clear-Rt
        $null = Ask 'queue' @(, '$(package) Ask')
        $null = Wait-HaFor { (Row 'Ask').starting } 8000
        $null = Ask 'dismiss'
        Check "$id.dismissed" (Wait-RtQuiet 8000) "the question dismissed, the queue ends by itself. $(Format-RtLog $heard)"

        Clear-Rt
        $null = Ask 'queue' @(, 'Bad')
        Start-Sleep 5
        $l = Ask 'look'
        Check "$id.control" (@(@($l.logs) -match "'Bad' ended, exit 3.*handed to the overlay").Count -eq 1) "a failed task does alert. $(Format-RtLog $l.logs)"
        $r = Row 'Bad'
        $said = [string](Get-LiveUi $ov).drawn.said
        Check "$id.failed" ($r.status -eq 'cutoff' -and $r.stateWords -eq 'failed, exit 3' -and (Get-RtRows)[0].key -eq $r.key) "it stays, at the very top: $($r.stateWords): $(Get-RtOrder)"
        Check "$id.failed-said" ($said -match 'Bad failed, exit 3') "and is spoken of: '$said'"
        Start-Sleep 6
        $l = Ask 'look'
        Check "$id.failed-stays" ($l.active -match 'Bad' -and (Row 'Bad').key -eq $r.key) "its terminal in front does not read it (window focused: $($l.focused))"
        $null = Ask 'queue' @(, 'Bad')
        $ok = Wait-HaFor { $n = Row 'Bad' 'cutoff'; $n -and $n.key -ne $r.key } 15000
        Check "$id.again" ($ok -and @(Get-RtTasks).Count -eq 1) "run again, only the new run is there: $(Get-RtOrder)"
        $was = Ask 'other'
        Hit (Row 'Bad').key 'key key:open'
        $gone = Wait-RtNone
        $l = Ask 'look'
        Check "$id.failed-open" ($was -eq 'other' -and $gone -and $l.active -match 'Bad') "Open brings its terminal and reads it: '$was' > '$($l.active)', gone $gone"

        $null = Ask 'queue' @(, '$(beaker) Install')
        $ok = Wait-HaFor { Row 'Install' 'idle' } 20000
        $gone = Wait-RtNone 9000
        $l = Ask 'look'
        Check "$id.looked-at" ($ok -and $gone -eq [bool]$l.focused) "ended well with its terminal in front: seen as done $ok, read by itself $gone, window focused $($l.focused)"
    } } }

$sc['real-tasks.4'] = @{ What = 'Queue a task... in a chat''s menu and in a task''s opens the list; Show, Go on and Clear by the menu'; Run = { Use-Rt 'real-tasks.4' {
        $null = Ask 'tabs'
        $ok = Wait-HaFor { @((Get-HaSnap $rig).ui.windows).Count -gt 0 } 15000
        Check "$id.window" $ok "the window is known by its folder: $(ConvertTo-Json @((Get-HaSnap $rig).ui.windows) -Compress)"
        Start-Sleep 1
        $before = Ask 'list'
        Pick $web.Key 'queue'
        $ok = Wait-HaFor { @((Ask 'list').items).Count -gt 0 } 10000
        $l = Ask 'list'
        Check "$id.chat" (-not $before.open -and $ok -and @($l.items) -contains '$(package) Package') "from the chat's menu, nothing running: the list is open with $(@($l.items) -join ', ')"
        $null = Ask 'take' @(, '$(package) Package')
        $ok = Wait-HaFor { Row 'Package' 'running' } 20000
        Check "$id.taken" $ok "its first pick starts at once: $(Get-RtOrder)"
        Pick (Row 'Package').key 'queue'
        $ok = Wait-HaFor { @((Ask 'list').items).Count -gt 0 } 10000
        $null = Ask 'take' @(, '$(beaker) Install')
        Check "$id.task" ($ok -and (Wait-HaFor { Row 'Install' 'queued' } 8000)) "from the task's own menu, Install queued behind it: $(Get-RtOrder)"
        $was = Ask 'other'
        Pick (Row 'Package').key 'show'
        $ok = Wait-HaFor { (Ask 'look').active -match 'Package' } 6000
        Check "$id.show" ($was -eq 'other' -and $ok) "Show in VS Code, by the menu: its terminal comes forward"
        Hit (Row 'Package').key 'key key:delete'
        $null = Wait-RtNone
        foreach ($act in 'go', 'clear') {
            Clear-Rt
            $null = Ask 'queue' @('Plain', '$(beaker) Install')
            $null = Wait-HaFor { Get-RtTasks | Where-Object { $_.status -eq 'waiting' } } 25000
            Pick (Get-RtTasks | Where-Object { $_.status -eq 'waiting' } | Select-Object -First 1).key $act
            if ($act -eq 'go') { Test-RtDone "$id.$act" { param($k) Pick $k 'read' } }
            $gone = Wait-RtQuiet 15000
            Check "$id.$act" ($gone -and ((Test-Path "$ws\out\install-ran") -eq ($act -eq 'go'))) "by the menu, tiles gone: $gone"
        }
    } } }

if ($Real -and -not $List) { $script:Exe = Get-LiveOverlayExe -Exe $script:Exe }
try { $exit = Invoke-LiveScenarios -Script 'real-tasks' -Scenarios $sc -Only $Only -List:$List } finally { Stop-HaAll }
exit $exit
