# tests/sections/overlay-act.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# --- the Rust host's acting steps (src/overlay-step.ps1, native/SPEC.md 3.10) -
Section 'the Rust host''s acting steps'

# Each a step as the Rust host starts one, on a copy of the tool with data
# and a Claude home of its own, as the overlay-step section runs its looks:
# In written, the step run with no window, its exit code and Out read back.
$oaPs = (Get-Process -Id $PID).Path
$oaPw7 = if ($PSVersionTable.PSEdition -eq 'Core') { $oaPs } else {
    $c = Get-Command pwsh -CommandType Application -EA SilentlyContinue | Select-Object -First 1
    if ($c) { $c.Source } elseif (Test-Path -LiteralPath 'C:\pwsh7\pwsh.exe') { 'C:\pwsh7\pwsh.exe' } else { $null }
}
$oaPs51 = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$oaStart = (Get-Process -Id $PID).StartTime.ToUniversalTime().Ticks
$oaN = 0
function Invoke-OaStep([string]$Root, $Q, [string]$Exe = $oaPs) {
    $script:oaN++
    $in = Join-Path $Root "data\native\ostep-$PID-$($script:oaN).in.json"
    $out = Join-Path $Root "data\native\ostep-$PID-$($script:oaN).out.json"
    $text = if ($Q -is [string]) { $Q } else { $Q | ConvertTo-Json -Depth 8 }
    [System.IO.File]::WriteAllText($in, $text, $utf8)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$(Join-Path $Root 'src\overlay-step.ps1')`" -In `"$in`" -Out `"$out`" -Watcher $PID -WatcherStart $oaStart"
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.EnvironmentVariables['CLAUDE_CONFIG_DIR'] = Join-Path $Root 'claude'
    $p = [System.Diagnostics.Process]::Start($psi)
    $done = $p.WaitForExit(120000)
    if (-not $done) { $p.Kill(); $null = $p.WaitForExit(10000) }
    $t = Read-TestFile $out
    Remove-Item -LiteralPath $in, $out -Force -EA SilentlyContinue
    [pscustomobject]@{ Exit = $(if ($done) { $p.ExitCode } else { 'hung' }); Text = $t; Out = $(if ($t) { $t | ConvertFrom-Json } else { $null }) }
}
function New-OaIn([string]$Op, $A) { [ordered]@{ v = 1; op = $Op; version = $script:ChatVersion; hostPid = $PID; args = $A } }
# an answer's say, each event as one line: its kind and its fields, sorted
function Format-OaSay($R) {
    @(foreach ($e in @($R.Out.result.say)) {
            if (-not $e) { continue }
            ((@($e.PSObject.Properties | Sort-Object Name | ForEach-Object { "$($_.Name)=$(@($_.Value) -join ',')" })) -join ';')
        })
}
function Test-OaGood($R) { $R.Exit -eq 0 -and $R.Out.ok -eq $true -and $null -ne $R.Out.result -and $R.Out.result.PSObject.Properties['request'] -and $null -eq $R.Out.result.request }

