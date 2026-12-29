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

# chatusage: what the command prints, from fake transcripts - a
# repeated message, a subagent's file, two days, two projects, a file and a
# record from before the window
$cuHome = Join-Path $sb 'usage-claude'
$cuRoot = Join-Path $cuHome 'projects'
$cuNoon = (Get-Date).Date.AddHours(12)
function New-UsageRecord([string]$Msg, [string]$Req, [datetime]$At, [string]$Cwd, [int[]]$Tok, [string]$Model = 'claude-opus-5', [switch]$Side) {
    ConvertTo-NodeJson ([ordered]@{ type = 'assistant'; isSidechain = [bool]$Side; requestId = $Req; timestamp = $At.ToUniversalTime().ToString('o'); cwd = $Cwd
            message = [ordered]@{ id = $Msg; model = $Model; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'x' })
                usage = [ordered]@{ input_tokens = $Tok[0]; output_tokens = $Tok[1]; cache_creation_input_tokens = $Tok[2]; cache_read_input_tokens = $Tok[3] } } })
}
function Write-UsageFile([string]$Proj, [string]$Rel, [string[]]$Lines, [datetime]$Written) {
    $p = Join-Path (Join-Path $cuRoot (Get-Slug $Proj)) $Rel
    $null = New-Item -ItemType Directory -Path (Split-Path $p -Parent) -Force
    [System.IO.File]::WriteAllText($p, ($Lines -join "`n") + "`n", $utf8)
    (Get-Item -LiteralPath $p).LastWriteTime = $Written
}
$cuUser = ConvertTo-NodeJson ([ordered]@{ type = 'user'; timestamp = $cuNoon.ToUniversalTime().ToString('o'); cwd = $projA; message = [ordered]@{ role = 'user'; content = '"usage" of the "assistant"' } })
$cuDup = New-UsageRecord 'msg_1' 'req_1' $cuNoon $projA 100, 50, 1000, 2000
Write-UsageFile $projA 'chat1.jsonl' @(
    $cuUser, $cuDup, $cuDup,
    (New-UsageRecord 'msg_2' 'req_2' $cuNoon.AddMinutes(5) $projA 10, 5, 0, 0),
    (New-UsageRecord 'msg_3' 'req_3' $cuNoon.AddDays(-1) $projA 200, 100, 0, 5000),
    (New-UsageRecord 'msg_x' 'req_x' $cuNoon $projA 0, 0, 0, 0 '<synthetic>'),
    (New-UsageRecord 'msg_7' 'req_7' $cuNoon.AddDays(-10) $projA 9000, 9000, 9000, 9000)) (Get-Date)
Write-UsageFile $projA 'chat1\subagents\agent-1.jsonl' @(
    (New-UsageRecord 'msg_4' 'req_4' $cuNoon.AddMinutes(9) $projA 1, 2, 3, 4 -Side)) (Get-Date)
Write-UsageFile $projA 'old.jsonl' @((New-UsageRecord 'msg_6' 'req_6' $cuNoon.AddDays(-20) $projA 800000, 1, 1, 1)) (Get-Date).AddDays(-20)
Write-UsageFile $projM 'chat2.jsonl' @((New-UsageRecord 'msg_5' 'req_5' $cuNoon.AddMinutes(1) $projM 1000, 500, 0, 0)) (Get-Date)
if (-not $suiteCli) { Write-Host '  skip  chatusage: what the command prints - no -Cli <exe> given' -ForegroundColor Yellow }
else {
$cuHomeWas = $script:ChatClaudeHome
try {
    $script:ChatClaudeHome = $cuHome
    $cuOut = (chatusage -Days 7 6>&1 | Out-String -Width 200)
    $cuCodex = (chatusage -Provider codex 6>&1 | Out-String -Width 200)
    $cuNone = (chatusage -Days 7 -Provider claude -AllProjects 6>&1 | Out-String -Width 200)
}
finally { $script:ChatClaudeHome = $cuHomeWas }
Check 'chatusage: prints a line per day and a total, in compact counts' (
    $cuOut -match [regex]::Escape($cuNoon.ToString('yyyy-MM-dd')) -and $cuOut -match 'total\s+311\s+157\s+1\.0k\s+7\.0k\s+4' -and $cuOut -match 'no cost') $cuOut
Check 'chatusage: -Provider codex says it has no figures' ($cuCodex -like '*not read*' -and $cuCodex -notlike '*total*') $cuCodex
Check 'chatusage: -AllProjects total takes both projects' ($cuNone -match 'total\s+1\.3k') $cuNone
}
Remove-Item -LiteralPath $cuHome -Recurse -Force -EA SilentlyContinue

