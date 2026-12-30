# tests/sections/usage.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'usage commands'
if (-not $suiteCli) { Write-Host '  skip  usage: chat''s cheat sheet is chatq-cli''s - no -Cli <exe> given' -ForegroundColor Yellow }
Check 'chatq -Reserve is in the cheat sheet' ((@(Write-ChatqCheatSheet 6>&1 | ForEach-Object { "$_" }) -join "`n") -like '*chatq -Reserve 5h=20,week=15|off*') ''
Check 'chatq -Checkpoint is in the cheat sheet and in the chat one' (
    (@(Write-ChatqCheatSheet 6>&1 | ForEach-Object { "$_" }) -join "`n") -like '*chatq -Checkpoint 90|off*' -and (-not $suiteCli -or (@(chat 6>&1 | ForEach-Object { "$_" }) -join "`n") -like '*chatq -Checkpoint 90|off  near the usage limit*')) ''

# -WhenSpare [<minutes>]: the minutes from the line as typed, and the title without them
$spW = { param($t, $l, $off = 0) $x = Resolve-ChatqWhenSpare $t $l $off; "$($x.Minutes)|$(@($x.Target) -join ',')|$($x.Error)|$($x.Note)" }
Check 'chatq -WhenSpare: no number is 30, the title as it came' ((& $spW @('card redesign') 'chatq "card redesign" -Prompt x -WhenSpare') -eq '30|card redesign||') (& $spW @('card redesign') 'chatq "card redesign" -Prompt x -WhenSpare')
Check 'chatq -WhenSpare 45: the number after the switch is the minutes, last, first or in the middle of the title, and a title of one number is kept apart' (
    (& $spW @('card redesign', '45') 'chatq "card redesign" -WhenSpare 45 -Prompt x') -eq '45|card redesign||' -and
    (& $spW @('45', 'card redesign') 'chatq -WhenSpare 45 "card redesign"') -eq '45|card redesign||' -and
    (& $spW @('card', '45', 'redesign') 'chatq card -WhenSpare 45 redesign') -eq '45|card,redesign||' -and
    (& $spW @('45') 'chatq -WhenSpare 45 -Prompt x') -eq '45|||') (
    "$(& $spW @('card', '45', 'redesign') 'chatq card -WhenSpare 45 redesign') / $(& $spW @('45') 'chatq -WhenSpare 45 -Prompt x')")
Check 'chatq -WhenSpare: a number that is not right after the switch stays a word of the title, as does an earlier one' (
    (& $spW @('card redesign', '45') 'chatq "card redesign" 45 -WhenSpare') -eq '30|card redesign,45||' -and
    (& $spW @('card', '45', 'redesign', '45') 'chatq card 45 redesign -WhenSpare 45') -eq '45|card,45,redesign||' -and
    (& $spW @('card', '45') 'chatq card -Prompt 45 -WhenSpare 45') -eq '45|card||' -and
    (& $spW @('card redesign') '') -like '30|card redesign||*') (& $spW @('card', '45', 'redesign', '45') 'chatq card 45 redesign -WhenSpare 45')
Check 'chatq -WhenSpare: a shortened switch name reads its minutes too' (
    (& $spW @('card', '45') 'chatq card -WhenS 45 -Prompt x') -eq '45|card||' -and (& $spW @('card', '45') 'chatq card -whens 45') -eq '45|card||' -and
    (& $spW @('card', '45') 'chatq card -Wh 45') -like '30|card,45||*') (& $spW @('card', '45') 'chatq card -WhenS 45 -Prompt x')
Check 'chatq -WhenSpare: a number whose place in the title cannot be told is refused - never left in it - unless it is the last word' (
    (& $spW @('a b', '45') 'chatq $t -WhenSpare 45') -eq '45|a b||' -and
    (& $spW @('a', '45', 'more') 'chatq $t -WhenSpare 45 more') -like '45|a,45,more|*which word of the title*' -and
    (& $spW @('a', '45', 'more') 'chatq @a -WhenSpare 45 more') -like '45|a,45,more|*which word of the title*') (& $spW @('a', '45', 'more') 'chatq $t -WhenSpare 45 more')