$oaRoot = Join-Path $sb 'overlay-act'
Remove-Item -LiteralPath $oaRoot -Recurse -Force -EA SilentlyContinue
foreach ($d in 'data\native', 'claude\sessions') { $null = New-Item -ItemType Directory -Path (Join-Path $oaRoot $d) -Force }
Copy-Item -LiteralPath (Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1') -Destination $oaRoot -Force
Copy-Item -LiteralPath (Join-Path $sb 'tool\src') -Destination $oaRoot -Recurse -Force
Copy-SuiteBin $oaRoot
$oaHome = Join-Path $oaRoot 'claude'
$oaProj = Join-Path $work 'projA'
$oaLog = Join-Path $oaRoot 'data\logs\overlay.log'
$oaCfg = Join-Path $oaRoot 'data\config.json'
$oaReadLog = { if (Test-Path -LiteralPath $oaLog) { [System.IO.File]::ReadAllText($oaLog) } else { '' } }
$oaReadCfg = { Get-Content -LiteralPath $oaCfg -Raw | ConvertFrom-Json }

# --- delete ---------------------------------------------------------------
# A chat no one has open, deleted as the headless host's verb deletes it
# (Remove-ChatOverlayRow): its transcript gone, said in a said marker
# alone (no balloon), the delete logged by the step itself, done. Then a row gone
# from the snapshot, and one at work: nothing deleted, said so, not done.
$oaId = [guid]::NewGuid().ToString()
$oaPath = New-FakeChat $oaProj $oaId 'Act chat' 2 @('hello') -HomeDir $oaHome
$oaRow = [ordered]@{ key = "s:$oaId"; kind = 'session'; sessionId = $oaId; status = 'idle'; where = 'vscode'; cwd = $oaProj; title = 'Act chat' }
$r = Invoke-OaStep $oaRoot (New-OaIn 'delete' ([ordered]@{ verb = "delete s:$oaId"; row = $oaRow; claudeHome = $oaHome; closing = $false }))
$oaBad = @()
$s = @(Format-OaSay $r)
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true) { $oaBad += "exit $($r.Exit) / $($r.Text)" }
if (Test-Path -LiteralPath $oaPath) { $oaBad += 'the transcript is still there' }
if (($s -join ' | ') -cne "about=s:$oaId;kind=said;ms=5000;said=delete;text=Deleted ""Act chat"".;tone=dim") { $oaBad += "say $($s -join ' | ')" }
if (-not (& $oaReadLog).Contains("  delete: $($oaId.Substring(0, 8)) deleted`n")) { $oaBad += "log $(& $oaReadLog)" }
$r = Invoke-OaStep $oaRoot (New-OaIn 'delete' ([ordered]@{ verb = 'delete s:gone'; row = $null; claudeHome = $oaHome }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $false -or ((Format-OaSay $r) -join ' | ') -cne 'about=s:gone;kind=said;ms=20000;said=delete;text=Nothing deleted - that chat is not on the panel any more.;tone=warn') { $oaBad += "gone: $($r.Text)" }
$oaId2 = [guid]::NewGuid().ToString()
$oaPath2 = New-FakeChat $oaProj $oaId2 'Busy chat' 2 @('hello') -HomeDir $oaHome
$oaBusy = [ordered]@{ key = "s:$oaId2"; kind = 'session'; sessionId = $oaId2; status = 'busy'; where = 'vscode'; cwd = $oaProj; title = 'Busy chat' }
$r = Invoke-OaStep $oaRoot (New-OaIn 'delete' ([ordered]@{ verb = "delete s:$oaId2"; row = $oaBusy; claudeHome = $oaHome }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $false -or -not (Test-Path -LiteralPath $oaPath2) -or ((Format-OaSay $r) -join ' | ') -notlike '*text=Nothing deleted - not while the chat works or waits on you*tone=warn') { $oaBad += "busy: $($r.Text)" }
Check 'a delete as a step: an idle chat deleted, said in a said marker (no balloon) and logged, done; a row gone or at work kept and said so, not done; no request' (-not $oaBad) ($oaBad -join ' || ')

# --- archive --------------------------------------------------------------
# The same verb, put away rather than deleted (Remove-ChatOverlayRow
# -Archive): the transcript moved to data/archive with its manifest, said in
# a balloon and a said marker of kind archive, logged, done. A row gone from
# the snapshot, or at work: nothing archived, said so in archive's words,
# not done.
$oaBad = @()
$oaId3 = [guid]::NewGuid().ToString()
$oaPath3 = New-FakeChat $oaProj $oaId3 'Arc chat' 2 @('hello') -HomeDir $oaHome
$oaRow3 = [ordered]@{ key = "s:$oaId3"; kind = 'session'; sessionId = $oaId3; status = 'idle'; where = 'vscode'; cwd = $oaProj; title = 'Arc chat' }
$r = Invoke-OaStep $oaRoot (New-OaIn 'archive' ([ordered]@{ verb = "archive s:$oaId3"; row = $oaRow3; claudeHome = $oaHome; closing = $false }))
$s = @(Format-OaSay $r)
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true) { $oaBad += "exit $($r.Exit) / $($r.Text)" }
if (Test-Path -LiteralPath $oaPath3) { $oaBad += 'the transcript is still there' }
if (-not (Test-Path -LiteralPath (Join-Path $oaRoot "data\archive\claude\$oaId3\manifest.json"))) { $oaBad += 'no manifest' }
if (($s -join ' | ') -cne "click=;icon=None;keys=;kind=balloon;ms=6000;text=Archived ""Arc chat"".;title=Mk.5 | about=s:$oaId3;kind=said;ms=5000;said=archive;text=Archived ""Arc chat"".;tone=dim") { $oaBad += "say $($s -join ' | ')" }
if (-not (& $oaReadLog).Contains("  archive: $($oaId3.Substring(0, 8)) archived`n")) { $oaBad += "log $(& $oaReadLog)" }
$r = Invoke-OaStep $oaRoot (New-OaIn 'archive' ([ordered]@{ verb = 'archive s:gone'; row = $null; claudeHome = $oaHome }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $false -or ((Format-OaSay $r) -join ' | ') -cne 'about=s:gone;kind=said;ms=20000;said=archive;text=Nothing archived - that chat is not on the panel any more.;tone=warn') { $oaBad += "gone: $($r.Text)" }
$r = Invoke-OaStep $oaRoot (New-OaIn 'archive' ([ordered]@{ verb = "archive s:$oaId2"; row = $oaBusy; claudeHome = $oaHome }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $false -or -not (Test-Path -LiteralPath $oaPath2) -or ((Format-OaSay $r) -join ' | ') -notlike '*said=archive;text=Nothing archived - not while the chat works or waits on you*tone=warn') { $oaBad += "busy: $($r.Text)" }
Check 'an archive as a step: an idle chat archived, said in a balloon and a said marker of kind archive and logged, done; a row gone or at work kept and said so, not done; no request' (-not $oaBad) ($oaBad -join ' || ')

# --- reload-answer --------------------------------------------------------
# The window's ask answered (Write-ChatReloadAnswer), said about its
# window, done; an ask no window has now is logged and not done.
$oaBad = @()
$oaAsks = @([ordered]@{ pid = 4321; id = 'r1'; window = 'Win A' })
$r = Invoke-OaStep $oaRoot (New-OaIn 'reload-answer' ([ordered]@{ verb = 'reload-answer 4321:r1 reload'; reloads = $oaAsks }))
$oaAns = Read-TestFile (Join-Path $oaRoot 'data\reload-answer\4321.json')
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true -or ((Format-OaSay $r) -join ' | ') -cne 'about=reload:4321;kind=said;ms=6000;said=reload;text=Win A reloads - within 2 s;tone=dim') { $oaBad += "answered: $($r.Text)" }
if (-not $oaAns -or ($oaAns | ConvertFrom-Json).id -cne 'r1' -or ($oaAns | ConvertFrom-Json).answer -cne 'reload') { $oaBad += "answer file $oaAns" }
if (-not (& $oaReadLog).Contains("  reload: reload, to the window of pid 4321`n")) { $oaBad += 'not logged' }
$r = Invoke-OaStep $oaRoot (New-OaIn 'reload-answer' ([ordered]@{ verb = 'reload-answer 4321:r9 later'; reloads = $oaAsks }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $false -or @($r.Out.result.say).Count -ne 0 -or -not (& $oaReadLog).Contains("  reload: later, for an ask no window has now`n")) { $oaBad += "no ask: $($r.Text)" }
Check 'a reload answer as a step: the answer file written, said about the window and logged, done; one for an ask no window has logged, nothing said, not done' (-not $oaBad) ($oaBad -join ' || ')

# --- config ---------------------------------------------------------------
# A setting saved as the panel's box saves it, clamped, and logged; done,
# nothing said
$oaBad = @()
$r = Invoke-OaStep $oaRoot (New-OaIn 'config' ([ordered]@{ verb = 'config maxRows 99' }))
$r2 = Invoke-OaStep $oaRoot (New-OaIn 'config' ([ordered]@{ verb = 'config opacity 0.1' }))
foreach ($x in $r, $r2) { if (-not (Test-OaGood $x) -or $x.Out.result.done -ne $true -or @($x.Out.result.say).Count -ne 0) { $oaBad += "step: $($x.Text)" } }
$c = & $oaReadCfg
if ($c.overlay.maxRows -ne 30 -or $c.overlay.opacity -ne 0.3) { $oaBad += "config $($c | ConvertTo-Json -Compress)" }
if (([regex]::Matches((& $oaReadLog), 'settings: (maxRows|opacity) from the panel')).Count -ne 2) { $oaBad += 'not logged' }
Check 'a setting as a step: saved to config.json''s overlay section, clamped as the panel''s box clamps it, logged, done, nothing said' (-not $oaBad) ($oaBad -join ' || ')

# --- the auto-continue switch -----------------------------------------------
# Set for every host (Set-ChatqAutoContinue), logged, done. Set on, the
# notice is said once - not while a close by hand is on its way, which
# leaves it for later - and data/auto-continue.json then says it was.
$oaBad = @()
$oaAuto = Join-Path $oaRoot 'data\auto-continue.json'
$oaNoticed = { $t = Read-TestFile $oaAuto; [bool]($t -and ($t | ConvertFrom-Json).noticed) }
$r = Invoke-OaStep $oaRoot (New-OaIn 'auto-on' ([ordered]@{ verb = 'auto-on'; closing = $true }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true -or @($r.Out.result.say).Count -ne 0 -or (& $oaReadCfg).autoContinue -cne 'on' -or (& $oaNoticed)) { $oaBad += "closing: $($r.Text)" }
$r = Invoke-OaStep $oaRoot (New-OaIn 'auto-off' ([ordered]@{ verb = 'auto-off' }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true -or @($r.Out.result.say).Count -ne 0 -or (& $oaReadCfg).autoContinue -cne 'off') { $oaBad += "off: $($r.Text)" }
$r = Invoke-OaStep $oaRoot (New-OaIn 'auto-on' ([ordered]@{ verb = 'Auto-On'; closing = $false }))
$s = @(Format-OaSay $r)
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true -or $s.Count -ne 1 -or $s[0] -notlike 'click=;icon=None;keys=;kind=balloon;ms=10000;text=chatq now continues chats the usage limit cuts off*;title=Mk.5' -or -not (& $oaNoticed)) { $oaBad += "on: $($r.Text)" }
$r = Invoke-OaStep $oaRoot (New-OaIn 'auto-on' ([ordered]@{ verb = 'auto-on' }))
if (-not (Test-OaGood $r) -or @($r.Out.result.say).Count -ne 0) { $oaBad += "noticed: $($r.Text)" }
$oaL = & $oaReadLog
if (([regex]::Matches($oaL, '  auto-continue on from overlay-cmd\n')).Count -ne 2 -or -not $oaL.Contains("  auto-continue On from overlay-cmd`n") -or -not $oaL.Contains("  auto-continue off from overlay-cmd`n")) { $oaBad += 'not logged' }
# the notice a close left for later, alone: said once, the switch kept
Remove-Item -LiteralPath $oaAuto -Force -EA SilentlyContinue
$r = Invoke-OaStep $oaRoot (New-OaIn 'auto-notice' ([ordered]@{ verb = 'auto-notice' }))
$s = @(Format-OaSay $r)
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $false -or $s.Count -ne 1 -or $s[0] -notlike 'click=;icon=None;keys=;kind=balloon;ms=10000;text=chatq now continues chats the usage limit cuts off*' -or -not (& $oaNoticed) -or (& $oaReadCfg).autoContinue -cne 'on') { $oaBad += "notice: $($r.Text)" }
$r = Invoke-OaStep $oaRoot (New-OaIn 'auto-notice' ([ordered]@{ verb = 'auto-notice' }))
if (-not (Test-OaGood $r) -or @($r.Out.result.say).Count -ne 0) { $oaBad += "notice again: $($r.Text)" }
Check 'the auto-continue switch as a step: set in config.json, logged, done; on says the notice once - not while closing, which leaves it unnoticed - and notes it was said; auto-notice alone says it once, never done' (-not $oaBad) ($oaBad -join ' || ')

# --- crash continue -----------------------------------------------------------
# Set where config.json as it stands says otherwise (Set-ChatOverlayCrashVerb
# on Get-ChatOverlayConfig), logged, done; where it says so already, nothing
# written, not done. An on right after an off is set: each step sees the
# last one's write, as -OnCycle's second verb sees $ctx.Config
$oaBad = @()
$r = Invoke-OaStep $oaRoot (New-OaIn 'crash-off' ([ordered]@{ verb = 'crash-off' }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true -or @($r.Out.result.say).Count -ne 0 -or (& $oaReadCfg).autoContinueCrash -ne $false) { $oaBad += "off: $($r.Text)" }
$oaWas = Read-TestFile $oaCfg
$r = Invoke-OaStep $oaRoot (New-OaIn 'crash-off' ([ordered]@{ verb = 'crash-off' }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $false -or (Read-TestFile $oaCfg) -cne $oaWas) { $oaBad += "as it was: $($r.Text)" }
$r = Invoke-OaStep $oaRoot (New-OaIn 'crash-on' ([ordered]@{ verb = 'crash-on' }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true -or (& $oaReadCfg).autoContinueCrash -ne $true) { $oaBad += "on after off: $($r.Text)" }
$oaL = & $oaReadLog
if (([regex]::Matches($oaL, '  crash continue on from the panel\n')).Count -ne 1 -or ([regex]::Matches($oaL, '  crash continue off from the panel\n')).Count -ne 1) { $oaBad += 'not logged once each' }
Check 'crash continue as a step: set where config.json says otherwise, logged, done; where it says so already, config.json untouched, not done; an on right after an off set' (-not $oaBad) ($oaBad -join ' || ')

# --- answered jobs -----------------------------------------------------------
# The jobs a queue pass found answered in the chat (Close-ChatqAnsweredJobs'
# list), closed as a step: one still needs-input skipped, logged, done; one
# a reply requeued since, and one gone, left as they are. Then none to
# close: not done, nothing said.
$oaBad = @()
$oaQ = Join-Path $oaRoot 'data\queue'
$null = New-Item -ItemType Directory -Path $oaQ -Force
$oaJob = { param($id, $st) [System.IO.File]::WriteAllText((Join-Path $oaQ "$id.json"), ([ordered]@{ id = $id; seq = 7; state = $st; sessionId = 'a'; title = 'Answered'; history = @() } | ConvertTo-Json -Depth 4), $utf8) }
& $oaJob '20261029-101500-aa01' 'needs-input'
& $oaJob '20261029-101500-aa02' 'queued'
$r = Invoke-OaStep $oaRoot (New-OaIn 'answered-jobs' ([ordered]@{ ids = @('20261029-101500-aa01', '20261029-101500-aa02', '20261029-101500-aa03') }))
$oaJ1 = (Read-TestFile (Join-Path $oaQ '20261029-101500-aa01.json')) | ConvertFrom-Json
$oaJ2 = (Read-TestFile (Join-Path $oaQ '20261029-101500-aa02.json')) | ConvertFrom-Json
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true -or @($r.Out.result.say).Count -ne 0) { $oaBad += "step: $($r.Text)" }
if ($oaJ1.state -cne 'skipped' -or $oaJ1.result.reason -cne 'answered in the chat' -or $oaJ2.state -cne 'queued') { $oaBad += "jobs: $($oaJ1.state)/$($oaJ1.result.reason), $($oaJ2.state)" }
$oaL = & $oaReadLog
if (([regex]::Matches($oaL, '  job 20261029-101500-aa01 skipped: answered in the chat\n')).Count -ne 1 -or $oaL.Contains('aa02 skipped') -or $oaL.Contains('aa03 skipped')) { $oaBad += 'not logged once' }
$r = Invoke-OaStep $oaRoot (New-OaIn 'answered-jobs' ([ordered]@{ ids = @('20261029-101500-aa01', '20261029-101500-aa03') }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $false -or @($r.Out.result.say).Count -ne 0) { $oaBad += "again: $($r.Text)" }
Check 'answered jobs as a step: one still needs-input skipped as answered in the chat, logged, done; one requeued or gone left; again, not done' (-not $oaBad) ($oaBad -join ' || ')

# --- auto-chip ---------------------------------------------------------------
# The chip's don't continue for a row whose continue has gone already: the
# tray says so, as Invoke-ChatOverlayAutoChip says it, and the chip is done
$oaBad = @()
$oaChipRow = [ordered]@{ key = 's:chip1'; sessionId = 'c1c1c1c1-0000-4000-8000-000000000001'; kind = 'session'; title = 'Chip chat'; auto = [ordered]@{ jobId = '20261030-090000-zz99'; state = 'armed' } }
$r = Invoke-OaStep $oaRoot (New-OaIn 'auto-chip' ([ordered]@{ verb = 'auto-chip s:chip1 dont'; row = $oaChipRow; claudeHome = $oaHome }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true) { $oaBad += "chip: $($r.Text)" }
$oaSay = @(Format-OaSay $r)
if ($oaSay.Count -ne 1 -or $oaSay[0] -notlike '*kind=balloon*' -or $oaSay[0] -notlike '*text=That continue is gone already.*') { $oaBad += "chip say: $($oaSay -join ' | ')" }
if ((& $oaReadLog) -notlike "*auto-continue: don't continue c1c1c1c1 from the chip*") { $oaBad += 'chip log' }
# a row gone: logged as the panel verb logs it, not done
$r = Invoke-OaStep $oaRoot (New-OaIn 'auto-chip' ([ordered]@{ verb = 'auto-chip s:gone continue'; row = $null; claudeHome = $oaHome }))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $false -or @($r.Out.result.say).Count) { $oaBad += "chip gone: $($r.Text)" }
if ((& $oaReadLog) -notlike '*auto-chip: continue, for a row the panel has no more*') { $oaBad += 'chip gone log' }
Check 'an auto-chip step: the chip''s answer acted on (Invoke-ChatOverlayAutoChip), its balloon said back, done; a row gone logged, not done' (-not $oaBad) ($oaBad -join ' || ')

# --- live-alert --------------------------------------------------------------
# A live alert the Rust host's pass found due, sent by Send-ChatqLiveAlertFor:
# the outbox file as Update-ChatqLiveAlerts writes it. The outbox's lock is
# held here meanwhile, so no sender starts (Send-ChatqLiveAlert). A side
# chat sends nothing; a done you stopped yourself neither, logged.
$oaBad = @()
$oaOutbox = Join-Path $oaRoot 'data\outbox'
$oaLock = Join-Path $oaRoot 'data\outbox.lock'
$oaTx = { param([string]$Name, [object[]]$Recs) $f = Join-Path $oaRoot "data\$Name.jsonl"; [System.IO.File]::WriteAllText($f, ((@($Recs) | ForEach-Object { $_ | ConvertTo-Json -Compress -Depth 6 }) -join "`n") + "`n", $utf8); $f }
$oaRec = { param([string]$Type, $Content, [bool]$Side = $false) [ordered]@{ parentUuid = $null; isSidechain = $Side; type = $Type; message = [ordered]@{ role = $Type; content = $Content }; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); cwd = $oaProj; sessionId = 'x' } }
$oaWait = & $oaTx 'la-wait' @((& $oaRec 'user' 'do the thing'), (& $oaRec 'assistant' @([ordered]@{ type = 'tool_use'; id = 't1'; name = 'Bash'; input = @{} })))
$oaSide = & $oaTx 'la-side' @((& $oaRec 'user' 'a side question' $true))
$oaStop = & $oaTx 'la-stop' @((& $oaRec 'user' 'go'), (& $oaRec 'user' '[Request interrupted by user]'))
$oaAlert = {
    param([string]$Sid, [string]$Ev, [string]$Path)
    New-OaIn 'live-alert' ([ordered]@{
            sessionId = $Sid; event = $Ev; jobId = $null; claudeHome = $oaHome
            entries = @([ordered]@{ Cwd = $oaProj; Name = 'reg name'; WaitingFor = 'permission' })
            text = [ordered]@{ path = $Path; customTitle = 'Alert chat'; sidecar = $null; aiTitle = $null; first = $null }
        })
}
$null = New-Item -ItemType Directory -Path $oaOutbox -Force
Get-ChildItem -LiteralPath $oaOutbox -File | Remove-Item -Force
$oaHold = [System.IO.File]::Open($oaLock, 'OpenOrCreate', 'ReadWrite', 'None')
try {
    $r = Invoke-OaStep $oaRoot (& $oaAlert 'a1a1a1a1-0000-4000-8000-000000000001' 'needs input' $oaWait)
    $oaFiles = @(Get-ChildItem -LiteralPath $oaOutbox -Filter '*.json' -File)
    $o = if ($oaFiles.Count -eq 1) { Get-Content -LiteralPath $oaFiles[0].FullName -Raw | ConvertFrom-Json } else { $null }
    if ($r.Exit -ne 0 -or $r.Out.ok -ne $true -or $r.Out.result.done -ne $true -or $r.Out.result.request.outcome -cne 'sent') { $oaBad += "sent: $($r.Text)" }
    if (-not $o -or $o.event -cne 'needs input' -or $o.title -cne 'Alert chat' -or $o.priority -ne 2 -or $o.sessionId -cne 'a1a1a1a1-0000-4000-8000-000000000001' -or
        $o.text -notlike 'Alert chat * waiting on you: permission (Bash) * projA' -or $o.path -cne $oaWait) { $oaBad += "outbox: $($o | ConvertTo-Json -Compress)" }
    if ((& $oaReadLog) -notlike '*phone: needs input alert for a1a1a1a1-0000-4000-8000-000000000001 (Alert chat) handed to the outbox*') { $oaBad += 'sent log' }
    Get-ChildItem -LiteralPath $oaOutbox -File | Remove-Item -Force
    $r = Invoke-OaStep $oaRoot (& $oaAlert 'a1a1a1a1-0000-4000-8000-000000000002' 'done' $oaSide)
    if ($r.Out.ok -ne $true -or $r.Out.result.done -ne $false -or $r.Out.result.request.outcome -cne 'side') { $oaBad += "side: $($r.Text)" }
    $r = Invoke-OaStep $oaRoot (& $oaAlert 'a1a1a1a1-0000-4000-8000-000000000003' 'done' $oaStop)
    if ($r.Out.ok -ne $true -or $r.Out.result.done -ne $false -or $r.Out.result.request.outcome -cne 'stopped') { $oaBad += "stopped: $($r.Text)" }
    if ((& $oaReadLog) -notlike '*phone: no done alert for a1a1a1a1-0000-4000-8000-000000000003 - you stopped it*') { $oaBad += 'stopped log' }
    # a waiting chat you stopped earlier is still news: the check is done's
    $r = Invoke-OaStep $oaRoot (& $oaAlert 'a1a1a1a1-0000-4000-8000-000000000004' 'needs input' $oaStop)
    if ($r.Out.result.request.outcome -cne 'sent') { $oaBad += "needs input stopped: $($r.Text)" }
    if (@(Get-ChildItem -LiteralPath $oaOutbox -Filter '*.json' -File).Count -ne 1) { $oaBad += 'outbox count' }
    Get-ChildItem -LiteralPath $oaOutbox -File | Remove-Item -Force
    # a limited alert with its job, no text from the pass and two entries:
    # the transcript found under the Claude home by the first entry's
    # folder, the title the first entry's name, the job's id sent on
    $oaSid5 = 'a1a1a1a1-0000-4000-8000-000000000005'
    $oaDir5 = Join-Path $oaHome "projects\$(Get-ChatSlug $oaProj)"
    $null = New-Item -ItemType Directory -Path $oaDir5 -Force
    $oaPath5 = Join-Path $oaDir5 "$oaSid5.jsonl"
    [System.IO.File]::WriteAllText($oaPath5, (((& $oaRec 'user' 'go on') | ConvertTo-Json -Compress -Depth 6) + "`n"), $utf8)
    $r = Invoke-OaStep $oaRoot (New-OaIn 'live-alert' ([ordered]@{
                sessionId = $oaSid5; event = 'limited'; jobId = '20261030-090000-ab12'; claudeHome = $oaHome; text = $null
                entries = @([ordered]@{ Cwd = $oaProj; Name = 'first name'; WaitingFor = $null }, [ordered]@{ Cwd = 'C:\elsewhere'; Name = 'second name'; WaitingFor = $null })
            }))
    $oaFiles = @(Get-ChildItem -LiteralPath $oaOutbox -Filter '*.json' -File)
    $o = if ($oaFiles.Count -eq 1) { Get-Content -LiteralPath $oaFiles[0].FullName -Raw | ConvertFrom-Json } else { $null }
    if ($r.Out.ok -ne $true -or $r.Out.result.done -ne $true -or $r.Out.result.request.outcome -cne 'sent') { $oaBad += "limited: $($r.Text)" }
    if (-not $o -or $o.event -cne 'limited' -or $o.jobId -cne '20261030-090000-ab12' -or $o.priority -ne 0 -or $o.title -cne 'first name' -or $o.path -ne $oaPath5 -or $o.cwd -cne $oaProj) { $oaBad += "limited outbox: $($o | ConvertTo-Json -Compress)" }
    Get-ChildItem -LiteralPath $oaOutbox -File | Remove-Item -Force
    # a done whose turn the usage limit ended (Claude's own "You've hit your
    # session limit" as the last record), with no continue queued: sent as
    # limited, not done - priority 1 (nothing waits for it), no job
    $oaLimitRec = & $oaRec 'assistant' @([ordered]@{ type = 'text'; text = "You've hit your session limit - resets 11pm" })
    $oaLimitRec['isApiErrorMessage'] = $true
    $oaLimitRec['error'] = 'rate_limit'
    $oaLim = & $oaTx 'la-limit' @((& $oaRec 'user' 'go'), $oaLimitRec)
    $r = Invoke-OaStep $oaRoot (& $oaAlert 'a1a1a1a1-0000-4000-8000-000000000006' 'done' $oaLim)
    $oaFiles = @(Get-ChildItem -LiteralPath $oaOutbox -Filter '*.json' -File)
    $o = if ($oaFiles.Count -eq 1) { Get-Content -LiteralPath $oaFiles[0].FullName -Raw | ConvertFrom-Json } else { $null }
    if ($r.Out.ok -ne $true -or $r.Out.result.done -ne $true -or $r.Out.result.request.outcome -cne 'sent') { $oaBad += "limit-ended done: $($r.Text)" }
    if (-not $o -or $o.event -cne 'limited' -or $o.priority -ne 1 -or $o.jobId -or $o.text -notlike '*stopped by the usage limit*') { $oaBad += "limit-ended done outbox: $($o | ConvertTo-Json -Compress)" }
    Get-ChildItem -LiteralPath $oaOutbox -File | Remove-Item -Force

    # --- phone-extras ----------------------------------------------------------
    # a usage heads-up from the snapshot's figures, once: data/usage-alerts.json
    # keeps its key, so a second step sends none
    $oaNowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $oaUsage = @([ordered]@{ provider = 'Claude'; stale = $false; at = $oaNowMs; windows = @([ordered]@{ label = '5h'; percent = 95; resetsAt = $oaNowMs + 3600000; limited = $false }) })
    $r = Invoke-OaStep $oaRoot (New-OaIn 'phone-extras' ([ordered]@{ usage = $oaUsage; claudeHome = $oaHome }))
    if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true) { $oaBad += "extras: $($r.Text)" }
    $oaFiles = @(Get-ChildItem -LiteralPath $oaOutbox -Filter '*.json' -File)
    $o = if ($oaFiles.Count -eq 1) { Get-Content -LiteralPath $oaFiles[0].FullName -Raw | ConvertFrom-Json } else { $null }
    if (-not $o -or $o.event -cne 'usage' -or $o.kind -cne 'threshold' -or $o.text -notlike 'Claude 5h at 95%*') { $oaBad += "heads-up: $($oaFiles.Count) $($o | ConvertTo-Json -Compress)" }
    if (-not (Test-Path -LiteralPath (Join-Path $oaRoot 'data\usage-alerts.json'))) { $oaBad += 'no usage-alerts.json' }
    Get-ChildItem -LiteralPath $oaOutbox -File | Remove-Item -Force
    $r = Invoke-OaStep $oaRoot (New-OaIn 'phone-extras' ([ordered]@{ usage = $oaUsage; claudeHome = $oaHome }))
    if (-not (Test-OaGood $r) -or @(Get-ChildItem -LiteralPath $oaOutbox -Filter '*.json' -File).Count) { $oaBad += "extras again: $($r.Text)" }
}
finally { $oaHold.Dispose() }
Check 'a live-alert step sends the alert as Update-ChatqLiveAlerts would (outbox file, log line), answers outcome sent, side or stopped; a limited one with its job and no text finds its transcript by the first entry; a done the usage limit ended is sent as limited; a phone-extras step sends a usage heads-up once' (-not $oaBad) ($oaBad -join ' || ')

# --- the Rust host's own acts: act-look, ask-phone, ask-answer, startup -------
# The cut-off look as the Rust host runs it once its cadence says look
# (Invoke-ChatOverlayActLook): with the switch at ask, a chat the limit cut
# off, its reset 30 min gone, is in the cut-off rows and the ask, announced
# once - its .shown marker written, the log line - and the ask kept in the
# act carry. On that ask: its phone alert off with no channel and sent with
# one (outbox lock held, so no sender starts), the leave answer marked and
# the ask done with, a second answer stale. The next look asks no more;
# the console's request followed (ask-watch); a second chat's ask
# continued by the timer, and a third queued by the look's own
# auto-continue scan; and startup, with no reply set up, has nothing
# standing.
$oaBad = @()
$r = Invoke-OaStep $oaRoot (New-OaIn 'auto-ask' ([ordered]@{ verb = 'auto-ask'; closing = $true }))
if (-not (Test-OaGood $r) -or (& $oaReadCfg).autoContinue -cne 'ask') { $oaBad += "ask: $($r.Text)" }
$oaCutId = 'a5a5c0de-0000-4000-8000-000000000001'
$oaCutU = 'c5c5c0de-0000-4000-8000-000000000001'
$oaRs = [DateTimeOffset]::UtcNow.AddMinutes(-30).ToUnixTimeSeconds()
$null = New-FakeChat $oaProj $oaCutId 'Cut chat' 1 @('cut me off') -CutOff -ResetsAt $oaRs -LimitUuid $oaCutU -HomeDir $oaHome
$oaKey = "$($oaCutId)_$oaCutU"
$oaShown = Join-Path $oaRoot "data\auto\$oaKey.shown"
$oaLook = { Invoke-OaStep $oaRoot (New-OaIn 'act-look' ([ordered]@{ procs = @(); eta = [ordered]@{}; usage = @(); phone = $false; claudeHome = $oaHome })) }
$r = & $oaLook
$x = if ($r.Out) { $r.Out.result.request } else { $null }
if ($r.Exit -ne 0 -or $r.Out.ok -ne $true -or $r.Out.result.done -ne $true -or -not $x -or $x.on -ne $true -or $x.error) { $oaBad += "look: $($r.Text)" }
elseif (@($x.cutOff | Where-Object { $_.id -eq $oaCutId }).Count -ne 1 -or -not $x.ask -or (@($x.ask.keys) -join ',') -cne $oaKey -or (@($x.announced) -join ',') -cne $oaKey) { $oaBad += "look found: $($x | ConvertTo-Json -Compress -Depth 6)" }
if (-not (Test-Path -LiteralPath $oaShown)) { $oaBad += 'no .shown marker' }
if (([regex]::Matches((& $oaReadLog), "ask: 1 cut-off chat can continue after the [^\n]* reset - a5a5c0de\n")).Count -ne 1) { $oaBad += 'not logged once' }
if (-not (Test-Path -LiteralPath (Join-Path $oaRoot 'data\native\overlay-carry-act.clixml'))) { $oaBad += 'no act carry' }
# again: the same ask, announced no more
$r = & $oaLook
$x = if ($r.Out) { $r.Out.result.request } else { $null }
if (-not $x -or -not $x.ask -or (@($x.ask.keys) -join ',') -cne $oaKey -or @($x.announced).Count -ne 0 -or
    ([regex]::Matches((& $oaReadLog), 'ask: 1 cut-off chat can continue')).Count -ne 1) { $oaBad += "look again: $($r.Text)" }
# its phone alert: off with no channel; with one, and phoneWhilePresent
# standing in for you away, sent - one outbox file, event limited
$null = New-Item -ItemType Directory -Path $oaOutbox -Force
Get-ChildItem -LiteralPath $oaOutbox -File | Remove-Item -Force
# the ask as the Rust host sends it (Ask::to_step_json): the look's ask,
# its rows the look's cut-off rows for its keys, each key sid_limitUuid
$oaAskOf = {
    param($x)
    if (-not $x -or -not $x.ask) { return $null }
    $items = @(foreach ($k in @($x.ask.keys)) {
            $sid, $lu = ([string]$k) -split '_', 2
            $c = @($x.cutOff | Where-Object { $_.id -eq $sid })[0]
            [ordered]@{ id = $sid; title = [string]$c.title; group = ''; at = $c.at; resetsAt = $c.resetsAt; why = [string]$c.why; path = [string]$c.path; cwd = [string]$c.cwd; limitUuid = $lu }
        })
    [ordered]@{ resetsAt = [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$x.ask.resetsAt).UtcDateTime.ToString('o'); items = $items; keys = @($x.ask.keys); count = [int]$x.ask.count; restart = [int]$x.ask.restart; cause = [string]$x.ask.cause }
}
$oaAsk1 = & $oaAskOf $x
$oaPhone = { Invoke-OaStep $oaRoot (New-OaIn 'ask-phone' ([ordered]@{ keys = @($oaKey); ask = $oaAsk1; phone = $true; claudeHome = $oaHome })) }
$oaHold = [System.IO.File]::Open($oaLock, 'OpenOrCreate', 'ReadWrite', 'None')
try {
    $r = & $oaPhone
    if ($r.Exit -ne 0 -or $r.Out.result.done -ne $false -or $r.Out.result.request.said -cne 'off' -or @(Get-ChildItem -LiteralPath $oaOutbox -Filter '*.json' -File).Count) { $oaBad += "phone off: $($r.Text)" }
    $c = & $oaReadCfg
    Set-ChatqProp $c 'ntfy' 'chatq-overlay-act-test'
    Set-ChatqProp $c 'phoneWhilePresent' $true
    Save-ChatqJson $oaCfg $c
    $r = & $oaPhone
    $oaFiles = @(Get-ChildItem -LiteralPath $oaOutbox -Filter '*.json' -File)
    $o = if ($oaFiles.Count -eq 1) { Get-Content -LiteralPath $oaFiles[0].FullName -Raw | ConvertFrom-Json } else { $null }
    if ($r.Exit -ne 0 -or $r.Out.result.done -ne $true -or $r.Out.result.request.said -cne 'sent') { $oaBad += "phone: $($r.Text)" }
    if (-not $o -or $o.event -cne 'limited' -or $o.priority -ne 0 -or $o.sessionId -or $o.text -notlike '*can continue - answer on the PC') { $oaBad += "phone outbox: $($oaFiles.Count) $($o | ConvertTo-Json -Compress)" }
    if ((& $oaReadLog) -notlike '*phone: reset alert for 1 chat handed to the outbox*') { $oaBad += 'phone log' }
    Get-ChildItem -LiteralPath $oaOutbox -File | Remove-Item -Force
}
finally {
    $oaHold.Dispose()
    $c = & $oaReadCfg
    foreach ($n in 'ntfy', 'phoneWhilePresent') { $c.PSObject.Properties.Remove($n) }
    Save-ChatqJson $oaCfg $c
}
# leave, from the macOS menu: marked, nothing queued, the ask done with;
# again, stale
$oaAnswer = { Invoke-OaStep $oaRoot (New-OaIn 'ask-answer' ([ordered]@{ answer = 'leave'; keys = @($oaKey); ask = $oaAsk1; source = 'mac'; claudeHome = $oaHome })) }
$r = & $oaAnswer
$m = Read-TestFile (Join-Path $oaRoot "data\auto\$oaKey.json")
$m = if ($m) { $m | ConvertFrom-Json } else { $null }
if ($r.Exit -ne 0 -or $r.Out.result.done -ne $true -or $r.Out.result.request.stale -ne $false -or $r.Out.result.request.queued -ne 0 -or $r.Out.result.request.watcher -cne 'none') { $oaBad += "leave: $($r.Text)" }
if (-not $m -or $m.answer -cne 'leave' -or $m.source -cne 'mac') { $oaBad += "leave marker: $($m | ConvertTo-Json -Compress)" }
if (@(Get-ChildItem -LiteralPath (Join-Path $oaRoot 'data\queue') -Filter '*.json' -File | Where-Object { (Get-Content -LiteralPath $_.FullName -Raw) -like "*$oaCutId*" }).Count) { $oaBad += 'a job was queued' }
# answered: the host's next pass has no ask to send
$oaAsk1 = $null
$r = & $oaAnswer
if ($r.Exit -ne 0 -or $r.Out.result.done -ne $false -or $r.Out.result.request.stale -ne $true) { $oaBad += "stale: $($r.Text)" }
# the next look: the row kept, no ask
$r = & $oaLook
$x = if ($r.Out) { $r.Out.result.request } else { $null }
if (-not $x -or $null -ne $x.ask -or @($x.cutOff | Where-Object { $_.id -eq $oaCutId }).Count -ne 1) { $oaBad += "after leave: $($r.Text)" }
# the console's request followed: with a job queued (answered jobs' aa02)
# and no watcher, failed 10 s on and said in a balloon; with none queued,
# up at once and nothing said
$oaWatch = { Invoke-OaStep $oaRoot (New-OaIn 'ask-watch' ([ordered]@{ alive = $false; spawned = $true })) }
$r = & $oaWatch
$s = @(Format-OaSay $r)
if ($r.Exit -ne 0 -or $r.Out.result.done -ne $true -or $r.Out.result.request.watcher -cne 'failed' -or $s.Count -ne 1 -or
    $s[0] -notlike '*kind=balloon*text=the watcher did not start - chatqrun -Foreground shows why*') { $oaBad += "watch failed: $($r.Text)" }
& $oaJob '20261029-101500-aa02' 'done'
$r = & $oaWatch
if ($r.Exit -ne 0 -or $r.Out.result.done -ne $true -or $r.Out.result.request.watcher -cne 'up' -or @($r.Out.result.say).Count) { $oaBad += "watch: $($r.Text)" }
# continue, from the timer: a second chat the limit cut off, found by a
# look, its ask carried through the act carry to the answer. The watcher's
# lock held here stands in for a watcher up, so none is started: the job
# queued, marked continue from timer, the watcher woken, said in a
# balloon, the timer's line and the continue logged once. Again, stale -
# and the timer's line not logged for it
$oaCut2 = 'a5a5c0de-0000-4000-8000-000000000002'
$oaCut2U = 'c5c5c0de-0000-4000-8000-000000000002'
$null = New-FakeChat $oaProj $oaCut2 'Cut chat two' 1 @('cut me off too') -CutOff -ResetsAt $oaRs -LimitUuid $oaCut2U -HomeDir $oaHome
$oaKey2 = "$($oaCut2)_$oaCut2U"
$r = & $oaLook
$x = if ($r.Out) { $r.Out.result.request } else { $null }
if (-not $x -or -not $x.ask -or (@($x.ask.keys) -join ',') -cne $oaKey2 -or $null -ne $x.next) { $oaBad += "look two: $($r.Text)" }
$oaWake = Join-Path $oaRoot 'data\wake'
Remove-Item -LiteralPath $oaWake -Force -EA SilentlyContinue
$oaAsk2 = & $oaAskOf $x
$oaTimer = { Invoke-OaStep $oaRoot (New-OaIn 'ask-answer' ([ordered]@{ answer = 'continue'; keys = @($oaKey2); ask = $oaAsk2; source = 'timer'; claudeHome = $oaHome })) }
$oaHoldW = [System.IO.File]::Open((Join-Path $oaRoot 'data\watcher.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
try {
    $r = & $oaTimer
    $q = $r.Out.result.request
    if ($r.Exit -ne 0 -or $r.Out.result.done -ne $true -or $q.stale -ne $false -or $q.queued -ne 1 -or $q.watcher -cne 'up') { $oaBad += "continue: $($r.Text)" }
    $s = @(Format-OaSay $r)
    if ($s.Count -ne 1 -or $s[0] -notlike '*kind=balloon*') { $oaBad += "continue say: $($s -join ' | ')" }
    $oaJ = @(Get-ChildItem -LiteralPath $oaQ -Filter '*.json' -File | ForEach-Object { Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json } | Where-Object { $_.sessionId -eq $oaCut2 })
    if ($oaJ.Count -ne 1 -or $oaJ[0].state -cne 'queued' -or $oaJ[0].kind -cne 'continue') { $oaBad += "continue job: $($oaJ | ConvertTo-Json -Compress -Depth 3)" }
    $m = Read-TestFile (Join-Path $oaRoot "data\auto\$oaKey2.json")
    $m = if ($m) { $m | ConvertFrom-Json } else { $null }
    if (-not $m -or $m.answer -cne 'continue' -or $m.source -cne 'timer' -or @($m.seq).Count -ne 1) { $oaBad += "continue marker: $($m | ConvertTo-Json -Compress)" }
    if (-not (Test-Path -LiteralPath $oaWake)) { $oaBad += 'the watcher not woken' }
    $oaAsk2 = $null
    $r = & $oaTimer
    if ($r.Exit -ne 0 -or $r.Out.result.done -ne $false -or $r.Out.result.request.stale -ne $true -or $r.Out.result.request.queued -ne 0) { $oaBad += "continue stale: $($r.Text)" }
}
finally { $oaHoldW.Dispose() }
$oaL = & $oaReadLog
if (([regex]::Matches($oaL, 'ask: no answer in [^\n]*s - continuing them \(overlay\.askAutoSeconds\)\n')).Count -ne 1) { $oaBad += 'the timer''s line not logged once' }
if (([regex]::Matches($oaL, 'ask: continued 1 - #\d+\n')).Count -ne 1) { $oaBad += 'the continue not logged once' }
# auto-continue's scan inside the look: with the switch on, a chat the
# limit cut off just now, its reset an hour ahead, queued by the look
# itself (the watcher's lock held, as above), its state armed, the queue
# said changed, and the look due again at that reset (next)
$r = Invoke-OaStep $oaRoot (New-OaIn 'auto-on' ([ordered]@{ verb = 'auto-on'; closing = $true }))
if (-not (Test-OaGood $r) -or (& $oaReadCfg).autoContinue -cne 'on') { $oaBad += "auto on: $($r.Text)" }
$oaCut3 = 'a5a5c0de-0000-4000-8000-000000000003'
$oaRs3 = [DateTimeOffset]::UtcNow.AddMinutes(60).ToUnixTimeSeconds()
$null = New-FakeChat $oaProj $oaCut3 'Cut chat three' 0 @('cut me off later') -CutOff -ResetsAt $oaRs3 -LimitUuid 'c5c5c0de-0000-4000-8000-000000000003' -HomeDir $oaHome
$oaHoldW = [System.IO.File]::Open((Join-Path $oaRoot 'data\watcher.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
try { $r = & $oaLook }
finally { $oaHoldW.Dispose() }
$x = if ($r.Out) { $r.Out.result.request } else { $null }
$oaJ = @(Get-ChildItem -LiteralPath $oaQ -Filter '*.json' -File | ForEach-Object { Get-Content -LiteralPath $_.FullName -Raw | ConvertFrom-Json } | Where-Object { $_.sessionId -eq $oaCut3 })
if (-not $x -or $x.jobs -ne $true -or $x.error -or [string]$x.autoStates.$oaCut3.state -cne 'armed' -or [int64]$x.next -ne $oaRs3 * 1000) { $oaBad += "auto look: $($r.Text)" }
if ($oaJ.Count -ne 1 -or $oaJ[0].state -cne 'queued' -or $oaJ[0].rule -cne 'auto') { $oaBad += "auto job: $($oaJ | ConvertTo-Json -Compress -Depth 3)" }
if ((& $oaReadLog) -notmatch "auto-continue: queued #\d+ for a5a5c0de \(Cut chat three\), resets ") { $oaBad += 'auto not logged' }
# startup: no reply set up, so nothing stands and no watcher is asked for
$r = Invoke-OaStep $oaRoot (New-OaIn 'startup' ([ordered]@{ claudeHome = $oaHome }))
if ($r.Exit -ne 0 -or $r.Out.ok -ne $true -or $r.Out.result.done -ne $true -or $r.Out.result.request.standing -ne $false) { $oaBad += "startup: $($r.Text)" }
Check 'the Rust host''s own acts as steps: act-look finds the cut-off row and the ask, announces it once (.shown marker, log line), the ask kept in the act carry; ask-phone off with no channel, sent with one (one outbox file, event limited); ask-answer leave marks it from mac, done, and again stale; the next look keeps the row and asks no more; ask-watch failed and said with a job queued and no watcher, up at once with none; ask-answer continue from the timer queues the job, marks it, wakes the watcher, says it and logs once, and again stale with no timer line; the look with the switch on queues an auto continue itself, armed, due again at its reset; startup done, nothing standing' (-not $oaBad) ($oaBad -join ' || ')

# --- console-index ------------------------------------------------------------
# The Slint console's index sync (src/overlay-host.ps1, the act op the console
# starts when its index file is 10 minutes old): Sync-ChatIndex for claude and
# codex as a step. A chat in the Claude home no index has seen is in
# data\chat-index.csv after it, the step done and with nothing to say or ask.
$oaBad = @()
$oaIdxId = [guid]::NewGuid().ToString()
$null = New-FakeChat $oaProj $oaIdxId 'Index sync chat' 2 @('index me') -HomeDir $oaHome
$oaIdx = Join-Path $oaRoot 'data\chat-index.csv'
Remove-Item -LiteralPath $oaIdx -Force -EA SilentlyContinue
$r = Invoke-OaStep $oaRoot (New-OaIn 'console-index' ([ordered]@{}))
if (-not (Test-OaGood $r) -or $r.Out.result.done -ne $true -or @($r.Out.result.say).Count -ne 0) { $oaBad += "step: $($r.Text)" }
$oaIdxText = if (Test-Path -LiteralPath $oaIdx) { Read-TestFile $oaIdx } else { '' }
if (-not $oaIdxText.Contains($oaIdxId) -or -not $oaIdxText.Contains('Index sync chat')) { $oaBad += "index: $oaIdxText" }
Check 'a console-index step: Sync-ChatIndex runs for claude and codex, the Claude home''s new chat is in chat-index.csv, done, nothing said or asked' (-not $oaBad) ($oaBad -join ' || ')

# --- console-send --------------------------------------------------------------
# The Slint console's Send as a step (src/overlay-host.ps1,
# Invoke-ChatOverlayConsoleSend): New-ChatqJob on this sandbox's queue with
# what the console sends - never a watcher, so none starts; the answer's
# request.wake says to ask for one. A job for a chat picked, its When fields,
# a staged file moved in, a new chat, and the refusals: an empty prompt, a
# model or mode that cannot run, a chat the index has not seen and one whose
# first run has not made it.
$oaBad = @()
$ocId = [guid]::NewGuid().ToString()
$ocPath = New-FakeChat $oaProj $ocId 'Console send chat' 2 @('hello') -HomeDir $oaHome
function New-OcSend($Over = @{}) {
    $a = [ordered]@{ kind = 'chat'; id = $ocId; provider = 'claude'; path = $ocPath; cwd = $oaProj; prompt = 'write the test'; mode = ''; model = ''; notBefore = $null; first = $false; sendNow = $false; files = @() }
    foreach ($k in @($Over.Keys)) { $a[$k] = $Over[$k] }
    New-OaIn 'console-send' $a
}
function Test-OcGood($R) { $R.Exit -eq 0 -and $R.Out.ok -eq $true -and $null -ne $R.Out.result -and $R.Out.result.PSObject.Properties['request'] }
$ocJobText = { param($id) Read-TestFile (Join-Path $oaQ "$id.json") }
$ocSay = { param($R) (Format-OaSay $R) -join ' | ' }
$ocCount = { @(Get-ChildItem -LiteralPath $oaQ -Filter '*.json' -File).Count }
$r = Invoke-OaStep $oaRoot (New-OcSend)
$x = $r.Out.result.request
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $true -or -not $x -or $x.wake -cne 'poke' -or $x.error -or $x.job.sessionId -cne $ocId -or $x.files -ne 0 -or $x.missed -ne 0 -or (& $ocSay $r) -cne "kind=said;text=queued #$($x.job.seq) for 'Console send chat';tone=dim") { $oaBad += "send: $($r.Text)" }
$ocJ1 = if ($x) { & $ocJobText $x.job.id } else { '' }
$ocP1 = if ($x) { Read-TestFile (Join-Path $oaQ "$((($ocJ1 | ConvertFrom-Json)).promptFile)") } else { '' }
if ($ocJ1 -notmatch '"state":\s+"queued"' -or $ocJ1 -notmatch '"rule":\s+"picked"' -or $ocJ1 -notmatch '"kind":\s+"prompt"' -or $ocJ1 -notmatch '"provider":\s+"claude"' -or $ocJ1 -notmatch '"sendNow":\s+false' -or $ocJ1 -notmatch '"title":\s+"Console send chat"' -or $ocP1 -notmatch '^<!-- chatq:[\s\S]*-->\s*write the test$') { $oaBad += "send job: $ocJ1 / prompt $ocP1" }
if ($x -and $x.job.path -ine $ocPath) { $oaBad += "send path: $($x.job.path)" }
# the When fields, mode and model as the console parsed them
$r = Invoke-OaStep $oaRoot (New-OcSend @{ notBefore = '2030-01-02T03:04:05.0000000Z'; first = $true; sendNow = $true; mode = 'plan'; model = 'opus' })
$x = $r.Out.result.request
$ocJ2 = if ($x -and $x.job) { & $ocJobText $x.job.id } else { '' }
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $true -or $ocJ2 -notmatch '"notBefore":\s+"2030-01-02T03:04:05\.0000000Z"' -or $ocJ2 -notmatch '"first":\s+"\d{4}-' -or $ocJ2 -notmatch '"sendNow":\s+true' -or $ocJ2 -notmatch '"mode":\s+"plan"' -or $ocJ2 -notmatch '"runModel":\s+"opus"') { $oaBad += "when: $($r.Text) / $ocJ2" }
# a staged file goes in with it (moved), and is said
$ocStage = Join-Path $oaRoot 'data\console\draft\abc123def456'
$null = New-Item -ItemType Directory -Path $ocStage -Force
[System.IO.File]::WriteAllText((Join-Path $ocStage 'note.txt'), 'x', $utf8)
$r = Invoke-OaStep $oaRoot (New-OcSend @{ files = @((Join-Path $ocStage 'note.txt')) })
$x = $r.Out.result.request
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $true -or $x.files -ne 1 -or (& $ocSay $r) -cnotmatch "^kind=said;text=queued #$($x.job.seq) for 'Console send chat' with 1 file \([^)]*\): note\.txt;tone=dim$" -or (Test-Path -LiteralPath (Join-Path $ocStage 'note.txt'))) { $oaBad += "files: $($r.Text) / staged still there $(Test-Path -LiteralPath (Join-Path $ocStage 'note.txt'))" }
# a new chat: its folder and name, a first run to make it
$r = Invoke-OaStep $oaRoot (New-OcSend @{ kind = 'new'; id = ''; path = ''; cwd = $oaProj; title = 'Fresh console chat' })
$x = $r.Out.result.request
$ocJ4 = if ($x -and $x.job) { & $ocJobText $x.job.id } else { '' }
$ocNew = if ($x -and $x.job) { [string]$x.job.sessionId } else { '' }
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $true -or $ocNew -notmatch '^[0-9a-f-]{36}$' -or (& $ocSay $r) -cne "kind=said;text=queued #$($x.job.seq) for 'Fresh console chat';tone=dim" -or $ocJ4 -notmatch '"kind":\s+"new"' -or $ocJ4 -notmatch '"title":\s+"Fresh console chat"' -or $ocJ4 -notmatch '"rule":\s+"new"') { $oaBad += "new: $($r.Text) / $ocJ4" }
# the refusals queue nothing, say why in warn and name the code
$ocN = & $ocCount
$ocNo = @(
    , @{ Over = @{ prompt = '  ' }; Text = 'empty prompt - nothing queued'; Code = 'empty' }
    , @{ Over = @{ model = 'bad model' }; Text = "-Model 'bad model': a model's name holds no space, quote or % - nothing queued"; Code = 'model' }
    , @{ Over = @{ mode = 'read-only' }; Text = 'read-only is a Codex sandbox - a Claude chat takes -Mode - nothing queued'; Code = 'mode' }
    , @{ Over = @{ id = [guid]::NewGuid().ToString(); path = '' }; Text = "that chat is not in the index yet - chatindex in a shell, or wait for the console's own sync"; Code = 'row' }
    , @{ Over = @{ id = $ocNew; path = '' }; Text = 'this chat is made when #{0} runs - write to it after that'; Code = 'row' }
)
foreach ($n in $ocNo) {
    $r = Invoke-OaStep $oaRoot (New-OcSend $n.Over)
    $x = $r.Out.result.request
    $want = $n.Text -f $(if ($ocJ4) { ($ocJ4 | ConvertFrom-Json).seq } else { 0 })
    if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $false -or -not $x -or $x.error -cne $n.Code -or $x.wake -or (& $ocSay $r) -cne "kind=said;text=$want;tone=warn") { $oaBad += "refused $($n.Code): $($r.Text)" }
}
if ((& $ocCount) -ne $ocN) { $oaBad += "a refusal queued a job: $ocN -> $(& $ocCount)" }
Check 'a console-send step: New-ChatqJob on the sandbox queue - a picked chat queued with its prompt and head, the When fields, mode and model as the job holds them, a staged file moved in and said, a new chat made by its first run, nothing watched; an empty prompt, a model or mode that cannot run, a chat the index has not seen and one not made yet each say why in warn, with their code, and queue nothing' (-not $oaBad) ($oaBad -join ' || ')

# --- console-job ----------------------------------------------------------------
# The job buttons (Invoke-ChatOverlayConsoleJob), each with the words the WPF
# console's status line says: Now and Next in line move the job to the front,
# In turn takes it back, a set time still ahead dropped and said, and each
# asks for the watcher (now, poke); the run-as chips set the mode and the model
# or say why not; Save keeps the head the queue wrote; Cancel with no watcher
# up marks the run failed, Requeue queues it again; a job gone and a button
# not known are said.
$oaBad = @()
$r = Invoke-OaStep $oaRoot (New-OcSend)
$x = $r.Out.result.request
$ocId1 = [string]$x.job.id
$ocSeq1 = [int]$x.job.seq
$ocJob = {
    param($Act, $Over = @{})
    $a = [ordered]@{ id = $ocId1; act = $Act; value = ''; text = '' }
    foreach ($k in @($Over.Keys)) { $a[$k] = $Over[$k] }
    Invoke-OaStep $oaRoot (New-OaIn 'console-job' $a)
}
$ocWant = @(
    , @{ Act = 'now'; Over = @{}; Done = $true; Wake = 'now'; Tone = 'dim'; Text = "#$ocSeq1 tried now - it sends if nothing holds it" }
    , @{ Act = 'first'; Over = @{}; Done = $true; Wake = 'poke'; Tone = 'dim'; Text = "#$ocSeq1 is next in line" }
    , @{ Act = 'turn'; Over = @{}; Done = $true; Wake = 'poke'; Tone = 'dim'; Text = "#$ocSeq1 waits its turn" }
    , @{ Act = 'mode'; Over = @{ value = 'plan' }; Done = $true; Wake = $null; Tone = 'dim'; Text = "#$ocSeq1 runs in plan" }
    , @{ Act = 'mode'; Over = @{ value = '' }; Done = $true; Wake = $null; Tone = 'dim'; Text = "#$ocSeq1 runs in the mode its chat has" }
    , @{ Act = 'model'; Over = @{ value = 'opus' }; Done = $true; Wake = $null; Tone = 'dim'; Text = "#$ocSeq1 runs on opus" }
    , @{ Act = 'model'; Over = @{ value = '' }; Done = $true; Wake = $null; Tone = 'dim'; Text = "#$ocSeq1 runs on the model its chat has" }
    , @{ Act = 'mode'; Over = @{ value = 'read-only' }; Done = $false; Wake = $null; Tone = 'warn'; Text = "#$ocSeq1 is a Claude chat's: read-only is a Codex sandbox - a Claude chat takes -Mode" }
    , @{ Act = 'model'; Over = @{ value = 'a b' }; Done = $false; Wake = $null; Tone = 'warn'; Text = "-Model 'a b': a model's name holds no space, quote or %" }
    , @{ Act = 'requeue'; Over = @{}; Done = $false; Wake = $null; Tone = 'dim'; Text = "#$ocSeq1 is queued - nothing to requeue" }
    , @{ Act = 'cancel'; Over = @{}; Done = $false; Wake = $null; Tone = 'dim'; Text = "#$ocSeq1 had already ended - queued" }
    , @{ Act = 'zap'; Over = @{}; Done = $false; Wake = $null; Tone = 'warn'; Text = 'no job button zap' }
)
foreach ($ocw in $ocWant) {
    $r = & $ocJob $ocw.Act $ocw.Over
    $x = $r.Out.result.request
    if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $ocw.Done -or [string]$x.wake -cne [string]$ocw.Wake -or (& $ocSay $r) -cne "kind=said;text=$($ocw.Text);tone=$($ocw.Tone)") { $oaBad += "$($ocw.Act) $($ocw.Over.value): $($r.Text)" }
}
$ocT = & $ocJobText $ocId1
if ($ocT -notmatch '"first":\s+null' -or $ocT -notmatch '"sendNow":\s+false' -or $ocT -notmatch '"mode":\s+null' -or $ocT -notmatch '"runModel":\s+null') { $oaBad += "job after the buttons: $ocT" }
# a set time still ahead is dropped and said, and Next in line stamps first
$ocO = $ocT | ConvertFrom-Json
$ocO | Add-Member -NotePropertyName notBefore -NotePropertyValue '2031-05-06T07:08:09.0000000Z' -Force
[System.IO.File]::WriteAllText((Join-Path $oaQ "$ocId1.json"), ($ocO | ConvertTo-Json -Depth 8), $utf8)
$r = & $ocJob 'first'
$ocT = & $ocJobText $ocId1
if (-not (Test-OcGood $r) -or (& $ocSay $r) -cne "kind=said;text=#$ocSeq1 is next in line - its set time is dropped;tone=dim" -or $ocT -notmatch '"first":\s+"\d{4}-' -or $ocT -notmatch '"notBefore":\s+null') { $oaBad += "set time: $($r.Text) / $ocT" }
# a chip set on the job is in its file
$r = & $ocJob 'mode' @{ value = 'plan' }
$r = & $ocJob 'model' @{ value = 'opus' }
$ocT = & $ocJobText $ocId1
if ($ocT -notmatch '"mode":\s+"plan"' -or $ocT -notmatch '"runModel":\s+"opus"') { $oaBad += "chips in the file: $ocT" }
# save keeps the head
$r = & $ocJob 'save' @{ text = "new words`r`nand a second line" }
$ocPf = Join-Path $oaQ (($ocT | ConvertFrom-Json).promptFile)
$ocP = Read-TestFile $ocPf
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $true -or (& $ocSay $r) -cne "kind=said;text=#$ocSeq1 prompt saved;tone=dim" -or $ocP -notmatch '^<!-- chatq:[\s\S]*?-->\s*new words\r?\nand a second line$' -or $ocP -match 'write the test') { $oaBad += "save: $($r.Text) / $ocP" }
# cancel and requeue: a running job with no watcher up is marked failed, and goes again
$ocO = $ocT | ConvertFrom-Json
$ocO.state = 'running'
[System.IO.File]::WriteAllText((Join-Path $oaQ "$ocId1.json"), ($ocO | ConvertTo-Json -Depth 8), $utf8)
$r = & $ocJob 'turn'
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $false -or $r.Out.result.request.wake -or (& $ocSay $r) -cne "kind=said;text=#$ocSeq1 is running - its place is fixed now;tone=warn" -or (& $ocJobText $ocId1) -notmatch '"first":\s+"\d{4}-') { $oaBad += "turn on a running job: $($r.Text)" }
$r = & $ocJob 'cancel'
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $true -or (& $ocSay $r) -cne "kind=said;text=#$ocSeq1 was left running by a watcher that stopped - marked failed;tone=dim" -or (& $ocJobText $ocId1) -notmatch '"state":\s+"failed"') { $oaBad += "cancel: $($r.Text) / $(& $ocJobText $ocId1)" }
$r = & $ocJob 'save' @{ text = 'too late' }
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $false -or (& $ocSay $r) -cne "kind=said;text=#$ocSeq1 is failed - an edit now changes nothing;tone=dim" -or (Read-TestFile $ocPf) -match 'too late') { $oaBad += "save on a failed job: $($r.Text)" }
$r = & $ocJob 'requeue'
$x = $r.Out.result.request
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $true -or $x.wake -cne 'poke' -or (& $ocSay $r) -cne "kind=said;text=#$ocSeq1 queued again;tone=dim" -or (& $ocJobText $ocId1) -notmatch '"state":\s+"queued"') { $oaBad += "requeue: $($r.Text) / $(& $ocJobText $ocId1)" }
# a job that is gone
$r = Invoke-OaStep $oaRoot (New-OaIn 'console-job' ([ordered]@{ id = '20261029-101500-zz99'; act = 'now'; value = ''; text = '' }))
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $false -or (& $ocSay $r) -cne 'kind=said;text=that job is gone;tone=warn') { $oaBad += "gone: $($r.Text)" }
Check 'a console-job step: Now, Next in line and In turn say what they did, a set time dropped with it, ask for the watcher (now, poke) and are refused for a running job; the run-as chips set the mode and the model or say why not; Save keeps the head and refuses a job no longer waiting; Cancel with no watcher up marks the run failed, and Requeue queues it again, asking for the watcher; a job gone, a button not known and a requeue of a queued job are said' (-not $oaBad) ($oaBad -join ' || ')