# chatcache: when each chat's prompt cache runs out, from fake transcripts and
# the clock seam. One project with a chat for each case, a sibling project
# whose slug has this one's as a prefix, and the time moved with
# $script:ChatqClockSeam. Replies are given by minutes before $ccNow.
$ccHome = Join-Path $sb 'cache-claude'
$ccProj = Join-Path $work 'projCc'
$ccOther = Join-Path $work 'projCcOther'
foreach ($d in $ccProj, $ccOther) { $null = New-Item -ItemType Directory -Path $d -Force }
$ccNow = Get-Date
function New-CacheReply([datetime]$At, [int]$Read, [int]$Made, [int]$H1 = 0, [string]$Cwd, [switch]$Side, [string]$Model = 'claude-opus-5') {
    ConvertTo-NodeJson ([ordered]@{ type = 'assistant'; isSidechain = [bool]$Side; requestId = "req_$([guid]::NewGuid().ToString('N'))"; timestamp = $At.ToUniversalTime().ToString('o'); cwd = $Cwd
            message = [ordered]@{ id = "msg_$([guid]::NewGuid().ToString('N'))"; model = $Model; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'x' })
                usage = [ordered]@{ input_tokens = 6; output_tokens = 40; cache_creation_input_tokens = $Made; cache_read_input_tokens = $Read
                    cache_creation = [ordered]@{ ephemeral_5m_input_tokens = ($Made - $H1); ephemeral_1h_input_tokens = $H1 } } } })
}
function New-CacheChat([string]$Proj, [string]$Id, [string]$Title, [string[]]$Replies, [datetime]$Written, [int]$PadBytes = 0, [switch]$Crlf) {
    $dir = Join-Path (Join-Path $ccHome 'projects') (Get-Slug $Proj)
    $null = New-Item -ItemType Directory -Path $dir -Force
    $p = Join-Path $dir "$Id.jsonl"
    $lines = [System.Collections.Generic.List[string]]::new()
    $lines.Add((ConvertTo-NodeJson ([ordered]@{ type = 'user'; isSidechain = $false; timestamp = $Written.AddHours(-1).ToUniversalTime().ToString('o'); cwd = $Proj; sessionId = $Id
                    message = [ordered]@{ role = 'user'; content = "ask for $Title" } })))
    if ($PadBytes) {
        $lines.Add((ConvertTo-NodeJson ([ordered]@{ type = 'user'; isSidechain = $false; timestamp = $Written.AddHours(-1).ToUniversalTime().ToString('o'); sessionId = $Id
                        message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'tool_result'; content = ('y' * $PadBytes) }) } })))
    }
    # each reply's request sent by a tool result at the reply's own time,
    # unless the case gives the user record before it itself
    $prev = ''
    foreach ($r in $Replies) {
        if ($r.StartsWith('{"type":"assistant"') -and -not $prev.StartsWith('{"type":"user"')) {
            $lines.Add((ConvertTo-NodeJson ([ordered]@{ type = 'user'; isSidechain = $r.Contains('"isSidechain":true'); timestamp = [regex]::Match($r, '"timestamp":"([^"]*)"').Groups[1].Value; sessionId = $Id
                            message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'tool_result'; content = 'ok' }) } })))
        }
        $lines.Add($r)
        $prev = $r
    }
    $lines.Add((ConvertTo-NodeJson ([ordered]@{ type = 'ai-title'; aiTitle = $Title; sessionId = $Id })))
    $nl = if ($Crlf) { "`r`n" } else { "`n" }
    [System.IO.File]::WriteAllText($p, ($lines -join $nl) + $nl, $utf8)
    (Get-Item -LiteralPath $p).LastWriteTime = $Written
}
$ccAgo = { param($m) $ccNow.AddMinutes(-$m) }
$ccId = { param($n) ('cc{0:000000}-0000-4000-8000-{0:000000000000}' -f $n) }
# A: 5 min cache, 3 min ago: 2 min left, 100k cached
New-CacheChat $ccProj (& $ccId 1) 'Cache A five minute' @((New-CacheReply (& $ccAgo 3) 98000 2000 0 $ccProj)) (& $ccAgo 3)
# B: 18 min ago it only read, but an earlier reply wrote the 1 h cache: 1 h, 42 min left
New-CacheChat $ccProj (& $ccId 2) 'Cache B kept one hour' @((New-CacheReply (& $ccAgo 40) 10000 40000 40000 $ccProj), (New-CacheReply (& $ccAgo 18) 50000 0 0 $ccProj)) (& $ccAgo 18)
# C: the last reply wrote the 1 h cache: 50 min left
New-CacheChat $ccProj (& $ccId 3) 'Cache C wrote one hour' @((New-CacheReply (& $ccAgo 10) 20000 3000 3000 $ccProj)) (& $ccAgo 10)
# D: 5 min cache, 9 min ago: cold, 7k that a resume sends again
New-CacheChat $ccProj (& $ccId 4) 'Cache D cold' @((New-CacheReply (& $ccAgo 9) 6000 1000 0 $ccProj)) (& $ccAgo 9)
# E: 3 hours ago: cold, and not opened
New-CacheChat $ccProj (& $ccId 5) 'Cache E long cold' @((New-CacheReply (& $ccAgo 180) 6000 1000 0 $ccProj)) (& $ccAgo 180)
# F: 12 min ago on the 5 min cache - cold, but a session at work now: busy
New-CacheChat $ccProj (& $ccId 6) 'Cache F at work' @((New-CacheReply (& $ccAgo 12) 30000 500 0 $ccProj)) (& $ccAgo 12)
# G: a real reply 4 min ago, then a subagent's and a limit notice after it: neither counts
New-CacheChat $ccProj (& $ccId 7) 'Cache G notices after' @(
    (New-CacheReply (& $ccAgo 4) 70000 500 0 $ccProj),
    (New-CacheReply (& $ccAgo 2) 999000 1000 1000 $ccProj -Side),
    (New-CacheReply (& $ccAgo 1) 0 0 0 $ccProj -Model '<synthetic>')) (& $ccAgo 1)
