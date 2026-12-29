# tests/sections/help.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# Help, cheat sheets and aliases of the commands, and the little else the
# engine's old sections held that is still PowerShell's.
Section 'help and cheat sheets'
function Get-CheatSheet { (@(Write-ChatqCheatSheet 6>&1 | ForEach-Object { "$_" }) -join "`n") }
Check 'the cheat sheet names it' (@((Get-CheatSheet) -split "`n" | Where-Object { $_ -like '*-AutoContinue ask|on|off*' }).Count -eq 1)
$sheet = Get-CheatSheet
$help = (Get-Help chatq -Parameter AutoContinue | Out-String)
Check 'the cheat sheet has it, and so does chatq''s help' ($sheet -like '*chatq `[<title>`] -AutoContinue ask|on|off|never*' -and $help -like '*on*always*never*default*') $sheet
$evHelp = Get-Help chatq -Parameter Every
$evSheet = (Write-ChatqCheatSheet 6>&1 | Out-String -Width 400)
$evChat = if ($suiteCli) { (chat 6>&1 | Out-String -Width 400) }
if (-not $suiteCli) { Write-Host '  skip  watcher: chat''s cheat sheet is chatq-cli''s - no -Cli <exe> given' -ForegroundColor Yellow }
Check 'chatq has -Every in its help, an example, and both cheat sheets' (
    $evHelp -and ($evHelp.description.Text -join ' ') -like '*weekdays*' -and ((Get-Help chatq -Examples) | Out-String) -like "*-Every 'weekdays 09:00'*" -and
    $evSheet -match '-Every 2h\|daily 09:00' -and (-not $suiteCli -or $evChat -match '-Every 2h\|daily 09:00')) $evSheet
$wlCheat = Get-CheatSheet
Check 'the cheat sheet names -Worktree and chatqrm -Worktrees' ($wlCheat.Contains('chatq -New <folder> -Worktree [-Prompt s]') -and $wlCheat.Contains('chatqrm -Worktrees')) $wlCheat
Check 'chatnotify''s help has -Qr (a parameter, an example, the paragraph)' ((Get-Help chatnotify -Examples | Out-String) -like '*chatnotify -Pair -Qr*' -and
    (Get-Help chatnotify -Parameter Qr).name -eq 'Qr' -and (Get-Help chatnotify -Full | Out-String) -like '*Pair -Qr (or -Qr alone) pairs by the phone''s camera*') ''
# pasted bare, PowerShell takes its & before chatnotify runs: Enter quotes it
$bareUrl = 'https://joinjoaomgcd.appspot.com/_ah/api/messaging/v1/sendPush?apikey=dead&deviceId=abc'
$q1 = Get-ChatQuotedUrlLine "chatnotify $bareUrl"
$q2 = Get-ChatQuotedUrlLine "chatnotify '$bareUrl'"
$q3 = Get-ChatQuotedUrlLine "chatfind $bareUrl"
$q4 = Get-ChatQuotedUrlLine "chatqnotify -ApiKey $bareUrl -Test"
Check 'Enter quotes a bare Join URL on chatnotify lines only' ($q1 -eq "chatnotify '$bareUrl'" -and $q2 -eq "chatnotify '$bareUrl'" -and $q3 -eq "chatfind $bareUrl" -and $q4 -eq "chatqnotify -ApiKey '$bareUrl' -Test") "$q1 | $q2 | $q3 | $q4"
# chatqnotify is the old name, and a profile or a habit may still type it
$oldCmd = Get-Command chatqnotify -EA SilentlyContinue
Check 'Get-Command chatqnotify is the alias of chatnotify' ($oldCmd -and $oldCmd.CommandType -eq 'Alias' -and $oldCmd.ResolvedCommand.Name -eq 'chatnotify') "$($oldCmd.CommandType) $($oldCmd.Definition)"
$oldHelp = Get-Help chatqnotify -EA SilentlyContinue
Check 'Get-Help chatqnotify finds the help of chatnotify' ($oldHelp -and $oldHelp.Name -eq 'chatnotify' -and "$($oldHelp.Synopsis)" -like 'Phone alerts through Join*') "$($oldHelp.Name) $($oldHelp.Synopsis)"
Check 'Tab offers no chat''s title as a new chat''s name, and still does without -New' (
    -not @(& $script:ChatTitleCompleter 'chatq' 'Target' 'Deadline' $null @{ New = '.' }).Count -and
    (-not $suiteCli -or @(& $script:ChatTitleCompleter 'chatq' 'Target' 'Deadline' $null @{}).Count))