Check 'chatq -WhenSpare: from a splat or a wrapper, with no -WhenSpare on the line, it is 30 and the note says so' (
    (& $spW @('card', '45') 'chatq card @opts') -like '30|card,45||-WhenSpare gave no minutes to read from this call - 30 used' -and
    (& $spW @('card') '& $wrapped @args') -like '30|card||*30 used') (& $spW @('card', '45') 'chatq card @opts')
Check 'chatq -WhenSpare: with two commands on the line it reads the one the shell says runs, and refuses without the place' (
    (& $spW @('b', '5') 'chatq a -WhenSpare 45; chatq b -WhenSpare 5' 24) -eq '5|b||' -and (& $spW @('a', '45') 'chatq a -WhenSpare 45; chatq b -WhenSpare 5' 1) -eq '45|a||' -and
    (& $spW @('b', '5') 'chatq a -WhenSpare 45; chatq b -WhenSpare 5') -like '30|b,5|*more than one command*') (& $spW @('b', '5') 'chatq a -WhenSpare 45; chatq b -WhenSpare 5' 24)
Check 'chatq -WhenSpare: 5 to 120 only, with the reason' (
    (& $spW @('a', '4') 'chatq a -WhenSpare 4') -like '4|a|-WhenSpare takes 5 to 120 minutes*' -and (& $spW @('a', '121') 'chatq a -WhenSpare 121') -like '121|a|-WhenSpare takes*' -and
    (& $spW @('a', '5') 'chatq a -WhenSpare 5') -eq '5|a||' -and (& $spW @('a', '120') 'chatq a -WhenSpare 120') -eq '120|a||') ''

if (-not $suiteCli) { Write-Host '  skip  chatq -WhenSpare as typed: what is queued - no -Cli <exe> given' -ForegroundColor Yellow }
else {
# chatq ... -WhenSpare as typed: the minutes on the job, the lines said, Codex and an open job refused
$spPass = & { chatq 'card redesign' -Prompt 'in the spare quota' -WhenSpare 45 *>&1 | ForEach-Object { "$_" } | Out-String -Width 300 }
$spMade = @(Get-ChatqJobs | Where-Object { (Read-ChatqPrompt $_) -eq 'in the spare quota' })[0]
$spDefault = & { chatq 'card redesign' -Prompt 'in the spare default' -WhenSpare *> $null }
$spMadeDef = @(Get-ChatqJobs | Where-Object { (Read-ChatqPrompt $_) -eq 'in the spare default' })[0]
Check 'chatq -WhenSpare 45 queues the job with whenSpare 45 and says when it runs' (
    $spMade -and $spMade.whenSpare -eq 45 -and $spPass -like '*runs only in the last 45 min of the 5h window, while it has quota left*') "$($spMade.whenSpare) | $spPass"
Check 'chatq -WhenSpare alone is 30 minutes, and the title keeps its words' ($spMadeDef -and $spMadeDef.whenSpare -eq 30 -and $spMadeDef.cwd -eq $projA) "$($spMadeDef.whenSpare) $($spMadeDef.cwd)"
# a shortened switch, a number in the middle of the title, and a splat (which has no line to read)
$null = & { chatq 'card redesign' -Prompt 'in the spare short' -WhenS 50 *> $null }
$spMadeShort = @(Get-ChatqJobs | Where-Object { (Read-ChatqPrompt $_) -eq 'in the spare short' })[0]
$null = & { chatq card -WhenSpare 55 redesign -Prompt 'in the spare mid' *> $null }
$spMadeMid = @(Get-ChatqJobs | Where-Object { (Read-ChatqPrompt $_) -eq 'in the spare mid' })[0]
$spOpts = @{ Prompt = 'in the spare splat'; WhenSpare = $true }
$spSplat = & { chatq 'card redesign' @spOpts *>&1 | ForEach-Object { "$_" } | Out-String -Width 300 }
$spMadeSplat = @(Get-ChatqJobs | Where-Object { (Read-ChatqPrompt $_) -eq 'in the spare splat' })[0]
Check 'chatq -WhenS 50 and a number in the middle of the title: the minutes on the job, the chat found by the words that are left' (
    $spMadeShort -and $spMadeShort.whenSpare -eq 50 -and $spMadeMid -and $spMadeMid.whenSpare -eq 55 -and $spMadeMid.cwd -eq $projA) "$($spMadeShort.whenSpare) / $($spMadeMid.whenSpare) $($spMadeMid.cwd)"
Check 'chatq @splat -WhenSpare: 30 minutes, and it says no minutes were read' (
    $spMadeSplat -and $spMadeSplat.whenSpare -eq 30 -and $spSplat -like '*gave no minutes to read from this call - 30 used*') "$($spMadeSplat.whenSpare) | $spSplat"
$spCount = @(Get-ChatqJobs).Count
$spBad = & { chatq 'card redesign' -Prompt 'in the spare bad' -WhenSpare 4 *>&1 | ForEach-Object { "$_" } | Out-String -Width 300 }
$spCodex = & { chatq 'Codex gitignore thread' -Prompt 'in the spare codex' -WhenSpare 30 *>&1 | ForEach-Object { "$_" } | Out-String -Width 300 }
$spOpen = & { chatq $spMade.seq -WhenSpare *>&1 | ForEach-Object { "$_" } | Out-String -Width 300 }
Check 'chatq -WhenSpare outside 5 to 120, for a Codex chat, or beside a job number queues nothing and says why' (
    @(Get-ChatqJobs).Count -eq $spCount -and $spBad -like '*5 to 120 minutes*nothing queued*' -and $spCodex -like '*-WhenSpare is for a Claude chat*nothing queued*' -and
    $spOpen -like '*only opens one; nothing changed*') "$spBad | $spCodex | $spOpen"
foreach ($spX in @($spMade, $spMadeDef, $spMadeShort, $spMadeMid, $spMadeSplat)) { if ($spX) { Remove-Item -LiteralPath (Get-ChatqJobPath $spX), (Get-ChatqPromptPath $spX) -Force -EA SilentlyContinue } }
}
Check 'chatq -WhenSpare is in the cheat sheet' ((@(Write-ChatqCheatSheet 6>&1 | ForEach-Object { "$_" }) -join "`n").Contains('-WhenSpare [30]')) ''