# H: a reply that cached nothing is no cache to run out
New-CacheChat $ccProj (& $ccId 8) 'Cache H nothing cached' @((New-CacheReply (& $ccAgo 1) 0 0 0 $ccProj)) (& $ccAgo 1)
# I: more than a day ago: not listed at all
New-CacheChat $ccProj (& $ccId 9) 'Cache I a day gone' @((New-CacheReply (& $ccAgo 1800) 6000 1000 0 $ccProj)) (& $ccAgo 1800)
# K: a tool input keyed a and A (5.1's parser throws on it): read off the text
New-CacheChat $ccProj (& $ccId 10) 'Cache K keys a and A' @((New-CacheReply (& $ccAgo 2) 60000 800 0 $ccProj).Replace('"content":', '"zz":{"a":1,"A":2},"content":')) (& $ccAgo 2)
# L: a long record before the reply, so the tail read starts inside one
New-CacheChat $ccProj (& $ccId 11) 'Cache L long file' @((New-CacheReply (& $ccAgo 1) 80000 100 0 $ccProj)) (& $ccAgo 1) -PadBytes 700000
# M: the 1 h cache written 30 min ago, then 25 replies that only read it (a long run of
# tool calls): the last 20 replies hold no write, the chat is still on the 1 h cache
New-CacheChat $ccProj (& $ccId 13) 'Cache M long read run' @(
    (New-CacheReply (& $ccAgo 30) 10000 40000 40000 $ccProj)
    foreach ($i in 0..24) { New-CacheReply (& $ccAgo (29 - $i * 0.5)) 60000 0 0 $ccProj }) (& $ccAgo 17)