# a profile with StrictMode on: dot-source there, then only what a user types
$exe = (Get-Process -Id $PID).Path
$probe = "Set-StrictMode -Version Latest; `$ErrorActionPreference = 'Stop'; try { . '$(Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')'; Set-Location -LiteralPath '$projA'; chatq plugin -WhatIf *> `$null; chatqlist *> `$null; chatqlog 1 *> `$null; `$r = & `$script:ChatTitleCompleter 'chatq' 'Target' 'Pars' `$null @{}; 'ok' } catch { 'threw: ' + `$_.Exception.Message }"
$strict = (& $exe -NoProfile -NonInteractive -Command $probe | Select-Object -Last 1)
Check 'works from a StrictMode Latest session' ($strict -eq 'ok') $strict
# chatuninstall with the question hook's plugin, and then the token saver's, in
# place (uninstall-prepare, chatq-cli's): the plugin as its two manifests
if (-not $suiteCli) { Write-Host '  skip  chatuninstall -All -Preflight with the hook or the saver on - no -Cli <exe> given' -ForegroundColor Yellow }
else {
    $hpCfgWas = Read-TestFile $script:ChatqConfigPath
    $hpPlug = Join-Path $script:ChatqData 'claude-plugin'
    $hpSaver = Join-Path (Join-Path $script:ChatqData 'setup') 'choices.json'
    $hpSaverWas = Read-TestFile $hpSaver
    $hpClaudeWas = $env:CHATQ_CLAUDE
    try {
        foreach ($f in '.claude-plugin\marketplace.json', 'chatq-ask\.claude-plugin\plugin.json') {
            $p = Join-Path $hpPlug $f
            $null = New-Item -ItemType Directory -Path (Split-Path $p -Parent) -Force
            [System.IO.File]::WriteAllText($p, '{}', $utf8)
        }
        [System.IO.File]::WriteAllText($script:ChatqConfigPath, '{"ask":{"on":true}}', $utf8)
        $hpAsk = (chatuninstall -All -Force -ByExtension -Preflight *>&1 | Out-String -Width 300)
        $env:CHATQ_CLAUDE = Join-Path $sb 'no-such-claude.exe'
        $hpNo = (chatuninstall -All -Force -ByExtension -Preflight *>&1 | Out-String -Width 300)
        $env:CHATQ_CLAUDE = $hpClaudeWas
        Check 'chatuninstall -All -Preflight with the hook on: preflight ok, the plugin''s files kept; with no claude it refuses, as -All would' (
            $hpAsk -match '(?m)^preflight ok\s*$' -and $hpAsk -notlike '*removed the question hook*' -and (Test-Path -LiteralPath $hpPlug) -and
            $hpNo -like '*the question hook could not be removed (claude is not on PATH)*' -and $hpNo -notmatch 'preflight ok') "$hpAsk / $hpNo"
        [System.IO.File]::WriteAllText($script:ChatqConfigPath, '{"ask":{"on":false}}', $utf8)
        $null = New-Item -ItemType Directory -Path (Split-Path $hpSaver -Parent) -Force
        [System.IO.File]::WriteAllText($hpSaver, '{"format":1,"tokenSaver":"deny"}', $utf8)
        $svPlain = (chatuninstall -Force -ByExtension -Preflight *>&1 | Out-String -Width 300)
        $svAll = (chatuninstall -All -Force -ByExtension -Preflight *>&1 | Out-String -Width 300)
        $env:CHATQ_CLAUDE = Join-Path $sb 'no-such-claude.exe'
        $svNo = (chatuninstall -All -Force -ByExtension -Preflight *>&1 | Out-String -Width 300)
        Check 'chatuninstall with the saver on: the plain one says the saver stays, -All -Preflight removes nothing, and with no claude it names the plugin and Token saver Off in Settings' (
            $svPlain -like '*the token saver stays - turn it Off in Settings > Setup view to remove it*' -and $svPlain -match '(?m)^preflight ok\s*$' -and
            $svAll -match '(?m)^preflight ok\s*$' -and $svAll -notlike '*the token saver stays*' -and (Test-Path -LiteralPath $hpPlug) -and
            $svNo -like '*the Claude Code plugin chatq-ask could not be removed (claude is not on PATH)*Token saver Off in Settings > Setup view*' -and $svNo -notmatch 'preflight ok') "$svPlain / $svAll / $svNo"
    }
    finally {
        $env:CHATQ_CLAUDE = $hpClaudeWas
        Restore-TestFile $script:ChatqConfigPath $hpCfgWas
        Restore-TestFile $hpSaver $hpSaverWas
        Remove-Item -LiteralPath $hpPlug -Recurse -Force -EA SilentlyContinue
    }
}
