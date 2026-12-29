# tests/sections/find-delete.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'the loader, install and uninstall'
$exe = (Get-Process -Id $PID).Path
$dgTab = { param($s) @((TabExpansion2 -inputScript $s -cursorColumn $s.Length).CompletionMatches | ForEach-Object CompletionText) }
Check 'gemini: -Provider g completes to gemini' ((& $dgTab 'chatfind -Provider g') -contains 'gemini')
Check 'antigravity: -Provider a completes to antigravity' ((& $dgTab 'chatfind -Provider a') -contains 'antigravity')
# the cycler's rows are chatq-cli's (`complete cycle`)
if (-not $suiteCli) { Write-Host '  skip  the cycler''s rows - no -Cli <exe> given' -ForegroundColor Yellow }
else {
chatindex *> $null
Check 'Tab cycling skips a subagent chat' (@(Get-ChatCycleRows 'Hidden sub').Count -eq 0)
Check 'chatq cycling skips Copilot, chatrm cycling does not' (@(Get-ChatCycleRows 'Copilot' -Queue).Count -eq 0 -and @(Get-ChatCycleRows 'Copilot').Count -eq 1)
}
Check 'a tail left mid-line comes off a chatq line' (("chatq 'Parser rewrite' (1h) #1/2 -Prompt 'x'" -replace $script:ChatMidTailPattern, '') -eq "chatq 'Parser rewrite' -Prompt 'x'")
Start-ChatGhostWatch
Check 'no ghost watch inside the background watcher' (-not (Test-ChatGhostWatch))

