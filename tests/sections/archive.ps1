# tests/sections/archive.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'archive and restore'
# chatarchive is its own command now, chatrm's switches but -Archive, which
# chatrm no longer takes: said, not searched for as part of the title, and
# nothing moved
$arWant = 'AllProjects,DropJobs,Force,NoWait,Provider,Target,WaitForIdle'
$arHas = @((Get-Command chatarchive).Parameters.Keys | Where-Object { $_ -in 'Target', 'Provider', 'Force', 'AllProjects', 'NoWait', 'WaitForIdle', 'DropJobs', 'Archive' } | Sort-Object) -join ','
$rmHas = @((Get-Command chatrm).Parameters.Keys | Where-Object { $_ -in 'Target', 'Provider', 'Force', 'AllProjects', 'NoWait', 'WaitForIdle', 'DropJobs', 'Archive' } | Sort-Object) -join ','
$rmArch = try { chatrm 'Archive me please' -Archive -Force -NoWait -ErrorAction Continue 2>&1 | Out-String -Width 300 } catch { "threw $_" }
# the short forms PowerShell took for the old switch, and -Archive:$true
$rmArch += try { chatrm 'Archive me please' -Arch -Force -NoWait -ErrorAction Continue 2>&1 | Out-String -Width 300 } catch { "threw $_" }
$rmArch += try { chatrm 'Archive me please' -Archive:$true -Force -NoWait -ErrorAction Continue 2>&1 | Out-String -Width 300 } catch { "threw $_" }
$rmArchN = ([regex]::Matches($rmArch, 'no -Archive any more - chatarchive')).Count
Check 'chatarchive takes chatrm''s switches but -Archive; chatrm takes no -Archive any more, says chatarchive does it, and moves nothing' (
    $arHas -eq $arWant -and $rmHas -eq $arWant -and $rmArchN -eq 3 -and $rmArch -notlike '*threw*' -and
    (Test-Path -LiteralPath $pArch) -and -not (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$idArch"))) "$arHas / $rmHas / $rmArch"
# what knows the command list knows chatarchive: Tab for its titles and
# -Provider, Enter's fill-in of a title typed in part, the cheat sheet, help
$arTab = { param($s) @((TabExpansion2 -inputScript $s -cursorColumn $s.Length).CompletionMatches | ForEach-Object CompletionText) }
$arTitles = & $arTab 'chatarchive Archive me'
$arProv = & $arTab 'chatarchive -Provider co'
$arSheet = (chat *>&1 | Out-String -Width 300)
Check 'chatarchive: Tab fills its titles and -Provider, Enter fills a title typed in part, the cheat sheet and Get-Help name it' (
    $arTitles -contains "'Archive me please'" -and ($arProv -join ',') -eq 'copilot,codex,copilotcli' -and
    (Test-ChatPartialTarget 'chatarchive Archive me') -and -not (Test-ChatPartialTarget "chatarchive 'Archive me please'") -and
    $arSheet -like '*chatarchive ...*chatrestore brings it back*' -and $arSheet -notlike '*-Archive*' -and
    (Get-Help chatarchive).Synopsis -like '*chatrestore brings*') "$($arTitles -join ',') / $($arProv -join ',')"
chatarchive 'Archive me please' -Force -NoWait *> $null
$man = Join-Path $script:ChatArchiveDir "claude\$idArch\manifest.json"
Check 'chatarchive moves the chat and its leftovers into data/archive' (-not (Test-Path -LiteralPath $pArch) -and -not (Test-Path -LiteralPath $archHist) -and (Test-Path -LiteralPath $man))
$tomb = if (Test-Path -LiteralPath $script:ChatTombPath) { [System.IO.File]::ReadAllText($script:ChatTombPath, $utf8) } else { '' }
Check 'the old path is tombstoned and leaves the index' ($tomb -like "*$idArch*" -and -not @(Get-ChatIndex | Where-Object { $_.Id -eq $idArch }))
Check 'chatrestore lists it' (@(Get-ChatArchive | Where-Object { $_.Id -eq $idArch }).Count -eq 1)
# what the window writes back on its next reload: a stub, no messages
[System.IO.File]::WriteAllText($pArch, ('{"type":"ai-title","aiTitle":"Archive me please","sessionId":"' + $idArch + '"}' + "`n"), $utf8)
chatrestore 'Archive me please' *> $null
$backText = if (Test-Path -LiteralPath $pArch) { [System.IO.File]::ReadAllText($pArch, $utf8) } else { '' }
Check 'restore replaces the stub with the chat, leftovers and all' ($backText -like '*archive this one*' -and (Test-Path -LiteralPath (Join-Path $archHist 'x')) -and -not (Test-Path -LiteralPath (Split-Path $man -Parent)))
$tomb = if (Test-Path -LiteralPath $script:ChatTombPath) { [System.IO.File]::ReadAllText($script:ChatTombPath, $utf8) } else { '' }
Check 'its tombstone is cleared and it is back in the index' ($tomb -notlike "*$idArch*" -and @(Get-ChatIndex | Where-Object { $_.Id -eq $idArch }).Count -eq 1)
chatarchive 'Archive me please' -Force -NoWait *> $null
[System.IO.File]::WriteAllText($pArch, ('{"type":"user","message":{"role":"user","content":"written since"},"sessionId":"x"}' + "`n"), $utf8)
chatrestore 'Archive me please' *> $null
Check 'restore never moves over a chat with messages in it' ((Test-Path -LiteralPath $man) -and ([System.IO.File]::ReadAllText($pArch, $utf8) -like '*written since*'))
Remove-Item -LiteralPath $pArch -Force
chatrestore 'Archive me please' *> $null
$env:FAKE_AGENTS = '[{"pid":1,"sessionId":"' + $idArch + '","kind":"interactive","status":"idle"}]'
chatarchive 'Archive me please' -Force -NoWait *> $null
Remove-Item env:FAKE_AGENTS
Check 'a chat still open in a window, which names no tab of it, is not archived' ((Test-Path -LiteralPath $pArch) -and -not (Test-Path -LiteralPath $man))

# The row menu's archive (Remove-ChatSessionById -Archive) and chatarchive on
# a chat open in a window: kept while working or in a terminal, kept when no
# window names its tab, else archived and the tab asked to close, with the
# reload request of kind archived. VS Code is made to look up, as find-delete
# does; this process stands for the window that holds the tab.
$aoDir = $script:ChatOverlayOpenTabsDir
$null = New-Item -ItemType Directory -Path $aoDir -Force
$aoStart = [DateTimeOffset]::new((Get-Process -Id $PID).StartTime).ToUnixTimeMilliseconds()
$aoWrite = {
    param([object[]]$Tabs, $Labels = $null)
    $o = [ordered]@{ v = 1; pid = $PID; started = $aoStart; window = "win$PID"; tabs = @($Tabs) }
    if ($null -ne $Labels) { $o.labels = @($Labels) }
    [System.IO.File]::WriteAllText((Join-Path $aoDir "$PID.json"), ($o | ConvertTo-Json -Compress -Depth 5), $utf8)
}
$aoTab = { param($sid, $label) [ordered]@{ sessionId = $sid; cwd = $projA; label = $label } }
$aoLive = { param($sid, $st, $ep) @([pscustomobject]@{ SessionId = $sid; Status = $st; Entrypoint = $ep; Kind = 'interactive' }) }
$idA1 = 'a1a1a1a1-0000-4000-8000-0000000000a1'
$idA2 = 'a1a1a1a1-0000-4000-8000-0000000000a2'
$idA3 = 'a1a1a1a1-0000-4000-8000-0000000000a3'
$pA1 = New-FakeChat $projA $idA1 'Row archive one' 1 @('one')
$pA2 = New-FakeChat $projA $idA2 'Row archive cli' 1 @('two')
$pA3 = New-FakeChat $projA $idA3 'Row archive held' 1 @('three')
function Get-Process {
    [CmdletBinding()] param([string[]]$Name, [int[]]$Id)
    if ($Name) { return [pscustomobject]@{ Name = 'Code' } }
    Microsoft.PowerShell.Management\Get-Process @PSBoundParameters
}
$aoReloadWas = Read-TestFile $script:ChatReloadPath
try {
    & $aoWrite @()
    $aoBusy = Remove-ChatSessionById $idA1 $projA 'Row archive one' $claudeHome (& $aoLive $idA1 'busy' 'claude-vscode') -Archive
    $aoTerm = Remove-ChatSessionById $idA1 $projA 'Row archive one' $claudeHome (& $aoLive $idA1 'idle' 'cli') -Archive
    $aoRun = Remove-ChatSessionById $idA1 $projA 'Row archive one' $claudeHome (& $aoLive $idA1 'idle' 'sdk-cli') -Archive
    $aoNoTab = Remove-ChatSessionById $idA1 $projA 'Row archive one' $claudeHome (& $aoLive $idA1 'idle' 'claude-vscode') -Archive
    Check 'the row menu''s archive: kept while it works, in a terminal or running a queued prompt, and when open in a window that names no tab - in archive''s words, nothing moved' (
        -not $aoBusy.Done -and $aoBusy.Say -eq '"Row archive one" is working - archive it once it finishes.' -and
        -not $aoTerm.Done -and $aoTerm.Say -like '*open in a terminal*' -and
        -not $aoRun.Done -and $aoRun.Say -eq '"Row archive one" has a queued prompt running in it - archive it once that ends.' -and
        -not $aoNoTab.Done -and $aoNoTab.Say -eq '"Row archive one" is open in a VS Code window where its tab cannot be told apart - close it there, then archive it.' -and
        (Test-Path -LiteralPath $pA1) -and -not (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$idA1"))) "$($aoBusy.Say) | $($aoTerm.Say) | $($aoRun.Say) | $($aoNoTab.Say)"
    & $aoWrite @((& $aoTab $idA1 'Row archive one'))
    Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
    $aoOk = Remove-ChatSessionById $idA1 $projA 'Row archive one' $claudeHome (& $aoLive $idA1 'idle' 'claude-vscode') -Archive
    $aoRq = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
    $aoTomb = if (Test-Path -LiteralPath $script:ChatTombPath) { [System.IO.File]::ReadAllText($script:ChatTombPath, $utf8) } else { '' }
    $aoTabs = @($aoRq.closeTabs)
    Check 'the row menu''s archive of an idle chat open in a window that names its tab: archived with manifest, tombstone and no index row, and the reload request of kind archived asks that tab to close' (
        $aoOk.Done -and $aoOk.Say -eq 'Archived "Row archive one".' -and -not (Test-Path -LiteralPath $pA1) -and
        (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$idA1\manifest.json")) -and $aoTomb -like "*$idA1*" -and
        -not @(Get-ChatIndex | Where-Object { $_.Id -eq $idA1 }) -and
        $aoRq.kind -eq 'archived' -and $aoRq.cwd -eq $projA -and $aoTabs.Count -eq 1 -and $aoTabs[0].hostPid -eq $PID -and
        $aoTabs[0].sessionId -eq $idA1 -and $aoTabs[0].label -eq 'Row archive one' -and -not ($aoRq.PSObject.Properties.Name -contains 'sessionId')) ($aoRq | ConvertTo-Json -Compress -Depth 5)
    $aoTwice = Remove-ChatSessionById $idA1 $projA 'Row archive one' $claudeHome @() -Archive
    Check 'and archived again: not on disk any more' (-not $aoTwice.Done -and $aoTwice.Say -like '*not on disk*') $aoTwice.Say
    # a chat nobody has open and no window has as a tab: archived, no closeTabs
    & $aoWrite @()
    Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
    $aoPlain = Remove-ChatSessionById $idA2 $projA 'Row archive cli' $claudeHome @() -Archive
    $aoRq2 = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
    Check 'the row menu''s archive of a chat that is not open: archived, a request of kind archived with no closeTabs' (
        $aoPlain.Done -and $aoPlain.Say -eq 'Archived "Row archive cli".' -and -not (Test-Path -LiteralPath $pA2) -and
        $aoRq2.kind -eq 'archived' -and -not ($aoRq2.PSObject.Properties.Name -contains 'closeTabs')) ($aoRq2 | ConvertTo-Json -Compress -Depth 5)
    chatrestore 'Row archive cli' *> $null
    # a queued prompt holds it: kept, chatarchive's -DropJobs named
    $jA = New-TestJob 'Row archive held' 'keep me'
    $aoHeld = Remove-ChatSessionById $idA3 $projA 'Row archive held' $claudeHome @() -Archive
    Check 'the row menu''s archive of a chat a queued prompt is for: kept, and chatarchive -DropJobs named' (
        -not $aoHeld.Done -and $aoHeld.Say -like '*queued for it - kept. chatarchive -DropJobs drops them first.' -and (Test-Path -LiteralPath $pA3)) $aoHeld.Say
    # a label another chat shares: no window names the chat, one shows its
    # label (Request-ChatTabClose). Asked before the archive; none answers,
    # so it is archived all the same, with Warn and the tab named. A chat
    # kept for being open in a window with no tab named asks nothing.
    $idA4 = 'a1a1a1a1-0000-4000-8000-0000000000a4'
    $pA4 = New-FakeChat $projA $idA4 'Row archive label' 1 @('four')
    $aoAckWas = $script:ChatCloseAckSeconds, $script:ChatCloseAckPollMs, $script:ChatCloseRequestSeam
    $script:ChatCloseAckSeconds = 0.3
    $script:ChatCloseAckPollMs = 25
    $script:AoAsked = 0
    $script:ChatCloseRequestSeam = { param($r) $script:AoAsked++ }
    try {
        & $aoWrite @() @('Row archive label')
        $aoKeptLive = Remove-ChatSessionById $idA4 $projA 'Row archive label' $claudeHome (& $aoLive $idA4 'idle' 'claude-vscode') -Archive
        $aoKeptAsked = $script:AoAsked
        Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
        $aoLabel = Remove-ChatSessionById $idA4 $projA 'Row archive label' $claudeHome @() -Archive
        Check 'the row menu''s archive of a chat whose label a window shows: archived all the same, Warn, the window named; a chat refused for being open asks nothing' (
            -not $aoKeptLive.Done -and $aoKeptAsked -eq 0 -and $aoLabel.Done -and $aoLabel.Warn -eq $true -and $script:AoAsked -eq 1 -and -not (Test-Path -LiteralPath $pA4) -and
            $aoLabel.Say -ceq ('Archived "Row archive label" - its tab in win' + $PID + ' may still be open (its label is shared with another chat). Close it there.') -and
            (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$idA4\manifest.json"))) "$($aoLabel.Say) | $($aoKeptLive.Say)"
    }
    finally {
        $script:ChatCloseAckSeconds, $script:ChatCloseAckPollMs, $script:ChatCloseRequestSeam = $aoAckWas
    }
    # chatarchive: a window names the tab of an idle chat it has open, so it goes, and its request closes the tab
    & $aoWrite @((& $aoTab $idA2 'Row archive cli'))
    Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
    $env:FAKE_AGENTS = '[{"pid":1,"sessionId":"' + $idA2 + '","kind":"interactive","status":"idle","entrypoint":"claude-vscode"}]'
    try { chatarchive $idA2 -Force -NoWait *> $null } finally { Remove-Item env:FAKE_AGENTS }
    $aoRq3 = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
    $aoTabs3 = @($aoRq3.closeTabs)
    Check 'chatarchive of an idle chat open in a window that names its tab: archived, the request of kind archived asks that window to close the tab' (
        -not (Test-Path -LiteralPath $pA2) -and (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$idA2\manifest.json")) -and
        $aoRq3.kind -eq 'archived' -and $aoTabs3.Count -eq 1 -and $aoTabs3[0].hostPid -eq $PID -and $aoTabs3[0].label -eq 'Row archive cli' -and $aoTabs3[0].sessionId -eq $idA2) ($aoRq3 | ConvertTo-Json -Compress -Depth 5)
    # the same, working: kept all the same, tab and all
    chatrestore 'Row archive cli' *> $null
    Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
    $env:FAKE_AGENTS = '[{"pid":1,"sessionId":"' + $idA2 + '","kind":"interactive","status":"busy","entrypoint":"claude-vscode"}]'
    try { chatarchive $idA2 -Force -NoWait *> $null } finally { Remove-Item env:FAKE_AGENTS }
    Check 'chatarchive of a chat open in a window but working: kept, tab or none' (
        (Test-Path -LiteralPath $pA2) -and -not (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$idA2")) -and -not (Test-Path -LiteralPath $script:ChatReloadPath)) ''
    # a print-mode run of the chat (someone's own claude -p, a phone reply),
    # idle and naming no entrypoint: kept all the same, a tab named or not
    $printEntry = '"kind":"print","status":"idle"'
    $env:FAKE_AGENTS = '[{"pid":1,"sessionId":"' + $idA2 + '",' + $printEntry + '}]'
    try { chatarchive $idA2 -Force -NoWait *> $null } finally { Remove-Item env:FAKE_AGENTS }
    Check 'chatarchive of a chat a print-mode run has open, a window naming its tab: kept, nothing moved' (
        (Test-Path -LiteralPath $pA2) -and -not (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$idA2"))) ''
    # Save-ChatArchive -Live: the registry the caller passes, not one it asks for
    $aoHit = [pscustomobject]@{ Provider = 'claude'; File = (Get-Item -LiteralPath $pA2); Record = (& $script:ChatProviders['claude'].Describe (Get-Item -LiteralPath $pA2)) }
    $aoPrint = @([pscustomobject]@{ SessionId = $idA2; Status = 'idle'; Entrypoint = ''; Kind = 'print' })
    $aoL1 = Save-ChatArchive $aoHit -Live (& $aoLive $idA2 'idle' 'claude-vscode') 6>$null
    $aoL2 = Save-ChatArchive $aoHit -Live $aoPrint -Closing 6>$null
    Check 'Save-ChatArchive -Live: an idle chat open in a window is kept without -Closing, and a print-mode run of it is kept with it' (
        -not $aoL1 -and -not $aoL2 -and (Test-Path -LiteralPath $pA2)) "$aoL1 $aoL2"
    $env:FAKE_AGENTS = '[{"pid":1,"sessionId":"' + $idA2 + '","kind":"interactive","status":"idle","entrypoint":"claude-vscode"}]'
    try { $aoL3 = Save-ChatArchive $aoHit -Live @() 6>$null } finally { Remove-Item env:FAKE_AGENTS }
    Check 'Save-ChatArchive -Live @(): the bound empty registry wins over the one FAKE_AGENTS shows open' ($aoL3 -and -not (Test-Path -LiteralPath $pA2)) "$aoL3"
    chatrestore 'Row archive cli' *> $null
    $aoL4 = Save-ChatArchive $aoHit -Live (& $aoLive $idA2 'idle' 'claude-vscode') -Closing 6>$null
    Check 'Save-ChatArchive -Live ... -Closing: an idle chat open in a window goes' ($aoL4 -and -not (Test-Path -LiteralPath $pA2)) "$aoL4"
    chatrestore 'Row archive cli' *> $null
    chatarchive 'Row archive held' -Force -DropJobs -NoWait *> $null
    Check 'chatarchive -DropJobs drops the prompt, then archives' (-not (Test-Path -LiteralPath $pA3) -and -not (Find-ChatqJob $jA.id) -and (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$idA3\manifest.json")))
}
finally {
    Remove-Item function:Get-Process
    Remove-Item -LiteralPath (Join-Path $aoDir "$PID.json") -Force -EA SilentlyContinue
    Restore-TestFile $script:ChatReloadPath $aoReloadWas
    foreach ($i in $idA1, $idA2, $idA3) { Remove-Item -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$i") -Recurse -Force -EA SilentlyContinue }
}
chatarchive 'Codex gitignore thread' -Force -NoWait *> $null
$cxArch = @(Get-ChildItem -LiteralPath (Join-Path $codexHome 'archived_sessions') -Filter "*$cxId*" -Recurse -File -EA SilentlyContinue)
Check 'a Codex thread goes through codex archive' ($cxArch.Count -eq 1 -and -not (Test-Path -LiteralPath $cxPath))
Check 'and chatrestore lists it too' (@(Get-ChatArchive | Where-Object { $_.Id -eq $cxId -and $_.Provider -eq 'codex' }).Count -eq 1)
chatrestore 'Codex gitignore thread' *> $null
Check 'codex unarchive brings it back' ((Test-Path -LiteralPath $cxPath) -and -not (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "codex\$cxId")))
# One home per thread (F4): codex archive and unarchive are told the home
# the rollout is under, and the manifest keeps it - never a CODEX_HOME the
# shell set since chatq loaded, where codex would find no such thread
Check 'Get-ChatCodexHomeOf: the folder over sessions/ or archived_sessions/, else none' (
    (Get-ChatCodexHomeOf 'D:\acct2\.codex\sessions\2026\09\20\rollout-x.jsonl') -eq 'D:\acct2\.codex' -and
    (Get-ChatCodexHomeOf 'D:\acct2\.codex\archived_sessions\2026\09\20\rollout-x.jsonl') -eq 'D:\acct2\.codex' -and
    $null -eq (Get-ChatCodexHomeOf 'D:\acct2\.codex\rollout-x.jsonl') -and $null -eq (Get-ChatCodexHomeOf '')) ''
$cxEnvWas = $env:CODEX_HOME
$cxElse = Join-Path $sb 'codex-elsewhere'
$cxMan = $null; $cxRow = $null; $cxGone = $false; $cxBack = $false
try {
    $env:CODEX_HOME = $cxElse
    chatarchive 'Codex gitignore thread' -Force -NoWait *> $null
    $cxGone = -not (Test-Path -LiteralPath $cxPath)
    $cxMan = Read-ChatqJson (Join-Path $script:ChatArchiveDir "codex\$cxId\manifest.json")
    $cxRow = @(Get-ChatArchive | Where-Object { $_.Id -eq $cxId })[0]
    chatrestore 'Codex gitignore thread' *> $null
    $cxBack = Test-Path -LiteralPath $cxPath
}
finally { $env:CODEX_HOME = $cxEnvWas }
Check 'archive and restore go to the rollout''s own Codex home, kept in the manifest, whatever CODEX_HOME says by then' (
    $cxGone -and $cxMan -and $cxMan.home -eq $codexHome -and $cxRow -and $cxRow.CodexHome -eq $codexHome -and $cxBack -and
    -not (Test-Path -LiteralPath $cxElse)) "gone $cxGone, manifest home $(if ($cxMan) { $cxMan.home }), row home $(if ($cxRow) { $cxRow.CodexHome }), back $cxBack"
# a second account's archived_sessions is listed when asked for, with its home
$cxSecond = Join-Path $sb 'codex-second'
$cxSecId = '01900000-0000-7000-8000-0000000000c1'
$cxSecDir = Join-Path $cxSecond 'archived_sessions\2026\09\22'
$null = New-Item -ItemType Directory -Path $cxSecDir -Force
[System.IO.File]::WriteAllText((Join-Path $cxSecDir "rollout-2026-09-22T08-00-00-$cxSecId.jsonl"), $cxLines[0] + "`n", $utf8)
$secRow = @(Get-ChatArchive -CodexHome $cxSecond | Where-Object { $_.Id -eq $cxSecId })[0]
$secDefault = @(Get-ChatArchive | Where-Object { $_.Id -eq $cxSecId })
Remove-Item -LiteralPath $cxSecond -Recurse -Force -EA SilentlyContinue
Check 'Get-ChatArchive -CodexHome lists that home''s archived threads, each carrying the home; the default does not' (
    $secRow -and $secRow.Provider -eq 'codex' -and $secRow.CodexHome -eq $cxSecond -and $secDefault.Count -eq 0) "$(if ($secRow) { $secRow.CodexHome }) / $($secDefault.Count)"

# A Codex thread at work is kept out of the archive (Get-ChatCodexBusy): read
# from the rollout alone, as Codex keeps no registry another process can read
$cxEvent = {
    param([datetime]$At, $Payload)
    ([ordered]@{ timestamp = $At.ToUniversalTime().ToString('o'); type = 'event_msg'; payload = $Payload } | ConvertTo-Json -Compress -Depth 6) + "`n"
}
$cxBusyDir = Join-Path $sb 'codex-busy'
$null = New-Item -ItemType Directory -Path $cxBusyDir -Force
$cxBusy = Join-Path $cxBusyDir 'rollout-2026-09-20T11-00-00-01900000-0000-7000-8000-0000000000b1.jsonl'
$cxHead = [System.IO.File]::ReadAllText($cxPath, $utf8)
# a turn reads open only while a codex holds the rollout open to write, as a
# live one does: held here as codex holds it, every share allowed
$cxHeld = {
    param([string]$P, [scriptblock]$Do)
    $h = [System.IO.FileStream]::new($P, [System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite, ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
    try { & $Do } finally { $h.Dispose() }
}
$tNow = Get-Date
$tTen = $tNow.AddMinutes(-10)
# a record written just now: Codex is writing
[System.IO.File]::WriteAllText($cxBusy, $cxHead + (& $cxEvent $tNow ([ordered]@{ type = 'agent_message'; message = 'working on it' })), $utf8)
$b = Get-ChatCodexBusy $cxBusy
Check 'a Codex rollout with a record written just now is busy, writing' ($b -and $b.Why -eq 'writing')
# only touched, its records an hour old: nothing wrote a turn
[System.IO.File]::WriteAllText($cxBusy, $cxHead, $utf8)
Check 'one only touched, its records old, is not' ($null -eq (Get-ChatCodexBusy $cxBusy))
# a turn that started ten minutes ago and has not ended: waiting on an
# approval, or inside a long command, writes nothing
[System.IO.File]::WriteAllText($cxBusy, $cxHead + (& $cxEvent $tTen ([ordered]@{ type = 'task_started'; turn_id = 't1'; model_context_window = 258400 })), $utf8)
$b = & $cxHeld $cxBusy { Get-ChatCodexBusy $cxBusy }
Check 'a task_started with no end is a turn going, and says when it started' ($b -and $b.Why -eq 'turn' -and $b.At -and [Math]::Abs(($b.At - $tTen).TotalSeconds) -lt 2)
# the same start in a rollout no codex holds: its codex was killed (a job
# stopped with taskkill writes no end), so nothing is left to wait for
Check 'an open turn in a rollout no process holds is a dead one' ($null -eq (Get-ChatCodexBusy $cxBusy)) "$((Get-ChatCodexBusy $cxBusy) | ConvertTo-Json -Compress)"
# a killed turn t0 with no end, then a later turn t1 that finished: one turn
# at a time, so t1's start ended t0 - held open by the panel, still not busy
[System.IO.File]::WriteAllText($cxBusy, $cxHead + (& $cxEvent $tTen.AddMinutes(-5) ([ordered]@{ type = 'task_started'; turn_id = 't0' })) +
    (& $cxEvent $tTen ([ordered]@{ type = 'task_started'; turn_id = 't1' })) + (& $cxEvent $tTen.AddMinutes(1) ([ordered]@{ type = 'task_complete'; turn_id = 't1'; last_agent_message = 'done' })), $utf8)
$b = & $cxHeld $cxBusy { Get-ChatCodexBusy $cxBusy }
Check 'a turn left open by a killed codex, then a later one finished: not busy' ($null -eq $b) "$($b | ConvertTo-Json -Compress)"
$cxDone = $cxHead + (& $cxEvent $tTen.AddMinutes(-5) ([ordered]@{ type = 'task_started'; turn_id = 't0' })) + (& $cxEvent $tTen.AddMinutes(-4) ([ordered]@{ type = 'task_complete'; turn_id = 't0'; last_agent_message = 'done' }))
[System.IO.File]::WriteAllText($cxBusy, $cxDone + (& $cxEvent $tTen ([ordered]@{ type = 'task_started'; turn_id = 't1' })) + (& $cxEvent $tTen.AddMinutes(1) ([ordered]@{ type = 'task_complete'; turn_id = 't1'; last_agent_message = 'done' })), $utf8)
Check 'every turn ended by its task_complete: not busy' ($null -eq (Get-ChatCodexBusy $cxBusy))
[System.IO.File]::WriteAllText($cxBusy, $cxDone + (& $cxEvent $tTen ([ordered]@{ type = 'task_started'; turn_id = 't1' })) + (& $cxEvent $tTen.AddMinutes(1) ([ordered]@{ type = 'turn_aborted'; turn_id = 't1'; reason = 'interrupted' })), $utf8)
Check 'a turn you stopped (turn_aborted) is not busy either' ($null -eq (Get-ChatCodexBusy $cxBusy))
# an older turn ended, the newest one not: busy, from the newest one's start
[System.IO.File]::WriteAllText($cxBusy, $cxDone + (& $cxEvent $tTen ([ordered]@{ type = 'task_started'; turn_id = 't1' })), $utf8)
$b = & $cxHeld $cxBusy { Get-ChatCodexBusy $cxBusy }
Check 'an ended turn before an open one leaves it open' ($b -and $b.Why -eq 'turn' -and [Math]::Abs(($b.At - $tTen).TotalSeconds) -lt 2)
# a start only quoted in a reply's text is escaped there, never an event
$cxQuote = [ordered]@{ type = 'agent_message'; message = 'the rollout reads {"type":"task_started","turn_id":"t9"}' }
[System.IO.File]::WriteAllText($cxBusy, $cxDone + (& $cxEvent $tTen $cxQuote), $utf8)
Check 'a task_started quoted in a reply is not a turn' ($null -eq (Get-ChatCodexBusy $cxBusy))
# an open turn in a rollout not written for half a day: its codex was killed
[System.IO.File]::WriteAllText($cxBusy, $cxDone + (& $cxEvent $tTen ([ordered]@{ type = 'task_started'; turn_id = 't1' })), $utf8)
(Get-Item -LiteralPath $cxBusy).LastWriteTime = $tNow.AddHours(-($script:ChatCodexTurnStaleHours + 1))
Check 'an open turn in a rollout untouched for ChatCodexTurnStaleHours is a dead one' ($null -eq (Get-ChatCodexBusy $cxBusy -Now $tNow))
# a start further back than the tail read: missed, and only the written check is left
[System.IO.File]::WriteAllText($cxBusy, $cxHead + (& $cxEvent $tTen ([ordered]@{ type = 'task_started'; turn_id = 't1' })) + (& $cxEvent $tTen ([ordered]@{ type = 'agent_message'; message = ('x' * 4096) })), $utf8)
Check 'a start further back than -Size is missed, as its comment says' ($null -eq (Get-ChatCodexBusy $cxBusy -Size 2048))
Remove-Item -LiteralPath $cxBusyDir -Recurse -Force -EA SilentlyContinue

# end to end on the sandbox's own thread, put back as it was after each
$cxBytes = [System.IO.File]::ReadAllBytes($cxPath)
$cxWrote = (Get-Item -LiteralPath $cxPath).LastWriteTime
$cxArchived = { @(Get-ChildItem -LiteralPath (Join-Path $codexHome 'archived_sessions') -Filter "*$cxId*" -Recurse -File -EA SilentlyContinue).Count }
try {
    [System.IO.File]::AppendAllText($cxPath, (& $cxEvent (Get-Date) ([ordered]@{ type = 'agent_message'; message = 'working on it' })), $utf8)
    $cxOut = (chatarchive 'Codex gitignore thread' -Force -NoWait *>&1 | Out-String -Width 300)
    Check 'chatarchive keeps a Codex thread written just now in sessions/, and says why' ((Test-Path -LiteralPath $cxPath) -and (& $cxArchived) -eq 0 -and -not (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "codex\$cxId")) -and $cxOut -like '*Codex is writing to it*')
    [System.IO.File]::WriteAllBytes($cxPath, $cxBytes)
    [System.IO.File]::AppendAllText($cxPath, (& $cxEvent (Get-Date).AddMinutes(-10) ([ordered]@{ type = 'task_started'; turn_id = 't1' })), $utf8)
    $cxOut = & $cxHeld $cxPath { chatarchive 'Codex gitignore thread' -Force -NoWait *>&1 | Out-String -Width 300 }
    Check 'and one whose turn has not ended, though nothing was written for 10 minutes' ((Test-Path -LiteralPath $cxPath) -and (& $cxArchived) -eq 0 -and $cxOut -like '*has not ended*')
}
finally {
    [System.IO.File]::WriteAllBytes($cxPath, $cxBytes)
    (Get-Item -LiteralPath $cxPath).LastWriteTime = $cxWrote
}
chatarchive 'Archive me please' -Force -NoWait *> $null
chatuninstall -All *> $null
Check 'chatuninstall -All will not take the only copy of an archived chat' ((Test-Path -LiteralPath $man) -and (Test-Path -LiteralPath (Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')))
chatrestore 'Archive me please' *> $null

# chatarchive -OlderThan <days>: the Claude chats Claude Code's own cleanup
# would delete, archived in one go. One chat idle 40 days, one idle a day; the
# title words narrow the list, and the list is what the sandbox's own old
# chats do not disturb.
$otOld = 'a2a2a2a2-0000-4000-8000-0000000000a1'
$otNew = 'a2a2a2a2-0000-4000-8000-0000000000a2'
$pOtOld = New-FakeChat $projA $otOld 'Idle probe stale' (40 * 24) @('stale')
$pOtNew = New-FakeChat $projA $otNew 'Idle probe fresh' 24 @('fresh')
$otSettings = Join-Path $claudeHome 'settings.json'
$otHad = Test-Path -LiteralPath $otSettings
$otKept = if ($otHad) { [System.IO.File]::ReadAllBytes($otSettings) }
try {
    if ($otHad) { Remove-Item -LiteralPath $otSettings -Force }
    $otWhat = (chatarchive 'Idle probe' -OlderThan 25 -WhatIf *>&1 | Out-String -Width 300)
    Check 'chatarchive -OlderThan -WhatIf lists only the chat idle past the days, says Claude''s 30 when settings.json is absent, and moves nothing' (
        $otWhat -like '*Claude Code deletes chats idle over 30 days (cleanupPeriodDays in settings.json).*' -and
        $otWhat -like '*Idle probe stale*' -and $otWhat -notlike '*Idle probe fresh*' -and $otWhat -like '*-WhatIf: nothing changed*' -and
        (Test-Path -LiteralPath $pOtOld) -and (Test-Path -LiteralPath $pOtNew) -and
        -not (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$otOld"))) $otWhat
    $otNone = (chatarchive 'Idle probe' -OlderThan 100 -Force -NoWait *>&1 | Out-String -Width 300)
    Check 'chatarchive -OlderThan with no chat that idle says so and moves nothing' ($otNone -like '*no chats idle over 100 days*' -and (Test-Path -LiteralPath $pOtOld)) $otNone
    $otCx = (chatarchive 'Idle probe' -OlderThan 25 -Provider codex -Force -NoWait *>&1 | Out-String -Width 300)
    Check 'chatarchive -OlderThan with -Provider codex is refused in a line, and does nothing' (
        $otCx -like '*-OlderThan archives Claude chats only: Codex and Copilot keep their own*' -and $otCx -notlike '*Idle probe*' -and (Test-Path -LiteralPath $pOtOld)) $otCx

    # cleanupPeriodDays: read from the claude home's settings.json, a positive whole number or 30
    $otDays = foreach ($v in '7', '0', '-3', '2.5', '"9"', 'true', 'null') {
        [System.IO.File]::WriteAllText($otSettings, '{"cleanupPeriodDays": ' + $v + '}', $utf8)
        Get-ChatClaudeCleanupDays
    }
    [System.IO.File]::WriteAllText($otSettings, '{"cleanupPeriodDays": 7}', $utf8)
    $otSet = (chatarchive 'Idle probe' -OlderThan 25 -WhatIf *>&1 | Out-String -Width 300)
    [System.IO.File]::WriteAllText($otSettings, 'not json', $utf8)
    $otBad = Get-ChatClaudeCleanupDays
    Check 'cleanupPeriodDays: a positive whole number is taken and printed, anything else is 30' (
        ($otDays -join ',') -eq '7,30,30,30,30,30,30' -and $otBad -eq 30 -and
        $otSet -like '*Claude Code deletes chats idle over 7 days (cleanupPeriodDays in settings.json).*') ($otDays -join ',')
}
finally {
    Remove-Item -LiteralPath $otSettings -Force -EA SilentlyContinue
    if ($otHad) { [System.IO.File]::WriteAllBytes($otSettings, $otKept) }
}
chatarchive 'Idle probe' -OlderThan 25 -Force -NoWait *> $null
Check 'chatarchive -OlderThan -Force archives only the chat idle past the days; the fresh one stays' (
    -not (Test-Path -LiteralPath $pOtOld) -and (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$otOld\manifest.json")) -and
    (Test-Path -LiteralPath $pOtNew) -and -not (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$otNew")))
chatrestore 'Idle probe stale' *> $null
Check 'and chatrestore brings that one back' ((Test-Path -LiteralPath $pOtOld) -and -not (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$otOld")))
Remove-Item -LiteralPath $pOtOld, $pOtNew -Force -EA SilentlyContinue