# --- console-auto ---------------------------------------------------------------
# The auto-continue chips (Invoke-ChatOverlayConsoleAuto): Set-ChatqAutoChat by
# the console, its messages joined as the WPF status line joins them. Always
# and never are in data\auto-continue.json, Default takes the chat out again,
# and Never drops the continue auto-continue queued for the chat - a job
# queued by hand stays.
$oaBad = @()
$ocAutoFile = Join-Path $oaRoot 'data\auto-continue.json'
$ocAuto = {
    param($Value, $Id = $ocId, $Title = 'Console send chat')
    Invoke-OaStep $oaRoot (New-OaIn 'console-auto' ([ordered]@{ id = $Id; title = $Title; value = $Value }))
}
$r = & $ocAuto 'always'
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $true -or (& $ocSay $r) -cne "kind=said;text='Console send chat': always auto-continued, even with the switch on ask or off;tone=dim" -or (Read-TestFile $ocAutoFile) -notmatch "(?s)""$ocId"":\s*\{\s*""auto"":\s*""always""") { $oaBad += "always: $($r.Text) / $(Read-TestFile $ocAutoFile)" }
# a continue auto-continue queued for the chat, and one queued by hand
$r = Invoke-OaStep $oaRoot (New-OcSend @{ prompt = 'by hand' })
$ocHand = [string]$r.Out.result.request.job.id
$r = Invoke-OaStep $oaRoot (New-OcSend @{ prompt = 'by auto' })
$ocByAuto = [string]$r.Out.result.request.job.id
$ocO = (& $ocJobText $ocByAuto) | ConvertFrom-Json
$ocO.auto = $true
[System.IO.File]::WriteAllText((Join-Path $oaQ "$ocByAuto.json"), ($ocO | ConvertTo-Json -Depth 8), $utf8)
$r = & $ocAuto 'never'
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $true -or $r.Out.result.request.removed -ne 1 -or (& $ocSay $r) -cne "kind=said;text='Console send chat': never auto-continued - dropped #$($ocO.seq), its auto-continue;tone=dim" -or (Read-TestFile $ocAutoFile) -notmatch "(?s)""$ocId"":\s*\{\s*""auto"":\s*""never""" -or (Test-Path -LiteralPath (Join-Path $oaQ "$ocByAuto.json")) -or -not (Test-Path -LiteralPath (Join-Path $oaQ "$ocHand.json"))) { $oaBad += "never: $($r.Text) / $(Read-TestFile $ocAutoFile)" }
$r = & $ocAuto 'default'
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $true -or (& $ocSay $r) -cnotmatch "^kind=said;text='Console send chat': follows the switch - auto-continue is (on|ask|off);tone=dim$" -or (Read-TestFile $ocAutoFile) -match $ocId) { $oaBad += "default: $($r.Text) / $(Read-TestFile $ocAutoFile)" }
$r = & $ocAuto 'sometimes'
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $false -or (& $ocSay $r) -cne 'kind=said;text=no such choice: sometimes;tone=warn') { $oaBad += "no such choice: $($r.Text)" }
$r = & $ocAuto 'always' ''
if (-not (Test-OcGood $r) -or $r.Out.result.done -ne $false -or (& $ocSay $r) -cne 'kind=said;text=pick a Claude chat first;tone=warn') { $oaBad += "no chat: $($r.Text)" }
Check 'a console-auto step: Always and Never are in auto-continue.json by the console and say what they did, Never drops the continue auto-continue queued for the chat and keeps the one queued by hand, Default takes the chat out again and names the switch, and a choice not known or no chat is said in warn' (-not $oaBad) ($oaBad -join ' || ')