# one profile line for both halves, and uninstall takes only that, in the
# run's own $PROFILE (sandbox.ps1)
Check 'the run has a $PROFILE of its own, in its sandbox' ($PROFILE -eq (Join-Path $sb 'profile.ps1')) "$PROFILE"
[System.IO.File]::WriteAllLines($PROFILE, [string[]]@('. "C:\x\chatrm\chatrm.ps1"', 'Set-Alias foo bar', '. "C:\x\chatq\chatq.ps1"', '. "C:\x\VS-code-chat-manager\VS-code-chat-manager.ps1"', '. "C:\x\claude-codex-chat-manager\claude-codex-chat-manager.ps1"'))
$lineBefore = Test-ChatProfileLine
# the rest of chatinstall is chatq-cli's (`install-finish`): every check of it
# needs -Cli. A watcher runs as far as its lock says
if (-not $suiteCli) { Write-Host '  skip  chatinstall''s version line, restart and no-overlay line - no -Cli <exe> given' -ForegroundColor Yellow }
$ciHeld = [System.IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
Remove-Item -LiteralPath $script:ChatqRestartPath -Force -EA SilentlyContinue
try {
    chatinstall -NoRestart *> $null
    $lineAfter = Test-ChatProfileLine
    $ciKept = Test-Path -LiteralPath $script:ChatqRestartPath
    chatinstall *> $null
    $ciMoved = Test-Path -LiteralPath $script:ChatqRestartPath
}
finally {
    $ciHeld.Dispose()
    Remove-Item -LiteralPath $script:ChatqRestartPath -Force -EA SilentlyContinue
}
# no overlay exe for this version on Windows: chatinstall ends with a line
# that says so and what to do; with the exe staged it says nothing of it
$ciNo = (@(chatinstall -NoRestart *>&1) | ForEach-Object { "$_" }) -join "`n"
$ciBin = Join-Path (Join-Path (Join-Path (Join-Path $script:ChatRoot 'bin') $script:ChatVersion) 'x86_64-pc-windows-msvc') 'chatq-overlay.exe'
$null = New-Item -ItemType Directory -Path (Split-Path $ciBin -Parent) -Force
[System.IO.File]::WriteAllText($ciBin, 'x')
$ciYes = (@(chatinstall -NoRestart *>&1) | ForEach-Object { "$_" }) -join "`n"
# its own file, and the folders only when they were its own: under -Chatqd
# the suite's chatqd.exe is beside it
Remove-Item -LiteralPath $ciBin -Force -EA SilentlyContinue
if (-not $suiteChatqd) { Remove-Item -LiteralPath (Join-Path $script:ChatRoot 'bin') -Recurse -Force -EA SilentlyContinue }
Check 'chatinstall on Windows ends with the no-overlay line and the fix when no exe is staged for this version, and says nothing of it when one is' (
    -not $suiteCli -or -not $script:ChatqIsWindows -or ($ciNo -like "*no overlay on this PC for $($script:ChatVersion) - there is no chatq-overlay.exe for it*" -and
        $ciNo -like '*install the VS Code extension, or put chatq-overlay.exe at *' -and $ciYes -notlike '*no overlay on this PC*')) "$ciNo / $ciYes"
# the build stamp (data/build.json, from tools/install-local.ps1): Get-ChatBuildStamp
# reads it only at the loader's own version, and never fails
$bsDir = Join-Path $sb 'stamp'
$null = New-Item -ItemType Directory -Path $bsDir -Force
$bsV = [string]$script:ChatVersion
$bsSha = '0123456789abcdef0123456789abcdef01234567'
$bsPut = {
    param($Name, $Text)
    $f = Join-Path $bsDir $Name
    [System.IO.File]::WriteAllText($f, $Text)
    return $f
}
$bsClean = & $bsPut 'clean.json' ('{"version":"' + $bsV + '","commit":"' + $bsSha + '","dirty":false,"changed":0,"built":"2026-11-28T05:04:00Z"}')
$bsDirty = & $bsPut 'dirty.json' ('{"version":"' + $bsV + '","commit":"' + $bsSha + '","dirty":true,"changed":3,"built":"2026-11-28T05:04:00Z"}')
$bsOther = & $bsPut 'other.json' ('{"version":"0.0.1","commit":"' + $bsSha + '","dirty":false,"changed":0,"built":"2026-11-28T05:04:00Z"}')
$bsNoGit = & $bsPut 'nogit.json' ('{"version":"' + $bsV + '","commit":null,"dirty":null,"changed":null,"built":"2026-11-28T05:04:00Z"}')
$bsBad = & $bsPut 'bad.json' '{"version": '
$bsWhen = ([datetimeoffset]::Parse('2026-11-28T05:04:00Z')).LocalDateTime.ToString('d MMM HH:mm', [cultureinfo]::InvariantCulture)
Check 'Get-ChatBuildStamp: clean is the commit, dirty the working tree with its changed count and local build time' (
    (Get-ChatBuildStamp -Path $bsClean) -eq 'commit 0123456' -and
    (Get-ChatBuildStamp -Path $bsDirty) -eq "working tree 0123456 + 3 changed, $bsWhen") "$(Get-ChatBuildStamp -Path $bsClean) / $(Get-ChatBuildStamp -Path $bsDirty) / $bsWhen"
Check 'Get-ChatBuildStamp: another version, no commit, malformed, a missing file: empty, no error' (
    (Get-ChatBuildStamp -Path $bsOther) -eq '' -and (Get-ChatBuildStamp -Path $bsNoGit) -eq '' -and (Get-ChatBuildStamp -Path $bsBad) -eq '' -and
    (Get-ChatBuildStamp -Path (Join-Path $bsDir 'none.json')) -eq '' -and (Get-ChatBuildStamp -Path $bsClean -Version '0.0.1') -eq '')
# chatinstall's version line carries it from <root>/data/build.json, and nothing without one
$bsLive = Join-Path (Join-Path $script:ChatRoot 'data') 'build.json'
$null = New-Item -ItemType Directory -Path (Split-Path $bsLive -Parent) -Force
Copy-Item -LiteralPath $bsDirty -Destination $bsLive -Force
$bsWith = (@(chatinstall -NoRestart *>&1) | ForEach-Object { "$_" }) -join "`n"
Remove-Item -LiteralPath $bsLive -Force
$bsWithout = (@(chatinstall -NoRestart *>&1) | ForEach-Object { "$_" }) -join "`n"
Check 'chatinstall''s version line ends with the build when data/build.json is at this version, and has nothing added without one' (
    -not $suiteCli -or ($bsWith -like "*version $bsV - unchanged (working tree 0123456 + 3 changed, $bsWhen)*" -and $bsWithout -like "*version $bsV - unchanged`n*")) "$bsWith / $bsWithout"
$pl = @(Get-Content -LiteralPath $PROFILE)
$me = Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1'
Check 'one install line replaces chatrm''s, chatq''s and the loader''s under both its old names' (@($pl | Where-Object { $_ -match $script:ChatProfilePattern }).Count -eq 1 -and
    ($pl -join "`n").Contains($me) -and $pl -contains 'Set-Alias foo bar') ($pl -join ' | ')
Check 'chatinstall moves a running watcher to this copy; -NoRestart, for the extension, leaves it' (-not $suiteCli -or (-not $ciKept -and $ciMoved)) "$ciKept $ciMoved"
chatuninstall *> $null
$pl = @(Get-Content -LiteralPath $PROFILE)
Check 'uninstall leaves the rest of the profile alone' ($pl.Count -eq 1 -and $pl[0] -eq 'Set-Alias foo bar') ($pl -join ' | ')
Check 'Test-ChatProfileLine: only a line loading this copy counts, not an old tool''s' (-not $lineBefore -and $lineAfter -and -not (Test-ChatProfileLine)) "$lineBefore $lineAfter"
# chatuninstall waits for data/watcher.lock, not a fixed 10 s: a stop
# with N runs going costs each run's finish. Another process holds the lock 13 s, as chatqd does.
if (-not $suiteCli) { Write-Host '  skip  chatuninstall waits for the watcher''s lock - the stop is chatq-cli''s, no -Cli <exe> given' -ForegroundColor Yellow }
else {
$cuLock = Start-Job -ArgumentList $script:ChatqLockPath -ScriptBlock { param($p) $f = [System.IO.File]::Open($p, 'OpenOrCreate', 'ReadWrite', 'None'); Start-Sleep -Seconds 13; $f.Dispose() }
$cuT0 = Get-Date
while (-not ((Test-ChatqLockHeld $script:ChatqLockPath)) -and ((Get-Date) - $cuT0).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 100 }
$cuHeld = (Test-ChatqLockHeld $script:ChatqLockPath)
$cuT1 = Get-Date
$cuWaited = (chatuninstall *>&1 | Out-String -Width 300)
$cuSecs = ((Get-Date) - $cuT1).TotalSeconds
$cuStillHeld = (Test-ChatqLockHeld $script:ChatqLockPath)
$null = Wait-Job $cuLock -Timeout 30
Remove-Job $cuLock -Force
Check 'chatuninstall waits for the watcher''s lock past 10 s, and says it stopped once the lock is let go' ($cuHeld -and -not $cuStillHeld -and $cuSecs -ge 11 -and $cuWaited -like '*stopped the watcher*') "held $cuHeld, still held $cuStillHeld, $cuSecs s, $cuWaited"
}
# chatuninstall in one edition takes the line out of the other's console
# profile too, on Windows, backing it up; the sandbox's own $PROFILE above
# names no other (Get-ChatUninstallProfiles)
$edWas = $PROFILE
$edDocs = Join-Path $sb 'docs-editions'
$edWin = Join-Path $edDocs 'WindowsPowerShell\Microsoft.PowerShell_profile.ps1'
$edCore = Join-Path $edDocs 'PowerShell\Microsoft.PowerShell_profile.ps1'
$edLines = [string[]]@('Set-Alias foo bar', ". `"$me`"")
foreach ($f in $edWin, $edCore) {
    $null = New-Item -ItemType Directory -Path (Split-Path $f -Parent) -Force
    [System.IO.File]::WriteAllLines($f, $edLines)
}
$edPre = @(Get-ChatUninstallProfiles)
Set-Variable -Name PROFILE -Value $edWin
try {
    $edList = @(Get-ChatUninstallProfiles)
    $edPf = (chatuninstall -All -ByExtension -Preflight *>&1 | Out-String -Width 300)
    $edPfKept = @(foreach ($f in $edWin, $edCore) { (@(Get-Content -LiteralPath $f) -join '|') -eq ($edLines -join '|') }) -notcontains $false
    $edSaid = (chatuninstall -ByExtension *>&1 | Out-String -Width 300)
}
finally { Set-Variable -Name PROFILE -Value $edWas }
$edAfter = foreach ($f in $edWin, $edCore) { (@(Get-Content -LiteralPath $f) -join '|') }
Check 'chatuninstall on Windows takes the line out of both editions'' console profiles, each backed up, the rest kept; -Preflight touches neither; a $PROFILE outside an edition folder names only itself' (
    -not $script:ChatqIsWindows -or ($edPre.Count -eq 1 -and $edList.Count -eq 2 -and $edList[1] -eq $edCore -and $edPfKept -and
        @($edAfter | Where-Object { $_ -eq 'Set-Alias foo bar' }).Count -eq 2 -and
        (Test-Path -LiteralPath "$edWin.bak") -and (Test-Path -LiteralPath "$edCore.bak") -and $edSaid -like "*$edCore*")) "$($edList -join ', ') / $($edAfter -join ' ; ') / $edSaid"
# the VS Code extension still installed starts the overlay again with its
# next window: chatuninstall says so, unless the extension runs it
# (-ByExtension); a folder VS Code has uninstalled and lists in .obsolete
# until its next start, one it is deleting, and another publisher's do not count
$cuHome = Join-Path $sb 'ext-home-uninstall'
$cuExt = Join-Path $cuHome '.vscode\extensions'
foreach ($n in 'redaechan.chat-session-agent-mk5-1.3.4', 'someone.chat-session-agent-mk5-1.0.0', 'redaechan.chat-session-agent-mk5-1.3.3.0123456789abcdef.vsctmp') { $null = New-Item -ItemType Directory -Path (Join-Path $cuExt $n) -Force }
$script:ChatqExtHomeSeam = $cuHome
try {
    $cu1 = (chatuninstall *>&1 | Out-String -Width 300)
    $cu2 = (chatuninstall -ByExtension *>&1 | Out-String -Width 300)
    [System.IO.File]::WriteAllText((Join-Path $cuExt '.obsolete'), '{"Redaechan.chat-session-agent-mk5-1.3.4":true}')
    $cu3 = (chatuninstall *>&1 | Out-String -Width 300)
    $cuOld = Join-Path $cuHome '.vscode-insiders\extensions\redaechan.charlie-and-the-chat-factory-0.11.19'
    $null = New-Item -ItemType Directory -Path $cuOld -Force
    $cu4 = @(Get-ChatExtensionInstalled)
}
finally { $script:ChatqExtHomeSeam = $null }
Check 'chatuninstall says the VS Code extension still installed starts the overlay again, and the fix; not when the extension runs it, nor for one VS Code has uninstalled, one it is deleting or another publisher''s; the ID before 0.11.20 counts, in Insiders too' (
    $cu1 -like '*the VS Code extension is still installed - its next window starts the overlay again*' -and $cu1 -like '*run Chat Manager: Uninstall everything... instead, or uninstall the extension first*' -and
    $cu1 -like '*redaechan.chat-session-agent-mk5-1.3.4*' -and $cu1 -notlike '*someone.*' -and $cu1 -notlike '*.vsctmp*' -and $cu2 -notlike '*still installed*' -and $cu3 -notlike '*still installed*' -and
    $cu4.Count -eq 1 -and $cu4[0] -eq (Get-Item -LiteralPath $cuOld).FullName) "$cu1 / $cu2 / $cu3 / $($cu4 -join ', ')"
# -Preflight (the extension's, hidden): the refusals and nothing else - the
# profile line, the folder and its data stay, 'preflight ok' said
$pfLines = [string[]]@('Set-Alias foo bar', ". `"$(Join-Path (Join-Path $sb 'tool') $script:ChatLoaderBefore)`"")
[System.IO.File]::WriteAllLines($PROFILE, $pfLines)
$pf = (chatuninstall -All -ByExtension -Preflight *>&1 | Out-String -Width 300)
$pfAfter = @(Get-Content -LiteralPath $PROFILE)
Check 'chatuninstall -All -Preflight says preflight ok and changes nothing - the profile line and the folder stay' (
    $pf -match '(?m)^preflight ok\s*$' -and ($pfAfter -join '|') -eq ($pfLines -join '|') -and (Test-Path -LiteralPath $script:ChatRoot)) "$pf / $($pfAfter -join ' | ')"
[System.IO.File]::WriteAllLines($PROFILE, [string[]]@('Set-Alias foo bar'))
# the loader's name before 0.11.11, beside this copy: an update's stand-in
# there loads this copy, so the line counts as this copy's - the extension
# then runs chatinstall - and chatinstall rewrites it to the new name, once;
# one in another folder is another copy's
[System.IO.File]::WriteAllLines($PROFILE, [string[]]@('Set-Alias foo bar', ". `"$(Join-Path (Join-Path $sb 'tool') $script:ChatLoaderBefore)`""))
$olHere = Test-ChatProfileLine
chatinstall *> $null
$olPl = @(Get-Content -LiteralPath $PROFILE)
[System.IO.File]::WriteAllLines($PROFILE, [string[]]@(". `"$(Join-Path (Join-Path $sb 'elsewhere') $script:ChatLoaderBefore)`""))
$olElse = Test-ChatProfileLine
[System.IO.File]::WriteAllLines($PROFILE, [string[]]@('Set-Alias foo bar'))
Check 'a profile line naming the old loader beside this copy counts as its own, and chatinstall rewrites it to the new name; one elsewhere does not count' (
    $olHere -and -not $olElse -and $olPl.Count -eq 2 -and $olPl[0] -eq 'Set-Alias foo bar' -and $olPl[1] -eq ". `"$me`"") "$olHere $olElse / $($olPl -join ' | ')"
# the profile keeps its encoding, BOM, line ends and every other line, byte
# for byte; the line is added once, after a line with no end of its own
$peBad = @()
foreach ($peEnc in [System.Text.UTF8Encoding]::new($false), [System.Text.UTF8Encoding]::new($true), [System.Text.Encoding]::Unicode) {
    $peText = "# $([char]0xD55C)$([char]0xAE00) note`nSet-Alias foo bar"
    $peWas = [byte[]]($peEnc.GetPreamble() + $peEnc.GetBytes($peText))
    [System.IO.File]::WriteAllBytes($PROFILE, $peWas)
    chatinstall -NoRestart *> $null
    chatinstall -NoRestart *> $null
    $peIs = [System.IO.File]::ReadAllBytes($PROFILE)
    $peHead = $peIs.Length -gt $peWas.Length -and -not @(0..($peWas.Length - 1) | Where-Object { $peIs[$_] -ne $peWas[$_] }).Count
    $peLines = @($peEnc.GetString($peIs) -split "`n" | Where-Object { $_ -match $script:ChatProfilePattern })
    if (-not $peHead -or $peLines.Count -ne 1 -or $peEnc.GetString($peIs).Contains("`r")) { $peBad += "$($peEnc.WebName) $($peEnc.GetPreamble().Length): $peHead $($peLines.Count)" }
}
[System.IO.File]::WriteAllLines($PROFILE, [string[]]@('Set-Alias foo bar'))
Check 'chatinstall keeps the profile''s encoding, BOM, line ends and other lines, and adds its line once' (-not $peBad) ($peBad -join '; ')
# the default tool folder (Get-ChatDefaultRoot): the new name, unless it is
# not there and the one from before 0.11.11 holds the tool
$drHome = Join-Path $sb 'home-default'
$drNew = Join-Path (Join-Path $drHome 'Tools') 'Chat-Session-Agent-Mk5'
$drOld = Join-Path (Join-Path $drHome 'Tools') $script:ChatFolderBefore
$dr1 = Get-ChatDefaultRoot $drHome
$null = New-Item -ItemType Directory -Path $drOld -Force
$dr2 = Get-ChatDefaultRoot $drHome
$null = New-Item -ItemType Directory -Path (Join-Path $drOld 'data') -Force
$dr3 = Get-ChatDefaultRoot $drHome
$null = New-Item -ItemType Directory -Path $drNew -Force
$dr4 = Get-ChatDefaultRoot $drHome
Check 'the default tool folder: ~/Tools/Chat-Session-Agent-Mk5, or the one from before 0.11.11 while it holds data/ and the new one is not there' (
    $dr1 -eq $drNew -and $dr2 -eq $drNew -and $dr3 -eq $drOld -and $dr4 -eq $drNew) "$dr1 | $dr2 | $dr3 | $dr4"
# StrictMode again, the way a real shell loads it: not as the watcher, with no
# queue at all yet, and a stop on the first error
$sb2 = Join-Path $sb 'strict2'
$null = New-Item -ItemType Directory -Path $sb2 -Force
Copy-Item -LiteralPath (Join-Path $root 'Chat-Session-Agent-Mk5.ps1') -Destination $sb2
Copy-Item -LiteralPath (Join-Path $root 'src') -Destination $sb2 -Recurse
Copy-SuiteBin $sb2
# the overlay starts with a shell by default now: off here, or this probe
# would put a real panel on the screen - the shell-start path still runs
$null = New-Item -ItemType Directory -Path (Join-Path $sb2 'data') -Force
[System.IO.File]::WriteAllText((Join-Path $sb2 'data\config.json'), '{"overlay":{"autoStart":false}}', $utf8)
$probe2 = "Remove-Item env:CHATQ_WATCHER, env:CHATQ_ALLPARTS -EA SilentlyContinue; Set-StrictMode -Version Latest; `$ErrorActionPreference = 'Stop'; try { . '$(Join-Path $sb2 'Chat-Session-Agent-Mk5.ps1')'; Set-Location -LiteralPath '$projA'; chatfind Doomed *> `$null; chatindex *> `$null; `$r = & `$script:ChatTitleCompleter 'chatrm' 'Target' 'Pars' `$null @{}; chatqlist *> `$null; chat *> `$null; cyberdeck -Print *> `$null; 'ok' } catch { 'threw: ' + `$_.Exception.Message + ' ' + `$_.InvocationInfo.PositionMessage }"
$strict2 = (& $exe -NoProfile -NonInteractive -Command $probe2 | Select-Object -Last 1)
Check 'loads and runs under StrictMode as a normal shell does' ($strict2 -eq 'ok') $strict2
# the script copied without its src/: it names what is missing and defines
# nothing, rather than half the commands failing later
$sb3 = Join-Path $sb 'nosrc'
$null = New-Item -ItemType Directory -Path $sb3 -Force
Copy-Item -LiteralPath (Join-Path $root 'Chat-Session-Agent-Mk5.ps1') -Destination $sb3
$probe3 = "Remove-Item env:CHATQ_WATCHER -EA SilentlyContinue; Set-StrictMode -Version Latest; . '$(Join-Path $sb3 'Chat-Session-Agent-Mk5.ps1')'; 'defined: ' + [bool](Get-Command chatq -EA SilentlyContinue)"
$nosrc = @(& $exe -NoProfile -NonInteractive -Command $probe3 *>&1 | ForEach-Object { "$_" })
Check 'without src/ it names the missing parts and defines no command' (($nosrc -join ' ') -like '*missing from*shell.ps1*discoverability.ps1*thin.ps1*' -and $nosrc[-1] -eq 'defined: False') ($nosrc -join ' | ')

# The parts and what each defines, for the checks below.
$gtRoot = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'Chat-Session-Agent-Mk5.ps1'), [ref]$null, [ref]$null)
$gtParts = @($gtRoot.Find({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -eq '$chatParts' }, $true).Right.FindAll(
        { param($n) $n -is [System.Management.Automation.Language.StringConstantExpressionAst] }, $true) | ForEach-Object { $_.Value })
$gtAst = @{ '(root)' = $gtRoot }
$gtDefs = @{}
foreach ($p in $gtParts) {
    $gtAst[$p] = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root "src\$p.ps1"), [ref]$null, [ref]$null)
    foreach ($f in $gtAst[$p].FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) { $gtDefs[$f.Name] = $p }
}
# The loader, loaded in a process of its own. The names an older copy's launch
# calls - an overlay or a watcher restarting itself onto these scripts, a
# terminal opened before them - exist only with that launch's variable.
$gtNames = 'Start-ChatOverlayHost', 'Start-ChatOverlayProcess', 'Watch-ChatOverlayRustStart', 'Start-ChatOverlayHeadlessHost', 'Start-ChatOverlayMacHost', 'Invoke-ChatqWatchLoop', 'cyberdeck', 'chatconsole'
$gtTool = Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1'
$gtLoad = {
    param([string]$Set)
    Invoke-Sta 'gate-load' @"
Remove-Item env:CHATQ_OVERLAY, env:CHATQ_WATCHER, env:CHATQ_ALLPARTS -EA SilentlyContinue
$Set
. '$gtTool'
((@('$($gtNames -join "','")') | ForEach-Object { [int][bool](Get-Command `$_ -EA SilentlyContinue) }) -join '') + '|' + [bool](Get-Command charlie -CommandType Alias -EA SilentlyContinue)
"@
}
$gtPlain = & $gtLoad ''
$gtOverlay = & $gtLoad "`$env:CHATQ_OVERLAY = '1'"
$gtWatcher = & $gtLoad "`$env:CHATQ_WATCHER = '1'"
Check 'a shell''s load: cyberdeck, chatconsole and charlie; the old launches'' names only with their variable - the overlay''s five with CHATQ_OVERLAY, the watcher''s with CHATQ_WATCHER' (
    $gtPlain -eq '00000011|True' -and $gtOverlay -eq '11111011|True' -and $gtWatcher -eq '00000111|True') "$gtPlain $gtOverlay $gtWatcher"
# gate-old: each name an older copy calls starts the overlay the way this copy
# does - `cyberdeck`, stubbed here after the load, so nothing is started. Its
# -Open console arrives as -Console, anything else it passes is ignored, the
# variables are gone before the start, and why it could not is thrown.
$gtOld = Invoke-Sta 'gate-old' @"
Remove-Item env:CHATQ_OVERLAY, env:CHATQ_WATCHER, env:CHATQ_ALLPARTS -EA SilentlyContinue
`$env:CHATQ_OVERLAY = '1'
`$env:CHATQ_ALLPARTS = '1'
. '$gtTool'
`$global:GtOld = @()
`$global:GtFail = `$false
function Invoke-ChatCli { param([string]`$Command, `$Bound)
    `$global:GtOld += "`${Command}:`$([bool]`$Bound.Console):`$(@(`$Bound.Keys).Count):[`$env:CHATQ_OVERLAY`$env:CHATQ_ALLPARTS]"
    if (`$global:GtFail) { Write-Host '  cannot start the overlay: no room'; `$global:LASTEXITCODE = 1 } else { `$global:LASTEXITCODE = 0 } }
Start-ChatOverlayHost -Open console
Start-ChatOverlayProcess -Open console -UiExe 'C:\x\chatq-overlay.exe'
Watch-ChatOverlayRustStart 4242 -UiExe 'C:\x.exe'
Start-ChatOverlayHeadlessHost
`$global:GtFail = `$true
try { Start-ChatOverlayHost; `$global:GtOld += 'no throw' } catch { `$global:GtOld += "threw:`$(`$_.Exception.Message)" }
`$global:GtOld -join ','
"@
Check 'an older copy''s launch of the overlay: cyberdeck asked, -Open console as -Console, other arguments ignored, the variables cleared, why it could not thrown' (
    $gtOld -ceq 'cyberdeck:True:1:[],cyberdeck:True:1:[],cyberdeck:False:0:[],cyberdeck:False:0:[],cyberdeck:False:0:[],threw:cannot start the overlay: no room') "$gtOld"
# The chain an older Mac's JXA overlay takes as it restarts onto this copy:
# its launch text sets CHATQ_OVERLAY and CHATQ_ALLPARTS, loads the loader and
# calls its host by name
$gtJxa = Invoke-Sta 'gate-jxa' @"
`$env:CHATQ_OVERLAY = '1'
`$env:CHATQ_ALLPARTS = '1'
. '$gtTool'
`$global:GtJxa = @()
function Invoke-ChatCli { param([string]`$Command, `$Bound) `$global:GtJxa += `$Command; `$global:LASTEXITCODE = 0 }
Start-ChatOverlayMacHost
(`$global:GtJxa -join ',') + "|[`$env:CHATQ_OVERLAY`$env:CHATQ_ALLPARTS]"
"@
Check 'the JXA overlay''s restart onto this copy - CHATQ_OVERLAY and CHATQ_ALLPARTS, its host''s name - starts the overlay, both cleared' (
    $gtJxa -ceq 'cyberdeck|[]') "$gtJxa"

# chat's cheat sheet is chatq-cli's (`chat`)
if (-not $suiteCli) { Write-Host '  skip  chat''s cheat sheet lines - no -Cli <exe> given' -ForegroundColor Yellow }
Check 'chatdoctor is on the cheat sheet, has help, and the lazy shell has a stand-in for it' (
    (-not $suiteCli -or (chat *>&1 | Out-String) -like '*chatdoctor*') -and (Get-Help chatdoctor).Synopsis -like 'Check the install*' -and 'chatdoctor' -in $script:ChatShellCommands) ''
Check 'chatdigest is on the cheat sheet, has help, completes -Provider and -AllProjects, and the lazy shell has a stand-in for it' (
    (-not $suiteCli -or (chat *>&1 | Out-String -Width 300).Contains('chatdigest [-Since 12h]')) -and (Get-Help chatdigest).Synopsis -like 'What each chat did*' -and
    (@(& $dgTab 'chatdigest -Provider co') -join ',') -eq 'copilot,codex,copilotcli' -and (@(& $dgTab 'chatdigest -All') -join ',') -eq '-AllProjects' -and
    'chatdigest' -in $script:ChatShellCommands) ''
Check 'chatprompts is on the cheat sheet, has help, and a lazy shell stands in for it' (
    (-not $suiteCli -or (chat *>&1 | Out-String -Width 300).Contains('chatprompts [-Save n t]')) -and (Get-Help chatprompts).Synopsis -like 'Saved prompts*' -and
    'chatprompts' -in $script:ChatShellCommands -and (Get-Help chatq -Parameter Use)) ''
# the saved prompts' names are chatq-cli's (`complete prompts`)
if (-not $suiteCli) { Write-Host '  skip  Tab''s -Use and -Remove names - no -Cli <exe> given' -ForegroundColor Yellow }
else {
$spPath = Join-Path $script:ChatqData 'prompts.json'
$spWas = Read-TestFile $spPath
foreach ($n in 'alpha-one', 'alpha-two', 'beta') { $null = chatprompts -Save $n 'x' *>&1 }
Check 'Tab completes -Use and -Remove names' (
    (@(& $dgTab 'chatq x -Use alpha') -join ',') -eq 'alpha-one,alpha-two' -and (@(& $dgTab 'chatprompts -Remove be') -join ',') -eq 'beta') ((& $dgTab 'chatq x -Use alpha') -join ',')
Restore-TestFile $spPath $spWas
}

# The frozen oracle (tests/vectors/oracle/console.ps1): the WPF console's pure
# functions as v1.5.7 shipped them, which tests/m9/console-loopback.ps1 takes by
# AST. No part loads it, and the loopback calls no "-Chat" function that is in
# neither a part, the oracle nor its own file.
$orDefs = @{}
foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $root 'tests\vectors\oracle') -Filter '*.ps1')) {
    $a = [System.Management.Automation.Language.Parser]::ParseFile($f.FullName, [ref]$null, [ref]$null)
    foreach ($d in $a.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) { $orDefs[$d.Name] = $f.Name }
}
$orClash = @($orDefs.Keys | Where-Object { $gtDefs.ContainsKey($_) } | Sort-Object)
$orMiss = @(@(foreach ($g in 'tests\m9\console-loopback.ps1') {
        $a = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root $g), [ref]$null, [ref]$null)
        $own = @{}
        foreach ($d in $a.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) { $own[$d.Name] = 1 }
        foreach ($c in $a.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true)) {
            $n = $c.GetCommandName()
            if ($n -and $n -match '^[A-Za-z]+-Chat' -and -not $orDefs.ContainsKey($n) -and -not $gtDefs.ContainsKey($n) -and -not $own.ContainsKey($n)) { "$g>$n" }
        }
    }) | Sort-Object -Unique)
Check 'the frozen oracle defines what the loopback calls, and no part defines one again' (
    $orDefs.Count -ge 20 -and $orClash.Count -eq 0 -and $orMiss.Count -eq 0 -and
    (@(Get-ChildItem -LiteralPath (Join-Path $root 'tests\vectors\oracle') -Filter '*.ps1').Count) -eq 1) "defined $($orDefs.Count); in a part too [$($orClash -join ',')]; called, defined nowhere [$($orMiss -join ',')]"