# what chatusage, chatcache and chatchanges print is
# native/overlay/cli/tests/usage.rs's
Check 'chatcache is on the cheat sheet, has help, and the lazy shell has a stand-in for it' (
    (-not $suiteCli -or (chat *>&1 | Out-String -Width 300).Contains('chatcache [-AllProjects]')) -and (Get-Help chatcache).Synopsis -like 'Which chats*prompt cache*' -and 'chatcache' -in $script:ChatShellCommands) ''

Section 'chatchanges'
$tcProj = Join-Path $work 'projTc'
$null = New-Item -ItemType Directory -Path $tcProj -Force
$tcPath = New-FakeChat $tcProj '18181818-1818-4181-8181-181818181818' 'Changes ledger' 3 @('add the parser')
$tcWas = $PWD.Path
try {
    Set-Location -LiteralPath $tcProj
    # the completer reads the index
    if ($suiteCli) { chatindex *> $null }
    $tcTabOut = @((TabExpansion2 -inputScript 'chatchanges Chang' -cursorColumn 17).CompletionMatches | ForEach-Object CompletionText)
}
finally { Set-Location -LiteralPath $tcWas }
Check 'chatchanges is on the cheat sheet, has help, completes a title, and the lazy shell has a stand-in for it' (
    (-not $suiteCli -or (chat *>&1 | Out-String -Width 300).Contains('chatchanges ["title"]')) -and (Get-Help chatchanges).Synopsis -like 'The files each turn*' -and
    (-not $suiteCli -or ($tcTabOut -join ',') -like "*Changes ledger*") -and 'chatchanges' -in $script:ChatShellCommands) ($tcTabOut -join ',')
Remove-Item -LiteralPath $tcPath -Force -EA SilentlyContinue