# --- what a step will not take ------------------------------------------------
# an acting op in a load without the act parts (no -Act) is bad input - run
# here on this session's own load
$oaBad = @()
$oaIn = Join-Path $oaRoot 'data\native\no-act.in.json'
$oaOut = Join-Path $oaRoot 'data\native\no-act.out.json'
[System.IO.File]::WriteAllText($oaIn, ((New-OaIn 'config' ([ordered]@{ verb = 'config maxRows 5' })) | ConvertTo-Json -Depth 6), $utf8)
$oaStepParent = $script:ChatqStepParent
try { $script:ChatqStepParent = $null; Invoke-ChatOverlayStep -In $oaIn -Out $oaOut } finally { $script:ChatqStepParent = $oaStepParent }
$o = (Read-TestFile $oaOut) | ConvertFrom-Json
if ($o.ok -ne $false -or $o.error -cne 'bad step input' -or (& $oaReadCfg).overlay.maxRows -ne 30) { $oaBad += "no -Act: $($o | ConvertTo-Json -Compress)" }
Check 'what an acting step will not take: an acting op with no act parts loaded (no -Act) - bad step input, nothing run' (-not $oaBad) ($oaBad -join ' || ')

# --- both editions ----------------------------------------------------------
# The same answers under Windows PowerShell 5.1 and pwsh 7: a delete of a
# row gone and a reload answer
if ($oaPw7) {
    $oaBad = @()
    $oaQs = @(
        (New-OaIn 'delete' ([ordered]@{ verb = 'delete s:gone'; row = $null }))
        (New-OaIn 'reload-answer' ([ordered]@{ verb = 'reload-answer 4321:r1 later'; reloads = $oaAsks }))
    )
    $oaEd = @(foreach ($e in $oaPs51, $oaPw7) { , @(foreach ($q in $oaQs) { $x = Invoke-OaStep $oaRoot $q $e; if (-not (Test-OaGood $x)) { $oaBad += "$e $($q.op): $($x.Text)" }; "$($x.Out.result.done)|$((Format-OaSay $x) -join ' | ')|" }) })
    if (-not $oaBad -and ($oaEd[0] -join ' // ') -cne ($oaEd[1] -join ' // ')) { $oaBad += "5.1 $($oaEd[0] -join ' // ') / 7 $($oaEd[1] -join ' // ')" }
    Check 'acting steps under Windows PowerShell 5.1 and pwsh 7: the same answers' (-not $oaBad) ($oaBad -join ' || ')
    # the console's ops: a stamp sent as text reaches the job's file the same
    # in both editions (pwsh 7's ConvertFrom-Json would make a date of it), a
    # job gone and a choice not known are said alike
    $oaBad = @()
    $oaEd = @(foreach ($e in $oaPs51, $oaPw7) {
            $x = Invoke-OaStep $oaRoot (New-OcSend @{ notBefore = '2031-05-06T07:08:09.0000000Z'; first = $true }) $e
            $t = if ($x.Out.result.request.job) { & $ocJobText $x.Out.result.request.job.id } else { '' }
            $nb = if ($t -match '"notBefore":\s+"([^"]*)"') { $Matches[1] } else { 'none' }
            $g = Invoke-OaStep $oaRoot (New-OaIn 'console-job' ([ordered]@{ id = '20261029-101500-zz99'; act = 'first'; value = ''; text = '' })) $e
            $c = Invoke-OaStep $oaRoot (New-OaIn 'console-auto' ([ordered]@{ id = $ocId; title = 'x'; value = 'sometimes' })) $e
            if (-not (Test-OcGood $x) -or -not (Test-OcGood $g) -or -not (Test-OcGood $c)) { $oaBad += "$e console ops: $($x.Text) / $($g.Text) / $($c.Text)" }
            "$nb|$($x.Out.result.done)|$((Format-OaSay $g) -join ' | ')|$((Format-OaSay $c) -join ' | ')"
        })
    if (-not $oaBad -and ($oaEd[0] -cne $oaEd[1] -or $oaEd[0] -cne '2031-05-06T07:08:09.0000000Z|True|kind=said;text=that job is gone;tone=warn|kind=said;text=no such choice: sometimes;tone=warn')) { $oaBad += "5.1 $($oaEd[0]) / 7 $($oaEd[1])" }
    Check 'the console''s send, job and auto steps under Windows PowerShell 5.1 and pwsh 7: a stamp reaches the job file as sent, a job gone and a choice not known said alike' (-not $oaBad) ($oaBad -join ' || ')
}
else { Write-Host '    (no pwsh 7 here - the 5.1 and pwsh 7 acting steps skipped)' -ForegroundColor DarkGray }

# --- the PowerShell host's own crash verb ------------------------------------
# Set-ChatOverlayCrashVerb acts as the block it replaced: set against the
# context's config, true once set
$oaBad = @()
$oaMyCfg = Read-TestFile $script:ChatqConfigPath
try {
    $x = [pscustomobject]@{ Config = [pscustomobject]@{ autoContinueCrash = $false }; CutAt = $null }
    $a1 = Set-ChatOverlayCrashVerb $x 'Crash-On'
    $a2 = Set-ChatOverlayCrashVerb $x 'crash-on'
    if ($a1 -ne $true -or $a2 -ne $false -or $x.CutAt -ne [datetime]::MinValue -or -not $x.Config.autoContinueCrash) { $oaBad += "set $a1 then $a2, cut $($x.CutAt)" }
}
finally { Restore-TestFile $script:ChatqConfigPath $oaMyCfg }
Check 'the PowerShell host''s crash verb: Set-ChatOverlayCrashVerb sets it once, in any case, re-reads the config and makes the cut-off look due' (-not $oaBad) ($oaBad -join ' || ')

Remove-Item -LiteralPath $oaRoot -Recurse -Force -EA SilentlyContinue