# N: at work, but nothing of its reply is in the transcript yet
New-CacheChat $ccProj (& $ccId 14) 'Cache N no reply yet' @() (& $ccAgo 2)
# O: the 5 min cache, its reply exactly 5 min ago: out at this very second, so cold
New-CacheChat $ccProj (& $ccId 15) 'Cache O on the second' @((New-CacheReply (& $ccAgo 5) 4000 1000 0 $ccProj)) (& $ccAgo 5)
# P: the 5 min cache, 59 min ago: cold, but opened for what a resume sends again
New-CacheChat $ccProj (& $ccId 16) 'Cache P nearly an hour' @((New-CacheReply (& $ccAgo 59) 8000 2000 0 $ccProj)) (& $ccAgo 59)
# Q: written with CRLF line ends, and a tool input keyed a and A: read off the text with a \r on each line
New-CacheChat $ccProj (& $ccId 17) 'Cache Q crlf lines' @((New-CacheReply (& $ccAgo 2) 40000 500 500 $ccProj).Replace('"content":', '"zz":{"a":1,"A":2},"content":')) (& $ccAgo 2) -Crlf
# R: a long answer - its request sent 3 min ago, the reply written 1 min ago: the
# 5 min cache counts from the request, 2 min left, not 4
New-CacheChat $ccProj (& $ccId 18) 'Cache R long answer' @(
    (ConvertTo-NodeJson ([ordered]@{ type = 'user'; isSidechain = $false; timestamp = (& $ccAgo 3).ToUniversalTime().ToString('o'); sessionId = (& $ccId 18)
            message = [ordered]@{ role = 'user'; content = 'write it all out' } })),
    (New-CacheReply (& $ccAgo 1) 30000 2000 0 $ccProj)) (& $ccAgo 1)
# the sibling project
New-CacheChat $ccOther (& $ccId 12) 'Cache other project' @((New-CacheReply (& $ccAgo 2) 9000 100 0 $ccOther)) (& $ccAgo 2)

if (-not $suiteCli) { Write-Host '  skip  chatcache: what the command prints - no -Cli <exe> given' -ForegroundColor Yellow }
else {
$ccHomeWas = $script:ChatClaudeHome
try {
    $script:ChatClaudeHome = $ccHome
    Push-Location -LiteralPath $ccProj
    try {
        $ccOut = (chatcache 6>&1 | Out-String -Width 200)
        $ccOutAll = (chatcache -AllProjects 6>&1 | Out-String -Width 200)
        $ccCodex = (chatcache -Provider codex 6>&1 | Out-String -Width 200)
    }
    finally { Pop-Location }
    # a project whose one chat went cold long ago
    $ccColdProj = Join-Path $work 'projCcCold'
    $null = New-Item -ItemType Directory -Path $ccColdProj -Force
    New-CacheChat $ccColdProj (& $ccId 30) 'Cache long cold' @((New-CacheReply (& $ccAgo 90) 5000 100 0 $ccColdProj)) (& $ccAgo 90)
    Push-Location -LiteralPath $ccColdProj
    try { $ccOutCold = (chatcache 6>&1 | Out-String -Width 200) }
    finally { Pop-Location }
}
finally { $script:ChatClaudeHome = $ccHomeWas }
# chatcache runs in chatq-cli, on the machine's clock and process table: a chat
# at work (F and N, cold here) is the vector cli-cache's and cmd::cache's
Check 'chatcache: lists the warm ones with time left, cache and size, soonest first, and counts the cold' (
    $ccOut -like '*Codex is not covered*' -and $ccOut -like '*warm * left (5m cache)*Cache G*' -and
    $ccOut -like '*warm 1m left (5m cache)*100k*Cache A*' -and $ccOut -like '*warm 4?m left (1h cache)*50.0k*Cache B*' -and $ccOut -like '*warm 4?m left (1h cache)*Cache C*' -and
    $ccOut.IndexOf('Cache G') -lt $ccOut.IndexOf('Cache A') -and $ccOut.IndexOf('Cache A') -lt $ccOut.IndexOf('Cache B') -and
    $ccOut -like '*warm 4?m left (1h cache)*60.0k*Cache M*' -and
    $ccOut -match '(?m)^  7 cold - a resume sends the whole prompt again\s*$' -and $ccOut -notlike '*Cache D*' -and $ccOut -notlike '*other project*') $ccOut
Check 'chatcache -AllProjects adds the other project' ($ccOutAll -like '*Cache other project*' -and $ccOutAll -like '*projCcOther*') $ccOutAll
Check 'chatcache -Provider codex says it is not covered and lists nothing' ($ccCodex -like '*Codex is not covered*' -and $ccCodex -notlike '*warm*' -and $ccCodex -notlike '*cold*') $ccCodex
Check 'chatcache: where nothing is warm it says so and counts the cold' (
    $ccOutCold -like '*no chat has a warm cache*' -and $ccOutCold -match '(?m)^  1 cold - ') $ccOutCold
}
Check 'chatcache is on the cheat sheet, has help, and the lazy shell has a stand-in for it' (
    (-not $suiteCli -or (chat *>&1 | Out-String -Width 300).Contains('chatcache [-AllProjects]')) -and (Get-Help chatcache).Synopsis -like 'Which chats*prompt cache*' -and 'chatcache' -in $script:ChatShellCommands) ''
