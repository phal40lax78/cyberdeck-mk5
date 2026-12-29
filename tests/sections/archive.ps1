# tests/sections/archive.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'archive: switches, Tab and uninstall'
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
    $arHas -eq $arWant -and $rmHas -eq $arWant -and (-not $suiteCli -or ($rmArchN -eq 3 -and $rmArch -notlike '*threw*')) -and
    (Test-Path -LiteralPath $pArch) -and -not (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$idArch"))) "$arHas / $rmHas / $rmArch"
# what knows the command list knows chatarchive: Tab for its titles and
# -Provider, Enter's fill-in of a title typed in part, the cheat sheet, help
$arTab = { param($s) @((TabExpansion2 -inputScript $s -cursorColumn $s.Length).CompletionMatches | ForEach-Object CompletionText) }
$arTitles = & $arTab 'chatarchive Archive me'
$arProv = & $arTab 'chatarchive -Provider co'
$arSheet = if ($suiteCli) { (chat *>&1 | Out-String -Width 300) }
Check 'chatarchive: Tab fills its titles and -Provider, Enter fills a title typed in part, the cheat sheet and Get-Help name it' (
    # the titles and the fill-in are chatq-cli's: only with -Cli
    (-not $suiteCli -or ($arTitles -contains "'Archive me please'" -and (Test-ChatPartialTarget 'chatarchive Archive me'))) -and
    ($arProv -join ',') -eq 'copilot,codex,copilotcli' -and -not (Test-ChatPartialTarget "chatarchive 'Archive me please'") -and
    (-not $suiteCli -or ($arSheet -like '*chatarchive ...*chatrestore brings it back*' -and $arSheet -notlike '*-Archive*')) -and
    (Get-Help chatarchive).Synopsis -like '*chatrestore brings*') "$($arTitles -join ',') / $($arProv -join ',')"
if (-not $suiteCli) { Write-Host '  skip  chatuninstall -All with an archived chat - no -Cli <exe> given' -ForegroundColor Yellow }
else {
$man = Join-Path $script:ChatArchiveDir "claude\$idArch\manifest.json"
chatarchive 'Archive me please' -Force -NoWait *> $null
chatuninstall -All *> $null
Check 'chatuninstall -All will not take the only copy of an archived chat' ((Test-Path -LiteralPath $man) -and (Test-Path -LiteralPath (Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')))
chatrestore 'Archive me please' *> $null
}