Remove-Item -LiteralPath $ccHome -Recurse -Force -EA SilentlyContinue

# chatchanges: the files each turn of a chat changed, from fake transcripts -
# an edit that failed, a Write that made a file, a MultiEdit, a prompt with a
# reminder beside it, a command's echo that is no turn, a notebook, a path
# outside the project, one file under two spellings, a subagent's edit, a
# call written twice, and a record 5.1's parser throws on
Section 'chatchanges'
$tcProj = Join-Path $work 'projTc'
$null = New-Item -ItemType Directory -Path $tcProj -Force
$tcId = '18181818-1818-4181-8181-181818181818'
$tcBase = (Get-Date).ToUniversalTime().AddHours(-3)
$tcAt = { param([int]$Min) $tcBase.AddMinutes($Min).ToString('o') }
$tcSid = $tcId
function New-TcUser($Content, [int]$Min) {
    ConvertTo-NodeJson ([ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = $Content }
            uuid = [guid]::NewGuid().ToString(); timestamp = (& $tcAt $Min); cwd = $tcProj; sessionId = $tcSid })
}
function New-TcCall([string]$Id, [string]$Name, $In, [int]$Min, [switch]$Side) {
    ConvertTo-NodeJson ([ordered]@{ parentUuid = $null; isSidechain = [bool]$Side; type = 'assistant'
            message = [ordered]@{ model = 'claude-opus-5'; id = "msg_$Id"; type = 'message'; role = 'assistant'
                content = @([ordered]@{ type = 'tool_use'; id = $Id; name = $Name; input = $In }) }
            uuid = [guid]::NewGuid().ToString(); timestamp = (& $tcAt $Min); cwd = $tcProj; sessionId = $tcSid })
}
function New-TcResult([string]$Id, [string]$Text, [int]$Min, [switch]$Err) {
    $b = [ordered]@{ tool_use_id = $Id; type = 'tool_result'; content = $Text }
    if ($Err) { $b.is_error = $true }
    ConvertTo-NodeJson ([ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = @($b) }
            uuid = [guid]::NewGuid().ToString(); timestamp = (& $tcAt $Min); cwd = $tcProj; sessionId = $tcSid })
}
$tcA = Join-Path $tcProj 'src\a.ps1'
$tcB = Join-Path $tcProj 'src\b.ps1'
$tcC = Join-Path $tcProj 'src\c.ps1'
$tcNew = Join-Path $tcProj 'docs\new.md'
$tcNb = Join-Path $tcProj 'nb\x.ipynb'
$tcOut = 'C:/Users/someone/plans/p.md'
$tcFlip = if ($tcProj[0] -cmatch '[A-Z]') { $tcProj.Substring(0, 1).ToLower() + $tcProj.Substring(1) } else { $tcProj.Substring(0, 1).ToUpper() + $tcProj.Substring(1) }
$tcNew2 = ($tcFlip -replace '\\', '/') + '/docs/new2.md'
$tcNew2Same = Join-Path $tcProj 'docs\new2.md'
$tcCase = (New-TcCall 'toolu_c1' 'Edit' ([ordered]@{ file_path = $tcB; old_string = 'x'; new_string = 'y' }) 33).Replace('"content":', '"zz":{"a":1,"A":2},"content":')
$tcEdit3 = New-TcCall 'toolu_30' 'Edit' ([ordered]@{ file_path = $tcA; old_string = 'q'; new_string = 'r' }) 21
$tcLines = @(
    (New-TcCall 'toolu_00' 'Read' ([ordered]@{ file_path = $tcA }) 0),
    (New-TcUser "add the parser`nand its second line, which is not shown" 1),
    (New-TcCall 'toolu_10' 'Edit' ([ordered]@{ file_path = $tcA; old_string = 'a'; new_string = 'b' }) 2),
    (New-TcResult 'toolu_10' 'The file has been updated successfully.' 2),
    (New-TcCall 'toolu_11' 'Edit' ([ordered]@{ file_path = $tcA; old_string = 'zzz'; new_string = 'b' }) 3),
    (New-TcResult 'toolu_11' 'String to replace not found in file.' 3 -Err),
    (New-TcCall 'toolu_12' 'Write' ([ordered]@{ file_path = $tcNew; content = 'hello' }) 4),
    (New-TcResult 'toolu_12' 'File created successfully at: docs/new.md' 4),
    (New-TcCall 'toolu_13' 'MultiEdit' ([ordered]@{ file_path = $tcB; edits = @([ordered]@{ old_string = '1'; new_string = '2' }, [ordered]@{ old_string = '3'; new_string = '4' }, [ordered]@{ old_string = '5'; new_string = '6' }) }) 5),
    (New-TcResult 'toolu_13' 'Applied 3 edits.' 5),
    (New-TcUser 'what does it do?' 10),
    (New-TcCall 'toolu_20' 'Read' ([ordered]@{ file_path = $tcB }) 11),
    (New-TcUser @([ordered]@{ type = 'text'; text = 'fix the rest' }, [ordered]@{ type = 'text'; text = '<system-reminder>a hook said so</system-reminder>' }) 20),
    $tcEdit3, $tcEdit3,
    (New-TcResult 'toolu_30' 'The file has been updated successfully.' 21),
    (New-TcCall 'toolu_31' 'Write' ([ordered]@{ file_path = $tcC; content = 'again' }) 22),
    (New-TcResult 'toolu_31' 'The file /x/src/c.ps1 has been updated successfully.' 22),
    (New-TcCall 'toolu_32' 'NotebookEdit' ([ordered]@{ notebook_path = $tcNb; new_source = 's'; cell_id = 'c1' }) 23),
    (New-TcCall 'toolu_33' 'Edit' ([ordered]@{ file_path = $tcOut; old_string = 'a'; new_string = 'b' }) 24),
    (New-TcCall 'toolu_34' 'Bash' ([ordered]@{ command = 'sed -i s/a/b/ src/a.ps1' }) 25),
    (New-TcUser '<command-name>/model</command-name><command-args>opus</command-args>' 28),
    (New-TcUser 'ship it' 30),
    (New-TcCall 'toolu_40' 'Write' ([ordered]@{ file_path = $tcNew2; content = 'n' }) 31),
    (New-TcResult 'toolu_40' 'File created successfully at: docs/new2.md' 31),
    (New-TcCall 'toolu_41' 'Edit' ([ordered]@{ file_path = $tcNew2Same; old_string = 'n'; new_string = 'm' }) 32),
    $tcCase,
    (ConvertTo-NodeJson ([ordered]@{ type = 'ai-title'; aiTitle = 'Changes ledger'; sessionId = $tcSid }))
)
$tcPath = Join-Path (Join-Path (Join-Path $claudeHome 'projects') (Get-Slug $tcProj)) "$tcId.jsonl"
$null = New-Item -ItemType Directory -Path (Split-Path $tcPath -Parent) -Force
[System.IO.File]::WriteAllText($tcPath, ($tcLines -join "`n") + "`n", $utf8)
# the subagent's own transcript: an edit of a.ps1 in the third turn, and one
# before the first prompt, which no turn owns
$tcSub = Join-Path (Join-Path (Split-Path $tcPath -Parent) $tcId) 'subagents\workflows\wf_1\agent-a1.jsonl'
$null = New-Item -ItemType Directory -Path (Split-Path $tcSub -Parent) -Force
[System.IO.File]::WriteAllText($tcSub, ((
            (New-TcCall 'toolu_s0' 'Edit' ([ordered]@{ file_path = $tcA; old_string = 'e'; new_string = 'f' }) -5 -Side),
            (New-TcCall 'toolu_s1' 'Edit' ([ordered]@{ file_path = $tcA; old_string = 'g'; new_string = 'h' }) 26 -Side)) -join "`n") + "`n", $utf8)
[System.IO.File]::WriteAllText((Join-Path (Split-Path $tcSub -Parent) 'journal.jsonl'), '{"event":"x","name":"Edit"}' + "`n", $utf8)

$tcWas = $PWD.Path
try {
    Set-Location -LiteralPath $tcProj
    if ($suiteCli) {
        $tcOut1 = (chatchanges 6>&1 | Out-String -Width 200)
        $tcOut2 = (chatchanges 'Changes ledger' -Turns 1 6>&1 | Out-String -Width 200)
        $tcOut3 = (chatchanges 'Changes ledger' -Since 10m 6>&1 | Out-String -Width 200)
        $tcOut4 = (chatchanges 'Changes ledger' -Since 12h 6>&1 | Out-String -Width 200)
        $tcOut5 = (chatchanges -Since soon 6>&1 | Out-String -Width 200)
        $tcOut6 = (chatchanges 'Codex gitignore thread' 6>&1 | Out-String -Width 200)
    }
    # the completer reads the index, which the chatchanges run above brings up
    # to date only where there is a chatq-cli
    if ($suiteCli) { chatindex *> $null }
    $tcTabOut = @((TabExpansion2 -inputScript 'chatchanges Chang' -cursorColumn 17).CompletionMatches | ForEach-Object CompletionText)
}
finally { Set-Location -LiteralPath $tcWas }
$tcDot = [regex]::Escape($script:ChatqDot)
if (-not $suiteCli) { Write-Host '  skip  chatchanges: what the command prints - no -Cli <exe> given' -ForegroundColor Yellow }
else {
Check 'chatchanges: with no target, the newest Claude chat of this project - its turns, each file with its count' (
    $tcOut1 -match "(?m)^  Changes ledger  $tcDot  3 turns with file changes\s*$" -and
    $tcOut1 -match '(?m)^  \d\d-\d\d \d\d:\d\d  add the parser\s*$' -and $tcOut1 -match '(?m)^  \d\d-\d\d \d\d:\d\d  ship it\s*$' -and
    $tcOut1 -match '(?m)^      src/a\.ps1 +1 edit\s*$' -and $tcOut1 -match '(?m)^      docs/new\.md +created\s*$' -and $tcOut1 -match '(?m)^      src/b\.ps1 +3 edits\s*$') $tcOut1
Check 'chatchanges: a subagent''s edit is marked, a created file that was edited again says both' (
    $tcOut1 -match '(?m)^      src/a\.ps1 +2 edits \(1 by subagent\)\s*$' -and $tcOut1 -match '(?m)^      docs/new2\.md +created, 1 edit\s*$') $tcOut1
Check 'chatchanges: the turns are oldest first, newest last' (
    $tcOut1.IndexOf('add the parser') -lt $tcOut1.IndexOf('fix the rest') -and $tcOut1.IndexOf('fix the rest') -lt $tcOut1.IndexOf('ship it')) $tcOut1
Check 'chatchanges -Turns 1 shows the newest turn and says how many are left' (
    $tcOut2 -match "  $tcDot  1 turn with" -and $tcOut2 -like '*ship it*' -and $tcOut2 -notlike '*add the parser*' -and $tcOut2 -match '(?m)^  \+ 2 earlier turns changed files') $tcOut2
Check 'chatchanges -Since says so when nothing changed in that time, and takes every turn since a long one' (
    $tcOut3 -like '*0 turns with file changes*' -and $tcOut3 -like '*no file changes recorded in that time*' -and $tcOut4 -like '*3 turns with file changes*') "$tcOut3 / $tcOut4"
Check 'chatchanges refuses a -Since it cannot read, in one line' ($tcOut5 -match "^\s*-Since 'soon': use 1d, 12h, 90m or a time like 09:00\s*$") $tcOut5
Check 'chatchanges: a Codex chat says it is not read yet' ($tcOut6 -like '*Codex chats not yet*') $tcOut6
}
Check 'chatchanges is on the cheat sheet, has help, completes a title, and the lazy shell has a stand-in for it' (
    (-not $suiteCli -or (chat *>&1 | Out-String -Width 300).Contains('chatchanges ["title"]')) -and (Get-Help chatchanges).Synopsis -like 'The files each turn*' -and
    (-not $suiteCli -or ($tcTabOut -join ',') -like "*Changes ledger*") -and 'chatchanges' -in $script:ChatShellCommands) ($tcTabOut -join ',')
if ($suiteCli) {
$tcOut7 = ''
try {
    Set-Location -LiteralPath $tcProj
    $tcOut7 = (chatchanges 'Changes ledger' -Since 12h -Turns 2 6>&1 | Out-String -Width 200)
}
finally { Set-Location -LiteralPath $tcWas }
Check 'chatchanges -Since with -Turns keeps the count, and says how many earlier turns are left' (
    $tcOut7 -match "  $tcDot  2 turns with" -and $tcOut7 -notlike '*add the parser*' -and $tcOut7 -match '(?m)^  \+ 1 earlier turn changed files') $tcOut7

}
Remove-Item -LiteralPath $tcPath -Force -EA SilentlyContinue
Remove-Item -LiteralPath (Join-Path (Split-Path $tcPath -Parent) $tcId) -Recurse -Force -EA SilentlyContinue
