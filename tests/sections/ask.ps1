# tests/sections/ask.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.
#
# Claude's questions on the phone (src/ask.ps1): the
# pending AskUserQuestion call read from a transcript - not one answered, not
# a side chain's, not one a prompt came after - what the phone is shown of
# it, and where it rides: a waiting chat's board row, and a live needs input
# alert's whole answer, whole answers off included. A phone is paired here by
# writing its key; no Join, ntfy or down traffic leaves. Everything changed
# is put back at the end.

Section 'questions on the phone'
$akCfgWas = Read-TestFile $script:ChatqConfigPath
$akWas = @{ Join = $script:ChatqJoinSeam; Down = $script:ChatqDownSeam }
$script:AkDown = [System.Collections.Generic.List[object]]::new()
$script:ChatqDownSeam = { param($m, $u, $h, $b) $script:AkDown.Add([pscustomobject]@{ Method = $m; Url = $u; Headers = $h; Body = $b }); $null }
$script:ChatqJoinSeam = { param($u) $null }
Remove-Item -LiteralPath $script:ChatqReplyPath -Force -EA SilentlyContinue

$akProj = Join-Path (Join-Path $sb 'work') 'projAsk'
$null = New-Item -ItemType Directory -Path $akProj -Force
$akId = 'a5a5a5a5-a5a5-4a5a-8a5a-a5a5a5a5a5a5'
$akNow = (Get-Date).ToUniversalTime()
$akRecord = {
    param([string]$Type, $Content, [switch]$Side)
    $o = [ordered]@{ parentUuid = $null; isSidechain = [bool]$Side; type = $Type; uuid = [guid]::NewGuid().ToString(); timestamp = $akNow.ToString('o'); cwd = $akProj; sessionId = $akId }
    $o['message'] = if ($Type -eq 'user') { [ordered]@{ role = 'user'; content = $Content } } else { [ordered]@{ model = 'claude-opus-5'; role = 'assistant'; content = $Content } }
    ($o | ConvertTo-Json -Compress -Depth 12)
}
$akQ = {
    param([string]$Q, [string]$H, [string[]]$Labels, [switch]$Multi, [string]$Desc = 'what it means')
    [ordered]@{ question = $Q; header = $H; multiSelect = [bool]$Multi; options = @(foreach ($l in $Labels) { [ordered]@{ label = $l; description = "$l - $Desc" } }) }
}
$akCall = {
    param([string]$Id, [object[]]$Questions, [switch]$Side)
    & $akRecord 'assistant' @([ordered]@{ type = 'text'; text = 'One thing first.' }, [ordered]@{ type = 'tool_use'; id = $Id; name = 'AskUserQuestion'; input = [ordered]@{ questions = @($Questions) } }) -Side:$Side
}
$akResult = { param([string]$Id) & $akRecord 'user' @([ordered]@{ type = 'tool_result'; tool_use_id = $Id; content = 'Your questions have been answered' }) }
$hangul = [string][char]0xD55C + [char]0xAE00
$qLog = & $akQ "stability.log is the only always-on record. Which way? $hangul" 'Stability log' @('Integrate (recommended)', 'Just delete it', 'Leave it alone')
$qReach = & $akQ 'Where are the gateways?' 'Reach' @('Bench', 'Site fleet') -Multi
# a transcript of its own for each case: -N picks the chat's id, 0 the one the
# board and the alert are about
$akIdOf = { param([int]$N) if ($N) { 'a5a5a5a5-a5a5-4a5a-8a5a-a5a5a5a5a5' + $N.ToString('00') } else { $akId } }
$akWrite = { param([int]$N, [string[]]$Lines) $p = New-FakeChat $akProj (& $akIdOf $N) 'Feed test' 0.1 @('look at the feed') -Mode 'acceptEdits'; [System.IO.File]::AppendAllText($p, ($Lines -join "`n") + "`n", $utf8); $script:ChatqAskCache = @{}; $p }

# --- the pending call ------------------------------------------------------------------
$pA = & $akWrite 1 @((& $akCall 'toolu_askone' @($qLog, $qReach)))
$gotA = Get-ChatqPendingAsk $pA
Check 'a question pending: the call''s id, both questions in order, every option, Hangul intact, the chat''s mode' ($gotA -and $gotA.ToolUseId -eq 'toolu_askone' -and
    @($gotA.Questions).Count -eq 2 -and $gotA.Questions[0].t -ceq $qLog.question -and $gotA.Questions[0].h -eq 'Stability log' -and @($gotA.Questions[0].o).Count -eq 3 -and
    $gotA.Questions[0].o[0].l -eq 'Integrate (recommended)' -and $gotA.Questions[0].o[0].d -eq 'Integrate (recommended) - what it means' -and $gotA.Questions[1].m -and
    -not $gotA.Questions[0].m -and $gotA.Mode -eq 'acceptEdits' -and $gotA.At) "$($gotA | ConvertTo-Json -Compress -Depth 6)"
$script:ChatqAskCache[$pA].Result | Add-Member -NotePropertyName 'FromCache' -NotePropertyValue $true -Force
$gotAgain = Get-ChatqPendingAsk $pA
Check 'looked at again unchanged: the same answer, from the cache' ($gotAgain.FromCache -eq $true) ''
$pB = & $akWrite 2 @((& $akCall 'toolu_asktwo' @($qLog)), (& $akResult 'toolu_asktwo'))
Check 'answered - a tool_result for it follows: nothing pending' ($null -eq (Get-ChatqPendingAsk $pB)) ''
$pC = & $akWrite 3 @((& $akCall 'toolu_askthree' @($qLog)), (& $akRecord 'user' 'never mind, do it the other way'))
Check 'a prompt typed after it: nothing pending' ($null -eq (Get-ChatqPendingAsk $pC)) ''
$pD = & $akWrite 4 @((& $akCall 'toolu_askmain' @($qReach)), (& $akCall 'toolu_askside' @($qLog) -Side))
$gotD = Get-ChatqPendingAsk $pD
Check 'a side chain''s call is not the chat''s: the chat''s own is the one pending' ($gotD -and $gotD.ToolUseId -eq 'toolu_askmain' -and $gotD.Questions[0].h -eq 'Reach') "$($gotD.ToolUseId)"
$pE = & $akWrite 5 @((& $akCall 'toolu_askold' @($qReach)), (& $akResult 'toolu_askold'), (& $akRecord 'assistant' @([ordered]@{ type = 'text'; text = 'Done.' })))
Check 'an old call answered and the turn over: nothing pending' ($null -eq (Get-ChatqPendingAsk $pE)) ''
# far back in a long transcript: the tail starts inside a line
$pad = & $akRecord 'user' @([ordered]@{ type = 'tool_result'; tool_use_id = 'toolu_pad'; content = ('z' * 1500000) })
$pF = & $akWrite 6 @($pad, (& $akCall 'toolu_askfar' @($qLog)))
$gotF = Get-ChatqPendingAsk $pF
Check 'a transcript over 1 MB: the tail begins mid-line, and the call is still found' ((Get-Item -LiteralPath $pF).Length -gt 1MB -and $gotF -and $gotF.ToolUseId -eq 'toolu_askfar') "$($gotF.ToolUseId)"
Check 'no transcript, or none there: nothing, and no error' ($null -eq (Get-ChatqPendingAsk '') -and $null -eq (Get-ChatqPendingAsk (Join-Path $akProj 'none.jsonl'))) ''

# --- what the phone is shown ------------------------------------------------------------
$emoji = [char]::ConvertFromUtf32(0x1F600)
$qMany = [ordered]@{ question = 'Pick'; header = 'Many'; multiSelect = $false; options = @(1..5 | ForEach-Object { [ordered]@{ label = "L$_"; description = "D$_" } }) }
$longD = ('x' * 1999) + $emoji + ('y' * 600)
$qLong = [ordered]@{ question = 'Long'; header = 'Long'; multiSelect = $false; options = @([ordered]@{ label = 'A'; description = $longD }, [ordered]@{ label = 'B'; description = 'short' }) }
$shown = Get-ChatqAskShown @(ConvertTo-ChatqAskQuestions ([ordered]@{ questions = @($qMany, $qLong) }))
$sd = $shown.Questions[1].o[0].d
Check 'shown: 4 options at most, the rest counted; a 2600-character description cut at 2000, never through an emoji, marked' (@($shown.Questions[0].o).Count -eq 4 -and $shown.More -eq 1 -and
    $shown.Cut -and $shown.Questions[1].o[0].x -eq 1 -and $sd.Length -le 2000 -and -not [char]::IsHighSurrogate($sd[$sd.Length - 2]) -and -not $shown.Questions[1].o[1].Contains('x')) "$($sd.Length)"
$qBig = @(1..4 | ForEach-Object { [ordered]@{ question = "Q$_"; header = "H$_"; multiSelect = $false; options = @(1..4 | ForEach-Object { [ordered]@{ label = "L$_"; description = ('d' * (1200 + $_)) } }) } })
$big = Get-ChatqAskShown @(ConvertTo-ChatqAskQuestions ([ordered]@{ questions = $qBig }))
$bigLen = 0; foreach ($q in $big.Questions) { $bigLen += $q.t.Length + $q.h.Length; foreach ($o in $q.o) { $bigLen += $o.l.Length + $o.d.Length } }
$cutN = @($big.Questions | ForEach-Object { $_.o } | Where-Object { $_.Contains('x') }).Count
Check 'past 16 KB in all: the longest descriptions cut to 300 first, only as many as it takes' ($bigLen -le 16384 -and $big.Cut -and $cutN -gt 0 -and $cutN -lt 16) "$bigLen / $cutN cut"
# past the total even with every description at 300: it still ends
$qHuge = @(1..4 | ForEach-Object { [ordered]@{ question = ('q' * 2500); header = "H$_"; multiSelect = $false; options = @(1..4 | ForEach-Object { [ordered]@{ label = ('l' * 400); description = ('d' * 600) } }) } })
$huge = Get-ChatqAskShown @(ConvertTo-ChatqAskQuestions ([ordered]@{ questions = $qHuge }))
$hugeD = @($huge.Questions | ForEach-Object { $_.o } | ForEach-Object { $_.d.Length } | Sort-Object -Descending)[0]
Check 'a question too big even once every description is squeezed: the squeeze still ends, every description at 300 at most' ($huge.Cut -and $hugeD -le 300) "$hugeD"
$caseQs = @(ConvertTo-ChatqAskQuestions ([ordered]@{ questions = @((& $akQ 'Use A?' 'One' @('Yes', 'No')), (& $akQ 'use a?' 'Two' @('Yes', 'No'))) }))
$caseA = ConvertTo-ChatqAskAnswers $caseQs @(@(0), @(1)) @('', '')
Check 'two questions that differ only in case: two answers, each its own' ($caseA.Ok -and $caseA.Answers.Count -eq 2 -and $caseA.Answers['Use A?'] -ceq 'Yes' -and $caseA.Answers['use a?'] -ceq 'No') "$($caseA.Answers.Count)"
$ab = @(ConvertTo-ChatqAskQuestions ([ordered]@{ questions = @($qLog, $qReach) }))
$ab2 = @(ConvertTo-ChatqAskQuestions ([ordered]@{ questions = @($qLog, $qReach) }))
$qSwap = & $akQ $qLog.question 'Stability log' @('Just delete it', 'Integrate (recommended)', 'Leave it alone')
$qDesc = & $akQ $qLog.question 'Stability log' @('Integrate (recommended)', 'Just delete it', 'Leave it alone') -Desc 'another meaning'
Check 'the same questions: equal place by place; a swapped pair of options, or one description changed, is not' ((Test-ChatqAskSame $ab $ab2) -and
    -not (Test-ChatqAskSame $ab @(ConvertTo-ChatqAskQuestions ([ordered]@{ questions = @($qSwap, $qReach) }))) -and
    -not (Test-ChatqAskSame $ab @(ConvertTo-ChatqAskQuestions ([ordered]@{ questions = @($qDesc, $qReach) }))) -and -not (Test-ChatqAskSame $ab @($ab[0]))) ''
$view = Get-ChatqAskView $akId $pA
Check 'the view: the call id''s last 12, when, the questions as shown' ($view.k -eq 'toolu_askone' -and $view.at -and @($view.q).Count -eq 2 -and $view.more -eq 0) "$($view.k)"
Check 'a row''s words: one question by its header, two by both' ((Get-ChatqAskWhat $view) -eq '2 questions: Stability log, Reach' -and
    (Get-ChatqAskWhat (Get-ChatqAskView $akId $pF)) -eq 'a question: Stability log' -and @($view.q).Count -eq 2 -and $view.q[0].o[2].l -eq 'Leave it alone' -and -not $view.cut) "$(Get-ChatqAskWhat $view)"

# --- the board -----------------------------------------------------------------------------
$pG = & $akWrite 0 @((& $akCall 'toolu_askboard' @($qLog)))
$akMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
$akSnap = [pscustomobject]@{ header = [pscustomobject]@{ usage = @() }; recent = @(); rows = @(
        [pscustomobject]@{ key = "s:$akId"; kind = 'session'; provider = 'claude'; status = 'waiting'; chat = 'waiting'; rank = 0; project = 'projAsk'; title = 'Feed test'; prompt = 'look'; detail = 'input needed'; since = $akMs; sessionId = $akId; cwd = $akProj; job = $null; where = 'vscode'; unread = $false }) }
$bNo = (ConvertTo-ChatqPhoneBoard -Snap $akSnap -Jobs @() -Eta @{}).Body
$bAsk = (ConvertTo-ChatqPhoneBoard -Snap $akSnap -Jobs @() -Eta @{} -Asks @{ $akId = (Get-ChatqAskView $akId $pG) }).Body
Check 'the board without -Asks: the waiting row as before, the registry''s words, no ask' ($bNo.open[0].what -eq 'input needed' -and -not $bNo.open[0].Contains('ask')) ''
Check 'with its question: the row says it, and carries it - the options with their descriptions' ($bAsk.open[0].what -eq 'a question: Stability log' -and
    $bAsk.open[0].ask.q[0].o[1].d -eq 'Just delete it - what it means' -and $bAsk.open[0].ask.q[0].t -ceq $qLog.question) "$($bAsk.open[0].what)"
Save-ChatqText $script:ChatOverlayPath ([ordered]@{ schema = 1; at = $akMs; header = [ordered]@{ usage = @() }; recent = @(); rows = @($akSnap.rows) } | ConvertTo-Json -Depth 8 -Compress)
$gb = (Get-ChatqPhoneBoard).Body
$gRow = @($gb.open | Where-Object { $_.id8 -eq $akId.Substring(0, 8) })[0]
Check 'the board as built: the waiting chat''s transcript found from its folder and id, its question on the row' ($gRow -and $gRow.ask -and $gRow.ask.q[0].h -eq 'Stability log' -and
    $gRow.what -eq 'a question: Stability log' -and $gRow.ask.k -eq 'toolu_askboard'.Substring(2)) "$($gRow | ConvertTo-Json -Compress -Depth 6)"
Remove-Item -LiteralPath $script:ChatOverlayPath -Force -EA SilentlyContinue

# --- a live needs input alert's whole answer ------------------------------------------------
$akD = New-ChatqRandomBytes 32
$akKey = ConvertTo-ChatqB64Url $akD
$cfg = Get-ChatqConfig
# Approvals in your own chats are on by default once a phone is paired and a
# chatqd is there (-Chatqd), and would keep the plugin where the checks below
# expect it removed: off here, and the block at the end has its own.
Set-ChatqProp $cfg 'permit' ([pscustomobject]@{ chats = $false })
# under a cap of acceptEdits, so the mode gate has one to decline by: there
# is none by default (keep, tests/sections/phone.ps1)
Set-ChatqProp $cfg 'reply' ([pscustomobject]@{ on = $true; topic = [pscustomobject](Protect-ChatqSecret 'chatq-asktopicasktopicasktopic'); key = [pscustomobject](Protect-ChatqSecret $akKey); phone = 'Ask phone'; pairedAt = (Get-ChatqStamp)
        maxMode = 'acceptEdits' })
foreach ($k in 'ntfy') { if ($cfg.PSObject.Properties[$k]) { $cfg.PSObject.Properties.Remove($k) } }
Save-ChatqJson $script:ChatqConfigPath $cfg
$null = Set-ChatqNotifyConfig @{ ApiKey = '0123456789abcdef0123456789abcdef'; Device = 'group.phone' }
$akRc = Get-ChatqReplyConfig
$live = ConvertTo-ChatqLiveJob @{ sessionId = $akId; title = 'Feed test'; path = $pG; cwd = $akProj }
$akOpen = { param($aid) $d = @($script:AkDown)[-1]; if ($d) { (Unprotect-ChatqDownMessage $d.Body $akD $aid).Payload } else { $null } }
$null = Use-ChatqReplyState { param($st) $st.down = @{ day = (Get-Date).ToString('yyyy-MM-dd', [System.Globalization.CultureInfo]::InvariantCulture); full = 0; other = 0 } }
$script:AkDown.Clear()
$okFull = Send-ChatqReplyText $akRc 'askalertaa' 'needs input' $live
$rf = & $akOpen 'askalertaa'
Check 'needs input, whole answers on: the turn and the question it waits on, together' ($okFull -and $rf.kind -eq 'reply' -and @($rf.parts).Count -ge 1 -and
    $rf.ask.q[0].h -eq 'Stability log' -and @($rf.ask.q[0].o).Count -eq 3 -and [int](Get-ChatqReplyState).down.full -eq 1) "$($rf | ConvertTo-Json -Compress -Depth 7)"
chatnotify -FullText off *> $null
$akRc = Get-ChatqReplyConfig
$script:AkDown.Clear()
$okAlone = Send-ChatqReplyText $akRc 'askalertbb' 'needs input' $live
$ra = & $akOpen 'askalertbb'
$stA = Get-ChatqReplyState
Check 'whole answers off: the question goes alone - no parts - counted with the boards, not the whole answers' ($okAlone -and $ra.kind -eq 'reply' -and @($ra.parts).Count -eq 0 -and
    $ra.ask.q[0].t -ceq $qLog.question -and [int]$stA.down.full -eq 1 -and [int]$stA.down.other -eq 1 -and $stA.downSent['askalertbb']) "$($ra | ConvertTo-Json -Compress -Depth 7)"
$liveNone = ConvertTo-ChatqLiveJob @{ sessionId = $akId; title = 'Feed test'; path = $pB; cwd = $akProj }
$script:AkDown.Clear()
$okNone = Send-ChatqReplyText $akRc 'askalertcc' 'needs input' $liveNone
Check 'whole answers off and no question: nothing sent, as before, and why' (-not $okNone -and $script:AkDown.Count -eq 0 -and $script:ChatqReplyTextWhy -like 'whole answers are off*') "$($script:ChatqReplyTextWhy)"
$script:AkDown.Clear()
$okDone = Send-ChatqReplyText $akRc 'askalertdd' 'done' $live
Check 'a done alert carries no question, even with one pending' (-not $okDone -and $script:AkDown.Count -eq 0) ''
$queuedJob = [pscustomobject]@{ id = 'askqueuedjob'; provider = 'claude'; path = $pG; sessionId = $akId; title = 'Feed test' }
$script:AkDown.Clear()
$okJob = Send-ChatqReplyText $akRc 'askalertee' 'needs input' $queuedJob
Check 'a queued job''s alert: its runs cannot ask, so no question is looked for' (-not $okJob -and $script:AkDown.Count -eq 0) ''
$script:AkDown.Clear()
$okAgain = Send-ChatqReplyText $akRc 'askalertbb' 'needs input' $live -Again
Check 'asked again (act read) within 3 hours of an inline one: not sent twice - the page reloads it' (-not $okAgain -and $script:ChatqReplyTextWhy -like 'it went at*') "$($script:ChatqReplyTextWhy)"
chatnotify -FullText on *> $null
$akRc = Get-ChatqReplyConfig
$script:AkDown.Clear()
$okLim = Send-ChatqReplyText $akRc 'askalertff' 'limited' $live
$rl = & $akOpen 'askalertff'
Check 'a limited alert about a chat (a turn the limit ended): the whole answer goes as a done does, no question with it' ($okLim -and $rl.kind -eq 'reply' -and $rl.event -eq 'limited' -and @($rl.parts).Count -ge 1 -and -not $rl.ask) "$($rl | ConvertTo-Json -Compress -Depth 7)"
$script:AkDown.Clear()
$okLimNo = Send-ChatqReplyText $akRc 'askalertgg' 'limited' $null
Check 'a limited alert about no chat (the reset ask): nothing sent, and why' (-not $okLimNo -and $script:AkDown.Count -eq 0 -and $script:ChatqReplyTextWhy -ceq 'that alert is not about a chat') "$($script:ChatqReplyTextWhy)"

# === answering from the phone (Part B) =======================================================
$cfg = Get-ChatqConfig; Set-ChatqProp $cfg 'ask' ([pscustomobject]@{ on = $true }); Save-ChatqJson $script:ChatqConfigPath $cfg
$akRc = Get-ChatqReplyConfig
$askQs = @(ConvertTo-ChatqAskQuestions ([ordered]@{ questions = @($qLog, $qReach) }))

# --- the answer's words, and the decision line ----------------------------------------------
$tricky = "a<b>&'c`"d\e`nf$hangul"
Check 'a JSON string of our own: only the quote, the backslash and control characters escaped - < > & '' and Hangul as they are' (
    (ConvertTo-ChatqJsonString $tricky) -ceq ('"a<b>&''c\"d\\e\nf' + $hangul + '"') -and ((ConvertTo-ChatqJsonString $tricky) | ConvertFrom-Json) -ceq $tricky) (ConvertTo-ChatqJsonString $tricky)
$c1 = ConvertTo-ChatqAskAnswers $askQs @(@(1), @(0, 1)) @('', '')
Check 'answers: a label for a single choice, labels joined with ", " for a multiple one, keyed by the question' ($c1.Ok -and $c1.Answers[$qLog.question] -ceq 'Just delete it' -and
    $c1.Answers['Where are the gateways?'] -ceq 'Bench, Site fleet') "$($c1.Why) $($c1.Answers | ConvertTo-Json -Compress)"
$c2 = ConvertTo-ChatqAskAnswers $askQs @(@(), @(1)) @("  my own`tway$([char]0x200B) ", 'and the lab')
Check 'Other: alone for a single choice; after the labels for a multiple one; control and format characters made spaces, trimmed' ($c2.Ok -and
    $c2.Answers[$qLog.question] -ceq 'my own way' -and $c2.Answers['Where are the gateways?'] -ceq 'Site fleet, and the lab') "$($c2.Why) $($c2.Answers | ConvertTo-Json -Compress)"
$c3 = ConvertTo-ChatqAskAnswers $askQs @(@(), @()) @(('z' * 600), 'x')
Check 'Other past 500 characters: cut to 500' ($c3.Ok -and $c3.Answers[$qLog.question].Length -eq 500) "$($c3.Why)"
$bads = @(
    (ConvertTo-ChatqAskAnswers $askQs @(@(3), @(0)) @('', '')),
    (ConvertTo-ChatqAskAnswers $askQs @(@(0, 1), @(0)) @('', '')),
    (ConvertTo-ChatqAskAnswers $askQs @(@(0), @()) @('', '')),
    (ConvertTo-ChatqAskAnswers $askQs @(@(0)) @('')),
    (ConvertTo-ChatqAskAnswers $askQs @(@(0), @(1, 0)) @('', '')),
    (ConvertTo-ChatqAskAnswers $askQs @(@(0), @(0)) @('also this', '')),
    (ConvertTo-ChatqAskAnswers $askQs @(@('0'), @(0)) @('', ''))
)
Check 'refused: an option not there, two on a single choice, a question unanswered, not one per question, out of order, an option and Other on a single choice, an index that is a string' (
    @($bads | Where-Object { $_.Ok }).Count -eq 0) "$(@($bads | ForEach-Object { $_.Why }) -join ' | ')"
$qsRaw = '[{"question":"Which way? ' + $hangul + ' <x> & \"q\"","header":"Log","multiSelect":false,"options":[{"label":"A","description":"a"},{"label":"B","description":"b"}]}]'
$dec = New-ChatqAskDecision $qsRaw ([ordered]@{ ("Which way? $hangul <x> & `"q`"") = "B, it's <fine>" })
$decO = $dec | ConvertFrom-Json
Check 'the decision: allow for PermissionRequest, the questions spliced in byte for byte, the answers beside them - nothing else' ($dec.Contains('"questions":' + $qsRaw + ',"answers":') -and
    $decO.hookSpecificOutput.hookEventName -eq 'PermissionRequest' -and $decO.hookSpecificOutput.decision.behavior -eq 'allow' -and
    $decO.hookSpecificOutput.decision.updatedInput.answers.("Which way? $hangul <x> & `"q`"") -ceq "B, it's <fine>" -and -not $dec.Contains('deny') -and
    -not $dec.Contains('updatedPermissions') -and $dec.IndexOf("`n") -lt 0) $dec

# --- the answer as the hook believes it -----------------------------------------------------
$akAt = Get-Date
$mineReq = @{ Rid = 'mnopqrstuv'; Digest = (Get-ChatqAskDigest 'mnopqrstuv' $akId $qsRaw); Questions = $askQs; At = $akAt; Until = $akAt.AddMinutes(30) }
$akSealAlert = {
    param([string]$Rid, [string]$Qh, $A, $O, [int64]$Ts = 0, [string]$Nonce, [string]$Key = $akKey, [string]$Act = 'answer')
    $o = [ordered]@{ v = 1; act = $Act; text = ''; nonce = $(if ($Nonce) { $Nonce } else { ConvertTo-ChatqB64Url (New-ChatqRandomBytes 16) }); ts = $(if ($Ts) { $Ts } else { [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }); rid = $Rid; qh = $Qh; a = $A; o = $O }
    Protect-ChatqReplyMessage -Key $Key -Aid 'askalertzz' -Payload ($o | ConvertTo-Json -Compress -Depth 5)
}
$akSealBoard = {
    param([string]$Rid, [string]$Qh, $A, $O, [string]$H = 'aaaaaa', [string]$Id8 = $akId.Substring(0, 8))
    $o = [ordered]@{ v = 3; act = 'answer'; h = $H; id = $Id8; rid = $Rid; qh = $Qh; a = $A; o = $O; nonce = (ConvertTo-ChatqB64Url (New-ChatqRandomBytes 16)); ts = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }
    Protect-ChatqComposeMessage -Key $akKey -Cid (New-ChatqRandomName 10) -Payload ($o | ConvertTo-Json -Compress -Depth 5)
}
$aAns = @(@(1), @(0))
$akSt = @{ Nonces = @{} }
$tA = Test-ChatqAskAnswer $mineReq @{ raw = (& $akSealAlert 'mnopqrstuv' $mineReq.Digest $aAns @('', '')) } $akRc.Master $akSt
$tB = Test-ChatqAskAnswer $mineReq @{ raw = (& $akSealBoard 'mnopqrstuv' $mineReq.Digest $aAns @('', 'mine')) } $akRc.Master $akSt
Check 'the phone''s answer believed from an alert''s page (chatq1) and from the board (chatq3c): the answers made from the hook''s own questions' ($tA.Ok -and $tB.Ok -and
    $tA.Answers[$qLog.question] -ceq 'Just delete it' -and $tB.Answers['Where are the gateways?'] -ceq 'Bench, mine') "$($tA.Why) / $($tB.Why)"
$fixed = 'AAAAAAAAAAAAAAAAAAAAAA'
$refused = @(
    (Test-ChatqAskAnswer $mineReq @{ raw = (& $akSealAlert 'zzzzzzzzzz' $mineReq.Digest $aAns @('', '')) } $akRc.Master $akSt).Why,
    (Test-ChatqAskAnswer $mineReq @{ raw = (& $akSealAlert 'mnopqrstuv' 'QUJDREVGR0hJSktMTU5PUA' $aAns @('', '')) } $akRc.Master $akSt).Why,
    (Test-ChatqAskAnswer $mineReq @{ raw = (& $akSealAlert 'mnopqrstuv' $mineReq.Digest $aAns @('', '') ([DateTimeOffset]::UtcNow.AddHours(-2).ToUnixTimeMilliseconds())) } $akRc.Master $akSt).Why,
    (Test-ChatqAskAnswer $mineReq @{ raw = (& $akSealAlert 'mnopqrstuv' $mineReq.Digest $aAns @('', '') 0 $fixed) } $akRc.Master $akSt).Why,
    (Test-ChatqAskAnswer $mineReq @{ raw = (& $akSealAlert 'mnopqrstuv' $mineReq.Digest $aAns @('', '') 0 $fixed) } $akRc.Master $akSt).Why,
    (Test-ChatqAskAnswer $mineReq @{ raw = '{"act":"answer","rid":"mnopqrstuv"}' } $akRc.Master $akSt).Why,
    (Test-ChatqAskAnswer $mineReq @{ raw = (& $akSealAlert 'mnopqrstuv' $mineReq.Digest $aAns @('', '') -Key (ConvertTo-ChatqB64Url (New-ChatqRandomBytes 32))) } $akRc.Master $akSt).Why,
    (Test-ChatqAskAnswer $mineReq @{ raw = (& $akSealAlert 'mnopqrstuv' $mineReq.Digest @(@(5), @(0)) @('', '')) } $akRc.Master $akSt).Why,
    (Test-ChatqAskAnswer $mineReq @{ raw = (& $akSealAlert 'mnopqrstuv' $mineReq.Digest $aAns @('', '') -Act 'permit') } $akRc.Master $akSt).Why
)
Check 'refused: another question''s rid, a digest not its own, sent outside its time, a nonce twice (the first of the two is taken), unsealed, sealed under another key, an option not there, another act' (
    $refused[0] -like 'another question*' -and $refused[1] -like '*changed*' -and $refused[2] -like '*outside*' -and -not $refused[3] -and $refused[4] -like '*nonce*' -and
    $refused[5] -like 'not sealed*' -and $refused[6] -like 'not sealed*mac*' -and $refused[7] -like '*not there*' -and $refused[8] -like 'act permit*') ($refused -join ' | ')

# the page's own answers, sealed by the page (tests/fixtures/ask-vector.json,
# made by tests/fixtures/make-ask-vector.js; tests/board-page-check.js holds
# the page to the same file)
$av = [System.IO.File]::ReadAllText((Join-Path (Join-Path $here 'fixtures') 'ask-vector.json'), $utf8) | ConvertFrom-Json
$avAt = [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$av.ts).LocalDateTime
$avQs = @(ConvertTo-ChatqAskQuestions ([ordered]@{ questions = @((& $akQ 'Q one' 'One' @('A', 'B')), (& $akQ 'Q two' 'Two' @('X', 'Y', 'Z') -Multi)) }))
$avReq = @{ Rid = $av.rid; Digest = $av.qh; Questions = $avQs; At = $avAt.AddMinutes(-1); Until = $avAt.AddMinutes(30) }
$avMaster = ConvertFrom-ChatqB64Url $av.master
$avSt = @{ Nonces = @{} }
$avA = Test-ChatqAskAnswer $avReq @{ raw = $av.alertMessage } $avMaster $avSt
$avSt = @{ Nonces = @{} }
$avB = Test-ChatqAskAnswer $avReq @{ raw = $av.composeMessage } $avMaster $avSt
Check 'the page''s vector: both of its sealed answers open here - from an alert and from the board - into the same answers, the Other text''s Hangul intact' ($avA.Ok -and $avB.Ok -and
    $avA.Answers['Q one'] -ceq 'A' -and $avA.Answers['Q two'] -ceq ('Y, Z, free text ' + $hangul) -and $avB.Answers['Q two'] -ceq $avA.Answers['Q two']) "$($avA.Why) / $($avB.Why)"

# --- the request, as the board and the watcher see it --------------------------------------
$script:ChatqAskAliveSeam = { param($Req) [string]$Req.rid -ne 'deadhookaa' }
New-ChatqDir $script:ChatqAskDir
$pH = & $akWrite 7 @((& $akCall 'toolu_askheld' @($qLog, $qReach)))
$idH = & $akIdOf 7
$callRaw = (@($qLog, $qReach) | ConvertTo-Json -Compress -Depth 10)
$akReq = {
    param([string]$Rid, [string]$State = 'open', [string]$Tid = 'toolu_askheld', [string]$Raw = $callRaw, [int]$Min = 60, [hashtable]$More, [datetime]$At = (Get-Date))
    $o = [ordered]@{ v = 1; rid = $Rid; state = $State; why = $null; session = $idH; cwd = $akProj; mode = 'default'; questionsRaw = $Raw; toolUseId = $Tid
        qh = (Get-ChatqAskDigest $Rid $idH $Raw); at = $At.ToUniversalTime().ToString('o'); until = $At.AddMinutes($Min).ToUniversalTime().ToString('o'); hookPid = $PID; cliPid = 1; changedAt = (Get-ChatqStamp) }
    if ($More) { foreach ($k in $More.Keys) { $o[$k] = $More[$k] } }
    Save-ChatqJson (Join-Path $script:ChatqAskDir "$Rid.req.json") $o
}
$viewOf = { $script:ChatqAskCache = @{}; Get-ChatqAskView $idH $pH }
$vNone = & $viewOf
& $akReq 'heldaaaaaa'
$vCan = & $viewOf
Check 'no request for it: can not, hook; one open, its hook alive: can - the rid, the digest made again, until' ($vNone.can -eq $false -and $vNone.why -eq 'hook' -and
    $vCan.can -eq $true -and $vCan.rid -eq 'heldaaaaaa' -and $vCan.qh -eq (Get-ChatqAskDigest 'heldaaaaaa' $idH $callRaw) -and $vCan.until) "$($vNone | ConvertTo-Json -Compress -Depth 2) / $($vCan.why)"
& $akReq 'deadhookaa' -At (Get-Date).AddSeconds(5)
$vDead = & $viewOf
& $akReq 'modeaaaaaa' 'declined' -At (Get-Date).AddSeconds(10) -More @{ why = 'mode'; mode = 'bypassPermissions' }
$vMode = & $viewOf
Check 'the newest request decides: its hook dead - late, with until; declined for the mode - mode, the chat''s and the cap' ($vDead.can -eq $false -and $vDead.why -eq 'late' -and $vDead.until -and
    $vMode.why -eq 'mode' -and $vMode.mode -eq 'bypassPermissions' -and $vMode.cap -eq 'acceptEdits') "$($vDead.why) / $($vMode | ConvertTo-Json -Compress -Depth 2)"
Remove-Item -LiteralPath (Join-Path $script:ChatqAskDir 'modeaaaaaa.req.json'), (Join-Path $script:ChatqAskDir 'deadhookaa.req.json') -Force
$otherRaw = (@($qReach, $qLog) | ConvertTo-Json -Compress -Depth 10)
& $akReq 'otherqsaaa' -Raw $otherRaw -At (Get-Date).AddSeconds(20)
& $akReq 'othertidaa' -Tid 'toolu_other' -At (Get-Date).AddSeconds(20)
$vOther = & $viewOf
Check 'a request with other questions, or another call''s id, is never the question''s: the open one stands' ($vOther.can -eq $true -and $vOther.rid -eq 'heldaaaaaa') "$($vOther.rid) $($vOther.why)"
Remove-Item -LiteralPath (Join-Path $script:ChatqAskDir 'otherqsaaa.req.json'), (Join-Path $script:ChatqAskDir 'othertidaa.req.json') -Force
$cfg = Get-ChatqConfig; $cfg.ask.on = $false; Save-ChatqJson $script:ChatqConfigPath $cfg
$vOff = & $viewOf
$cfg = Get-ChatqConfig; $cfg.ask.on = $true; Save-ChatqJson $script:ChatqConfigPath $cfg
Check 'answers from the phone off: can not, off' ($vOff.can -eq $false -and $vOff.why -eq 'off') "$($vOff.why)"

# --- the watcher: the phone's answer relayed, and the refusals ------------------------------
$akRelay = { param($Rid, $A = @(@(0), @(1)), $O = @('', ''), $Qh, $Sid = $idH, $Tp = $pH)
    if (-not $Qh) { $Qh = Get-ChatqAskDigest $Rid $idH $callRaw }
    $script:ChatqAskCache = @{}
    Invoke-ChatqAskReply ([pscustomobject]@{ act = 'answer'; rid = $Rid; qh = $Qh; a = $A; o = $O }) $Sid $Tp 'sealed-message-here' 'alert' $akRc 'Feed test' }
$rOk = & $akRelay 'heldaaaaaa'
$ansH = Read-ChatqJson (Join-Path $script:ChatqAskDir 'heldaaaaaa.ans.json')
Check 'an answer that checks out: dropped beside its request as posted, for the hook, and said - the chat and "unless answered at the PC first"' ($rOk.Ok -and
    $ansH.raw -eq 'sealed-message-here' -and $ansH.via -eq 'alert' -and $rOk.Say -like 'sent your answer to Feed test - it goes on, unless it was answered at the PC first' -and
    $script:ChatqAskSent['heldaaaaaa'].ToolUseId -eq 'toolu_askheld') "$($rOk.Say)"
Remove-Item -LiteralPath (Join-Path $script:ChatqAskDir 'heldaaaaaa.ans.json') -Force
& $akReq 'pcaaaaaaaa' 'pc'
& $akReq 'answeredaa' 'answered' -More @{ answeredAt = (Get-ChatqStamp) }
& $akReq 'timeoutaaa' 'timeout'
& $akReq 'deadhookaa'
& $akReq 'pastaaaaaa' -Min -1
$says = @(
    (& $akRelay 'no-such-ri').Say, (& $akRelay 'nosuchridx').Say, (& $akRelay 'heldaaaaaa' -Sid 'another-session').Say, (& $akRelay 'pcaaaaaaaa').Say, (& $akRelay 'answeredaa').Say,
    (& $akRelay 'timeoutaaa').Say, (& $akRelay 'deadhookaa').Say, (& $akRelay 'pastaaaaaa').Say, (& $akRelay 'heldaaaaaa' -Qh 'QUJDREVGR0hJSktMTU5PUA').Say, (& $akRelay 'heldaaaaaa' -A @(@(0), @())).Say,
    (& $akRelay 'heldaaaaaa' -Tp $pB).Say
)
Check 'refused, each said: no such request, another chat''s, answered at the PC, answered from the phone, too late (timed out, its hook gone, past its time), a changed digest, a question unanswered, the chat not waiting on it' (
    $says[0] -like 'that question is no longer held*' -and $says[1] -like 'that question is no longer held*' -and $says[2] -like 'that question is no longer held*' -and
    $says[3] -eq 'already answered at the PC' -and $says[4] -like 'already answered - from the phone at *' -and $says[5] -like 'too late*' -and $says[6] -like 'too late*' -and
    $says[7] -like 'too late*' -and $says[8] -like '*changed after it was shown*' -and $says[9] -like 'answer every question*' -and $says[10] -eq 'that chat is not waiting on that question any more') ($says -join ' | ')
Check 'a request whose hook was found gone is marked so' ((Read-ChatqJson (Join-Path $script:ChatqAskDir 'deadhookaa.req.json')).state -eq 'gone') ''
$cfg = Get-ChatqConfig; $cfg.ask.on = $false; Save-ChatqJson $script:ChatqConfigPath $cfg
$sOff = (& $akRelay 'heldaaaaaa').Say
$cfg = Get-ChatqConfig; $cfg.ask.on = $true; Save-ChatqJson $script:ChatqConfigPath $cfg
Check 'answers from the phone off: nothing answered, and how to turn them on' ($sOff -like 'nothing answered*chatnotify -Ask on*') $sOff

# the alert's act and the board's act reach it
$entry = @{ sessionId = $idH; path = $pH; cwd = $akProj; title = 'Feed test'; live = $true; provider = 'claude' }
$script:ChatqAskSent = @{}
$ir = Invoke-ChatqReply ([pscustomobject]@{ act = 'answer'; text = ''; rid = 'heldaaaaaa'; qh = $vCan.qh; a = @(@(0), @(1)); o = @('', '') }) $entry 'askalertzz' $akRc -Raw 'the raw one'
Check 'from an alert: act answer relayed, the raw message kept for the hook, the push says it' ($ir.Act -eq 'answer' -and $ir.Feedback -like 'sent your answer to Feed test*' -and
    (Read-ChatqJson (Join-Path $script:ChatqAskDir 'heldaaaaaa.ans.json')).raw -eq 'the raw one') "$($ir.Feedback)"
Remove-Item -LiteralPath (Join-Path $script:ChatqAskDir 'heldaaaaaa.ans.json') -Force
$icr = Invoke-ChatqCompose ([pscustomobject]@{ act = 'answer'; h = 'aaaaaa'; id = $idH.Substring(0, 8); rid = 'heldaaaaaa'; qh = $vCan.qh; a = @(@(0), @(1)); o = @('', '') }) @{ kind = 'chat'; sessionId = $idH; provider = 'claude'; cwd = $akProj; title = 'Feed test'; home = $null } -Cid 'klmnopqrst' -Rc $akRc -Raw 'the board one'
Check 'from the board: act answer on the chat''s handle, the transcript found from the chat, the ack says it' ($icr.Act -eq 'answer' -and $icr.Ok -and
    (Read-ChatqJson (Join-Path $script:ChatqAskDir 'heldaaaaaa.ans.json')).raw -eq 'the board one' -and $script:ChatqComposeActs['answer'].Kind -eq 'chat') "$($icr.Say)"

# --- did it land ----------------------------------------------------------------------------
$landOf = { param($Tid, $Answers) & $akResult $Tid | ForEach-Object { $o = $_ | ConvertFrom-Json; $o | Add-Member -NotePropertyName toolUseResult -NotePropertyValue ([pscustomobject]@{ questions = @(); answers = $Answers }) -Force; $o | ConvertTo-Json -Compress -Depth 8 } }
$script:AkJoins = [System.Collections.Generic.List[string]]::new()
$script:ChatqJoinSeam = { param($u) $script:AkJoins.Add($u); $null }
$mk = { param($n, [string]$Tid, [switch]$NoLine, $Answers, [switch]$Plain)
    $lines = @((& $akCall $Tid @($qLog)))
    if (-not $NoLine) { $lines += $(if ($Plain) { & $akResult $Tid } else { & $landOf $Tid $Answers }) }
    & $akWrite $n $lines }
$sent = [ordered]@{ ($qLog.question) = 'Just delete it' }
$pL1 = & $mk 11 'toolu_l1' -Answers ([pscustomobject]@{ ($qLog.question) = 'Just delete it' })
$pL2 = & $mk 12 'toolu_l2' -NoLine
$pL3 = & $mk 13 'toolu_l3' -Plain
$pL4 = & $mk 14 'toolu_l4' -Answers ([pscustomobject]@{ ($qLog.question) = 'Leave it alone' })
$t0 = (Get-Date).AddSeconds(-30)
$script:ChatqAskSent = @{
    l1aaaaaaaa = @{ Rid = 'l1aaaaaaaa'; At = $t0; ToolUseId = 'toolu_l1'; Answers = $sent; Transcript = $pL1; SessionId = (& $akIdOf 11); Title = 'One' }
    l2aaaaaaaa = @{ Rid = 'l2aaaaaaaa'; At = $t0; ToolUseId = 'toolu_l2'; Answers = $sent; Transcript = $pL2; SessionId = (& $akIdOf 12); Title = 'Two' }
    l3aaaaaaaa = @{ Rid = 'l3aaaaaaaa'; At = $t0; ToolUseId = 'toolu_l3'; Answers = $sent; Transcript = $pL3; SessionId = (& $akIdOf 13); Title = 'Three' }
    l4aaaaaaaa = @{ Rid = 'l4aaaaaaaa'; At = $t0; ToolUseId = 'toolu_l4'; Answers = $sent; Transcript = $pL4; SessionId = (& $akIdOf 14); Title = 'Four' }
    l5aaaaaaaa = @{ Rid = 'l5aaaaaaaa'; At = (Get-Date); ToolUseId = 'toolu_l1'; Answers = $sent; Transcript = $pL1; SessionId = (& $akIdOf 11); Title = 'Soon' }
}
$landed = Test-ChatqAskLanded
$pushText = @($script:AkJoins | ForEach-Object { $q = @{}; foreach ($p in ($_.Substring($_.IndexOf('?') + 1) -split '&')) { $k, $v = $p -split '=', 2; $q[$k] = [uri]::UnescapeDataString($v) }; $q['text'] }) -join ' | '
Check 'landed: its answers in the transcript - quiet; none yet - "did not take", pushed; no answers - "went on without", pushed; other answers - the PC''s won, quiet; under 20 s - not yet looked at' (
    $landed['l1aaaaaaaa'] -eq 'landed' -and $landed['l2aaaaaaaa'] -eq 'not taken' -and $landed['l3aaaaaaaa'] -eq 'dropped' -and $landed['l4aaaaaaaa'] -eq 'pc first' -and
    -not $landed.ContainsKey('l5aaaaaaaa') -and $script:ChatqAskSent.ContainsKey('l5aaaaaaaa') -and $script:AkJoins.Count -eq 2 -and $pushText -like '*Two did not take the answer*' -and
    $pushText -like '*Three went on without your answer*' -and (Get-ChatqAskMissed)) "$($landed | ConvertTo-Json -Compress) / $pushText"
$script:ChatqAskSent = @{}
# the hook held the answer back itself: said as that, not as the CLI failing
Remove-Item -LiteralPath (Join-Path $script:ChatqAskDir 'missed.json') -Force -EA SilentlyContinue
& $akReq 'l6aaaaaaaa' 'timeout'
$script:AkJoins.Clear()
$script:ChatqAskSent = @{ l6aaaaaaaa = @{ Rid = 'l6aaaaaaaa'; At = $t0; ToolUseId = 'toolu_l2'; Answers = $sent; Transcript = $pL2; SessionId = (& $akIdOf 12); Title = 'Six' } }
$held6 = Test-ChatqAskLanded
Check 'no tool_result, but the hook''s request says it timed out: pushed as not answered from the phone, and no "did not land" in the status' ($held6['l6aaaaaaaa'] -eq 'held back (timeout)' -and
    $script:AkJoins.Count -eq 1 -and -not (Get-ChatqAskMissed)) "$($held6 | ConvertTo-Json -Compress)"
$script:ChatqAskSent = @{}

# --- tidying data/ask ------------------------------------------------------------------------
& $akReq 'oldaaaaaaa' 'pc' -At (Get-Date).AddHours(-3) -Min 30 -More @{ changedAt = (Get-Date).AddHours(-2).ToUniversalTime().ToString('o') }
& $akReq 'newaaaaaaa' 'pc' -At (Get-Date).AddMinutes(-10) -Min 30
& $akReq 'deadhookaa' -At (Get-Date).AddMinutes(-1)
& $akReq 'overaaaaaa' -At (Get-Date).AddMinutes(-40) -Min 30
Remove-ChatqAskLeftovers
$left = @{}; foreach ($q in @(Get-ChatqAskRequests)) { $left[$q.rid] = $q.state }
Check 'tidying: an hour past its time and change, gone; a recent one kept; an open one whose hook is gone marked gone, one past its time timeout - neither deleted' (
    -not $left.ContainsKey('oldaaaaaaa') -and $left['newaaaaaaa'] -eq 'pc' -and $left['deadhookaa'] -eq 'gone' -and $left['overaaaaaa'] -eq 'timeout') "$($left | ConvertTo-Json -Compress)"

# --- liveness by the lock (M8, section 3) ----------------------------------------------------------
# the seam off: the lock is read for real. hookPid is a pid nobody has, so only
# the lock can make a request alive
$script:ChatqAskAliveSeam = $null
$akLock = { param($Rid) [System.IO.FileStream]::new((Join-Path $script:ChatqAskDir "$Rid.lock"), [System.IO.FileMode]::OpenOrCreate, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None, 1, [System.IO.FileOptions]::DeleteOnClose) }
$akLockReq = { param($Rid, [datetime]$At = (Get-Date), [hashtable]$More = @{}) & $akReq $Rid -At $At -More (@{ lock = $true; hookPid = 2147483000 } + $More) }
$lkReq = Join-Path $script:ChatqAskDir 'lockedaaaa.lock'
& $akLockReq 'lockedaaaa' (Get-Date).AddMinutes(2)
$lkReqObj = { @(Get-ChatqAskRequests) | Where-Object { $_.rid -eq 'lockedaaaa' } }
$lkNoFile = Test-ChatqAskHookAlive (& $lkReqObj)
$lkFs = & $akLock 'lockedaaaa'
$lkHeld = Test-ChatqAskHookAlive (& $lkReqObj)
$lkView = & $viewOf
$lkRelay = & $akRelay 'lockedaaaa'
Remove-Item -LiteralPath (Join-Path $script:ChatqAskDir 'lockedaaaa.ans.json') -Force -EA SilentlyContinue
$script:ChatqAskSent = @{}
Remove-ChatqAskLeftovers
$lkKept = (& $lkReqObj).state
Check 'a request with lock: no lock file - dead at once; the lock held - alive, whatever the pid: the open count''s test, the board''s can (and its rid), the relay, and the tidying (stays open) all read it alive' (
    -not $lkNoFile -and $lkHeld -and $lkView.can -eq $true -and $lkView.rid -eq 'lockedaaaa' -and $lkRelay.Ok -and $lkKept -eq 'open') "$lkNoFile $lkHeld $($lkView.can) $($lkView.rid) $($lkRelay.Ok) $lkKept"
$lkFs.Dispose()
$lkGone = Test-ChatqAskHookAlive (& $lkReqObj)
$lkDead = (& $viewOf)
Remove-ChatqAskLeftovers
Check 'the hook ends (the lock lets go, and delete-on-close takes the file): dead at once - the board says late, the tidying marks it gone' (
    -not $lkGone -and -not (Test-Path -LiteralPath $lkReq) -and $lkDead.can -eq $false -and $lkDead.why -eq 'late' -and (& $lkReqObj).state -eq 'gone') "$lkGone $($lkDead.why) $((& $lkReqObj).state)"
# a hook from before the lock: the process match, as it was - a pid that is no
# process is dead, and a live PowerShell that is not an ask-hook is dead too
& $akReq 'oldhookaaa' -At (Get-Date).AddMinutes(3) -More @{ hookPid = 2147483000 }
& $akReq 'oldhookbbb' -At (Get-Date).AddMinutes(3)
$lkOld = @(Test-ChatqAskHookAlive (@(Get-ChatqAskRequests) | Where-Object { $_.rid -eq 'oldhookaaa' }), Test-ChatqAskHookAlive (@(Get-ChatqAskRequests) | Where-Object { $_.rid -eq 'oldhookbbb' }))
Check 'a request without lock is read by its process as before: no such pid dead; a PowerShell that is not an ask-hook dead' (-not $lkOld[0] -and -not $lkOld[1]) ($lkOld -join ' ')
# ... and a live one reads alive: a PowerShell whose command line has ask-hook.ps1, and
# an image named chatqd whose command line has ' ask-hook ' (a copy of powershell.exe)
$lkPs = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$lkCopyDir = Join-Path $script:ChatqData 'lockless-test'
New-ChatqDir $lkCopyDir
Copy-Item -LiteralPath $lkPs -Destination (Join-Path $lkCopyDir 'chatqd.exe') -Force
$lkP1 = Start-Process -FilePath $lkPs -ArgumentList '-NoProfile', '-Command', '"Start-Sleep 60 #ask-hook.ps1"' -PassThru -WindowStyle Hidden
$lkP2 = Start-Process -FilePath (Join-Path $lkCopyDir 'chatqd.exe') -ArgumentList '-NoProfile', '-Command', '"Start-Sleep 60;#"', 'ask-hook', 'x' -PassThru -WindowStyle Hidden
$lkP3 = Start-Process -FilePath $lkPs -ArgumentList '-NoProfile', '-Command', '"Start-Sleep 60"' -PassThru -WindowStyle Hidden
Start-Sleep -Milliseconds 800
& $akReq 'liveps' -At $lkP1.StartTime -More @{ hookPid = $lkP1.Id }
& $akReq 'livechatqd' -At $lkP2.StartTime -More @{ hookPid = $lkP2.Id }
& $akReq 'notahook' -At $lkP3.StartTime -More @{ hookPid = $lkP3.Id }
$lkLess = @('liveps', 'livechatqd', 'notahook' | ForEach-Object { $rid = $_; [bool](Test-ChatqAskHookAlive (@(Get-ChatqAskRequests) | Where-Object { $_.rid -eq $rid })) })
Stop-Process -Id $lkP1.Id, $lkP2.Id, $lkP3.Id -Force -EA SilentlyContinue
Remove-Item -LiteralPath $lkCopyDir -Recurse -Force -EA SilentlyContinue
Check 'a request without lock, its hook live: a PowerShell running ask-hook.ps1 alive; an image named chatqd with " ask-hook " alive; a PowerShell that is not an ask-hook dead' ($lkLess[0] -and $lkLess[1] -and -not $lkLess[2]) ($lkLess -join ' ')
# a stale lock goes with its request, a lock a live hook holds stays with its own
& $akReq 'stalelockaa' 'pc' -At (Get-Date).AddHours(-3) -Min 30 -More @{ changedAt = (Get-Date).AddHours(-2).ToUniversalTime().ToString('o') }
[System.IO.File]::WriteAllText((Join-Path $script:ChatqAskDir 'stalelockaa.lock'), '')
Remove-ChatqAskLeftovers
Check 'tidying: an old request''s stale lock file is deleted with it' (-not (Test-Path -LiteralPath (Join-Path $script:ChatqAskDir 'stalelockaa.req.json')) -and -not (Test-Path -LiteralPath (Join-Path $script:ChatqAskDir 'stalelockaa.lock'))) ''
Remove-Item -LiteralPath $script:ChatqAskDir -Recurse -Force -EA SilentlyContinue

# --- the hook, a real child ------------------------------------------------------------------
# claude played by a node that idles; its registry entry in the sandbox's
# config dir; the hook started as the plugin starts it, its stdin behind a BOM
$fakeClaude = Start-Process -FilePath (Get-Command node).Source -ArgumentList '-e', 'setInterval(function(){},1000)' -PassThru -WindowStyle Hidden
$idK = & $akIdOf 20
$pK = & $akWrite 20 @((& $akCall 'toolu_askhook' @($qLog, $qReach)))
New-ChatqDir (Join-Path $claudeHome 'sessions')
$regK = Join-Path (Join-Path $claudeHome 'sessions') "$($fakeClaude.Id).json"
$akReg = { param([string]$Ep = 'claude-vscode', [string]$Ver = '2.1.283')
    Save-ChatqJson $regK ([ordered]@{ pid = $fakeClaude.Id; sessionId = $idK; cwd = $akProj; startedAt = [DateTimeOffset]::new($fakeClaude.StartTime).ToUnixTimeMilliseconds()
            procStart = [string]$fakeClaude.StartTime.ToFileTimeUtc(); version = $Ver; kind = 'interactive'; entrypoint = $Ep; status = 'waiting'; waitingFor = 'input needed' }) }
& $akReg
$hookIn = { param([string]$Mode = 'default')
    ([ordered]@{ session_id = $idK; transcript_path = $pK; cwd = $akProj; permission_mode = $Mode; hook_event_name = 'PermissionRequest'; tool_name = 'AskUserQuestion'
        tool_input = [ordered]@{ questions = @($qLog, $qReach) } } | ConvertTo-Json -Compress -Depth 10) }
$runHook = {
    # -Wrapper: the hook as the plugin starts it under Git Bash (native/SPEC.md 5.5.3),
    # in place of the PowerShell hook started directly
    param([string]$In, [string]$Wrapper, [string]$Bash, [hashtable]$Env = @{})
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    if ($Wrapper) {
        $psi.FileName = $Bash
        $psi.Arguments = '-c "' + $Wrapper.Replace('"', '\"') + '"'
    }
    else {
        $psi.FileName = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
        $psi.Arguments = '-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + (Join-Path $sb 'tool\src\ask-hook.ps1') + '"'
    }
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    # the hook writes UTF-8 bytes whatever the console's code page: read them so
    $psi.StandardOutputEncoding = $utf8; $psi.StandardErrorEncoding = $utf8
    $psi.EnvironmentVariables['CHATQ_ASK_STEP_MS'] = '100'
    $psi.EnvironmentVariables['CHATQ_ASK_WAIT_SECONDS'] = '60'
    foreach ($k in $Env.Keys) { $psi.EnvironmentVariables[$k] = [string]$Env[$k] }
    $p = [System.Diagnostics.Process]::Start($psi)
    $out = $p.StandardOutput.ReadToEndAsync()
    $err = $p.StandardError.ReadToEndAsync()
    $b = [byte[]](0xEF, 0xBB, 0xBF) + $utf8.GetBytes($In)
    $p.StandardInput.BaseStream.Write($b, 0, $b.Length)
    $p.StandardInput.Close()
    [pscustomobject]@{ P = $p; Out = $out; Err = $err }
}
$waitReq = { param([string]$State = 'open', [int]$Sec = 40)
    $until = (Get-Date).AddSeconds($Sec)
    while ((Get-Date) -lt $until) {
        $q = @(Get-ChatqAskRequests | Where-Object { $_.session -eq $idK -and $_.state -eq $State })[0]
        if ($q -and ($State -ne 'open' -or $q.toolUseId)) { return $q }
        Start-Sleep -Milliseconds 200
    }
    $null }
$h1 = & $runHook (& $hookIn)
$q1 = & $waitReq
$ans1 = & $akSealAlert $q1.rid $q1.qh @(@(2), @(0, 1)) @('', 'the lab too')
Save-ChatqJson (Join-Path $script:ChatqAskDir "$($q1.rid).ans.json") ([ordered]@{ v = 1; rid = $q1.rid; via = 'alert'; raw = $ans1; at = (Get-ChatqStamp) })
$done1 = $h1.P.WaitForExit(20000)
$out1 = if ($done1) { $h1.Out.Result } else { '' }
$d1 = try { $out1 | ConvertFrom-Json } catch { $null }
$rawIn = Get-ChatqJsonRaw (& $hookIn) 'tool_input.questions'
Check 'the hook: its request written with the call it found, and a sealed answer turned into the one decision line - the questions as Claude sent them, the answers, exit 0' (
    $q1 -and $q1.toolUseId -eq 'toolu_askhook' -and $done1 -and $h1.P.ExitCode -eq 0 -and $d1 -and $d1.hookSpecificOutput.decision.behavior -eq 'allow' -and
    $out1.Contains('"questions":' + $rawIn + ',') -and $d1.hookSpecificOutput.decision.updatedInput.answers.($qLog.question) -ceq 'Leave it alone' -and
    $d1.hookSpecificOutput.decision.updatedInput.answers.'Where are the gateways?' -ceq 'Bench, Site fleet, the lab too' -and
    (Read-ChatqJson $q1.Path).state -eq 'answered') "done $done1 out '$out1' err '$(if ($done1) { $h1.Err.Result })' req $($q1 | ConvertTo-Json -Compress)"

# the desk device's key: the hook says it read one, and takes an answer under it
$dvKey = ConvertTo-ChatqB64Url (New-ChatqRandomBytes 32)
$dvSet = { $c = Get-ChatqConfig; Set-ChatqProp $c 'device' ([pscustomobject]@{ on = $true; answerKey = [pscustomobject](Protect-ChatqSecret $dvKey) }); Save-ChatqJson $script:ChatqConfigPath $c }
$dvDrop = { $c = Get-ChatqConfig; $c.PSObject.Properties.Remove('device'); Save-ChatqJson $script:ChatqConfigPath $c }
$dvAnswer = { param($Q, [string]$Key) Save-ChatqJson (Join-Path $script:ChatqAskDir "$($Q.rid).ans.json") ([ordered]@{ v = 1; rid = $Q.rid; via = 'device'; raw = (& $akSealAlert $Q.rid $Q.qh @(@(2), @(0)) @('', '') -Key $Key); at = (Get-ChatqStamp) }) }
Remove-Item -LiteralPath $script:ChatqAskDir -Recurse -Force -EA SilentlyContinue
& $dvSet
$hD = & $runHook (& $hookIn)
$qD = & $waitReq
& $dvAnswer $qD $dvKey
$doneD = $hD.P.WaitForExit(20000)
$outD = if ($doneD) { $hD.Out.Result } else { '' }
Check 'a hook with a device key says deviceKey - one without does not - and takes the answer sealed under it' (
    $qD.deviceKey -eq $true -and -not $q1.PSObject.Properties['deviceKey'] -and $doneD -and $outD -like '*"behavior":"allow"*') "$($qD.deviceKey) done $doneD out '$outD'"
Remove-Item -LiteralPath $script:ChatqAskDir -Recurse -Force -EA SilentlyContinue
$hG = & $runHook (& $hookIn)
$qG = & $waitReq
& $dvDrop
Start-Sleep -Seconds 12   # the hook looks at the config every 10 s
& $dvAnswer $qG $dvKey
Start-Sleep -Seconds 2
$upG = -not $hG.P.HasExited
$badG = (Read-ChatqJson $qG.Path).badAnswer
& $dvAnswer $qG $akKey
$doneG = $hG.P.WaitForExit(20000)
Check 'a device key that goes while the hook waits is only dropped: its answer not taken, the phone''s still is' (
    $upG -and $badG -and $doneG -and $hG.Out.Result -like '*"behavior":"allow"*') "up $upG bad '$badG' done $doneG"

Remove-Item -LiteralPath $script:ChatqAskDir -Recurse -Force -EA SilentlyContinue
$h2 = & $runHook (& $hookIn)
$q2 = & $waitReq
Save-ChatqJson (Join-Path $script:ChatqAskDir "$($q2.rid).ans.json") ([ordered]@{ v = 1; rid = $q2.rid; via = 'alert'; raw = '{"act":"answer"}'; at = (Get-ChatqStamp) })
Start-Sleep -Seconds 2
$stillUp = -not $h2.P.HasExited
$lkKeys = @((Read-ChatqJson $q2.Path).PSObject.Properties.Name)
$lkLive = Test-ChatqLockHeld (Join-Path $script:ChatqAskDir "$($q2.rid).lock")
$lkAlive = Test-ChatqAskHookAlive (Read-ChatqJson $q2.Path)
# the gate's open count reads the lock too: with room for one, the held request makes it busy
$lkCfg = Get-ChatqConfig; $lkCfg.ask | Add-Member -NotePropertyName maxOpen -NotePropertyValue 1 -Force
$lkGate = Test-ChatqAskGates (ConvertFrom-ChatqAskJson (& $hookIn)) (Get-ChatqJsonRaw (& $hookIn) 'tool_input.questions') $lkCfg $claudeHome
[System.IO.File]::AppendAllText($pK, (& $akResult 'toolu_askhook') + "`n", $utf8)
$done2 = $h2.P.WaitForExit(20000)
Check 'the waiting hook holds <rid>.lock and its request says lock, just before changedAt: alive by the lock; once it ends the lock file is gone' ($lkLive -and $lkAlive -and
    $lkKeys[$lkKeys.IndexOf('changedAt') - 1] -eq 'lock' -and $lkGate.Why -eq 'busy' -and $done2 -and -not (Test-Path -LiteralPath (Join-Path $script:ChatqAskDir "$($q2.rid).lock"))) "$($lkKeys -join ',') $lkLive $lkAlive"
Check 'a forged answer changes nothing - the hook keeps waiting; answered at the PC, it goes without a word' ($q2 -and $stillUp -and $done2 -and $h2.P.ExitCode -eq 0 -and
    $h2.Out.Result -eq '' -and (Read-ChatqJson $q2.Path).state -eq 'pc' -and (Read-ChatqJson $q2.Path).badAnswer) "up $stillUp done $done2 out '$(if ($done2) { $h2.Out.Result })' $((Read-ChatqJson $q2.Path) | ConvertTo-Json -Compress)"

Remove-Item -LiteralPath $script:ChatqAskDir -Recurse -Force -EA SilentlyContinue
$pK = & $akWrite 20 @((& $akCall 'toolu_askhook' @($qLog, $qReach)))
$h3 = & $runHook (& $hookIn 'bypassPermissions')
$done3 = $h3.P.WaitForExit(30000)
$q3 = @(Get-ChatqAskRequests)[0]
& $akReg -Ep 'claude-cli'
$h4 = & $runHook (& $hookIn)
$done4 = $h4.P.WaitForExit(30000)
$q4 = @(Get-ChatqAskRequests | Where-Object { $_.why -eq 'term' })[0]
& $akReg
Check 'gates: a chat above the phone''s mode cap, or in a terminal - declined, said to the page, no output, exit 0' ($done3 -and $h3.Out.Result -eq '' -and $h3.P.ExitCode -eq 0 -and
    $q3.state -eq 'declined' -and $q3.why -eq 'mode' -and $q3.mode -eq 'bypassPermissions' -and $done4 -and $h4.Out.Result -eq '' -and $q4.state -eq 'declined') "$($q3 | ConvertTo-Json -Compress) / $($q4.why)"
Remove-Item -LiteralPath $script:ChatqAskDir -Recurse -Force -EA SilentlyContinue
$cfg = Get-ChatqConfig; $cfg.ask.on = $false; Save-ChatqJson $script:ChatqConfigPath $cfg
$h5 = & $runHook (& $hookIn)
$done5 = $h5.P.WaitForExit(30000)
$cfg = Get-ChatqConfig; $cfg.ask.on = $true; Save-ChatqJson $script:ChatqConfigPath $cfg
Check 'answers from the phone off: the hook writes nothing and says nothing' ($done5 -and $h5.Out.Result -eq '' -and $h5.P.ExitCode -eq 0 -and -not @(Get-ChatqAskRequests).Count) ''

# --- the native hook: the same stdin to both hooks, a diff of what each printed and wrote ------
# TESTING.md "Permissions and questions": `chatqd ask-hook` started through the wrapper of native/SPEC.md 5.5.3 (under Git Bash, as
# Claude Code starts a hook) beside ask-hook.ps1, every case run twice. What is compared: stdout's
# bytes, the exit code, the request file with rid, qh and the stamps masked, and the ask.log lines
# with the stamp and the pid masked. Skipped without a chatqd built for this version.
$akExe = Get-RealChatqd
$akBash = @($env:CHATQ_BASH, 'C:\Program Files\Git\bin\bash.exe', 'C:\Program Files (x86)\Git\bin\bash.exe') | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
$akNativeOk = $false
if ($script:ChatqIsWindows -and $akBash -and (Test-Path -LiteralPath $akExe)) {
    # the build says whether it is this version's: its `version` exits 0 over the sandbox's loader
    $akPsi = New-Object System.Diagnostics.ProcessStartInfo
    $akPsi.FileName = $akExe; $akPsi.Arguments = 'version --root "' + $script:ChatRoot + '"'
    $akPsi.UseShellExecute = $false; $akPsi.CreateNoWindow = $true
    $akVp = [System.Diagnostics.Process]::Start($akPsi)
    $akNativeOk = $akVp.WaitForExit(15000) -and $akVp.ExitCode -eq 0
}
if (-not $akNativeOk) {
    Write-Host "  skip  the native ask hook's twin: no chatqd for this version at $akExe (cargo build --release, TESTING.md; native\target\release or native\target\x86_64-pc-windows-msvc\release), or no Git Bash" -ForegroundColor Yellow
}
else {
    $akSq = { param([string]$s) "'" + $s.Replace('\', '/').Replace("'", "'\''") + "'" }
    $akPsLine = if (Get-Command Get-ChatqAskHookPsLine -EA SilentlyContinue) { Get-ChatqAskHookPsLine } else { Get-ChatqAskHookCommand }
    $akWrap = { param([string]$Exe) "[ -x $(& $akSq $Exe) ] && exec $(& $akSq $Exe) ask-hook --root $(& $akSq $script:ChatRoot); exec $akPsLine" }
    $akLogPath = Join-Path (Join-Path $script:ChatqData 'logs') 'ask.log'
    $akMaskReq = { param([string]$t)
        $t = [regex]::Replace($t, '"(rid|qh|at|until|changedAt|answeredAt)":(\s*)"[^"]*"', '"$1":$2"X"')
        $t = [regex]::Replace($t, '"cliStart":(\s*)"[^"]*"', '"cliStart":$1"X"')
        $t = [regex]::Replace($t, '"cliPid":(\s*)\d+', '"cliPid":${1}0')
        [regex]::Replace($t, '"hookPid":(\s*)\d+', '"hookPid":${1}0') }
    $akSnap = { param($h, [bool]$Done)
        $reqs = @(Get-ChildItem -LiteralPath $script:ChatqAskDir -Filter '*.req.json' -File -EA SilentlyContinue | Where-Object { $script:akSeeded -notcontains ($_.Name -replace '\.req\.json$', '') })
        $rid = if ($reqs) { [string](Read-ChatqJson $reqs[0].FullName).rid } else { '' }
        $texts = @(foreach ($f in $reqs) { & $akMaskReq ([System.IO.File]::ReadAllText($f.FullName, $utf8)) })
        $log = @(if (Test-Path -LiteralPath $akLogPath) { foreach ($l in [System.IO.File]::ReadAllLines($akLogPath, $utf8)) {
                    $l = ($l -replace '^\S+  \[\d+\] ', 'T [P] ') -replace 'until \d\d:\d\d$', 'until HH:MM'
                    if ($rid) { $l = $l.Replace($rid, 'RID') }
                    $l } })
        $out = if ($Done) { $h.Out.Result } else { '' }
        $code = if ($Done) { $h.P.ExitCode } else { 'running' }
        [pscustomobject]@{ Out = $out; Code = $code; Req = $texts; Log = $log; Text = "out: $out`nexit: $code`n" + ($texts -join "`n--`n") + "`n" + ($log -join "`n") }
    }
    $akPutAns = { param($q, [string]$Raw) Save-ChatqJson (Join-Path $script:ChatqAskDir "$($q.rid).ans.json") ([ordered]@{ v = 1; rid = $q.rid; via = 'alert'; raw = $Raw; at = (Get-ChatqStamp) }) }
    $akGood = { param($q) & $akPutAns $q (& $akSealAlert $q.rid $q.qh @(@(2), @(0, 1)) @('', 'the lab too')) }
    # the hook's own request once it is held - its lock field is the proof of that - whatever its call
    $akWaitOpen = { param([string]$State = 'open', [int]$Sec = 40)
        $until = (Get-Date).AddSeconds($Sec)
        while ((Get-Date) -lt $until) {
            $q = @(Get-ChatqAskRequests | Where-Object { $_.session -eq $idK -and $_.state -eq $State -and $script:akSeeded -notcontains $_.rid -and ($State -ne 'open' -or $_.lock) })[0]
            if ($q) { return $q }
            Start-Sleep -Milliseconds 100
        }
        $null }
    $akBase = {
        $script:ChatqAskCache = @{}
        $null = & $akWrite 20 @((& $akCall 'toolu_askhook' @($qLog, $qReach)))
        & $akReg
        $c = Get-ChatqConfig; $c.ask.on = $true; $c.ask.PSObject.Properties.Remove('maxOpen'); Save-ChatqJson $script:ChatqConfigPath $c
    }
    $akTwin = {
        param([string]$Name, [scriptblock]$Prep = {}, [scriptblock]$Drive = {}, [scriptblock]$After = {}, [string]$In = (& $hookIn), [hashtable]$Env = @{},
            [string[]]$Seeded = @(), [scriptblock]$Expect = { $true }, [switch]$MissingExe)
        $script:akSeeded = $Seeded
        $got = @{}
        foreach ($eng in 'ps', 'native') {
            Remove-Item -LiteralPath $script:ChatqAskDir -Recurse -Force -EA SilentlyContinue
            Remove-Item -LiteralPath $akLogPath -Force -EA SilentlyContinue
            & $akBase
            & $Prep
            $h = if ($eng -eq 'ps') { & $runHook $In -Env $Env } else { & $runHook $In -Wrapper (& $akWrap $(if ($MissingExe) { Join-Path $sb 'no-such\chatqd.exe' } else { $akExe })) -Bash $akBash -Env $Env }
            & $Drive $h
            $done = $h.P.WaitForExit(60000)
            if (-not $done) { try { $h.P.Kill() } catch {} }
            & $After
            $got[$eng] = & $akSnap $h $done
        }
        $a = $got['ps']; $b = $got['native']
        Check "the twin, $Name`: both hooks print, exit and write the same, and the case is the one meant" ($a.Text -ceq $b.Text -and [bool](& $Expect $a)) "ps:`n$($a.Text)`nnative:`n$($b.Text)"
    }

    & $akTwin 'a sealed answer' -Drive { $q = & $akWaitOpen; if ($q) { & $akGood $q } } -Expect { param($s)
        $s.Out.Contains('"behavior":"allow"') -and $s.Code -eq 0 -and @($s.Req)[0] -match '"state":\s+"answered"' -and @($s.Req)[0] -match '"lock":\s+true' }
    & $akTwin 'a forged answer, then answered at the PC' -Drive { $q = & $akWaitOpen; if ($q) { & $akPutAns $q '{"act":"answer"}'; Start-Sleep -Seconds 2; [System.IO.File]::AppendAllText($pK, (& $akResult 'toolu_askhook') + "`n", $utf8) } } -Expect { param($s)
        $s.Out -eq '' -and $s.Code -eq 0 -and @($s.Req)[0] -match '"state":\s+"pc"' -and @($s.Req)[0] -match '"badAnswer"' }
    # claude gone: a node of its own for the case, the one registry file
    & $akTwin 'claude gone' -Prep {
        Remove-Item -LiteralPath $regK -Force -EA SilentlyContinue
        $script:akGc = Start-Process -FilePath (Get-Command node).Source -ArgumentList '-e', 'setInterval(function(){},1000)' -PassThru -WindowStyle Hidden
        $script:akGcReg = Join-Path (Join-Path $claudeHome 'sessions') "$($script:akGc.Id).json"
        Save-ChatqJson $script:akGcReg ([ordered]@{ pid = $script:akGc.Id; sessionId = $idK; cwd = $akProj; startedAt = [DateTimeOffset]::new($script:akGc.StartTime).ToUnixTimeMilliseconds()
                procStart = [string]$script:akGc.StartTime.ToFileTimeUtc(); version = '2.1.283'; kind = 'interactive'; entrypoint = 'claude-vscode'; status = 'waiting'; waitingFor = 'input needed' })
    } -Drive { $null = & $akWaitOpen; Stop-Process -Id $script:akGc.Id -Force -EA SilentlyContinue } -After {
        Stop-Process -Id $script:akGc.Id -Force -EA SilentlyContinue
        Remove-Item -LiteralPath $script:akGcReg -Force -EA SilentlyContinue
        & $akReg
    } -Expect { param($s) $s.Out -eq '' -and @($s.Req)[0] -match '"state":\s+"gone"' }
    & $akTwin 'the phone''s time up' -Env @{ CHATQ_ASK_WAIT_SECONDS = 3 } -Expect { param($s) $s.Out -eq '' -and @($s.Req)[0] -match '"state":\s+"timeout"' }
    & $akTwin 'declined for the mode' -In (& $hookIn 'bypassPermissions') -Expect { param($s)
        $s.Out -eq '' -and $s.Code -eq 0 -and @($s.Req)[0] -match '"state":\s+"declined"' -and @($s.Req)[0] -match '"why":\s+"mode"' -and @($s.Req)[0] -match '"mode":\s+"bypassPermissions"' }
    & $akTwin 'declined for a terminal chat' -Prep { & $akReg -Ep 'claude-cli' } -Expect { param($s) @($s.Req)[0] -match '"why":\s+"term"' }
    & $akTwin 'declined for a CLI below 2.1.283, its version in the request' -Prep { & $akReg -Ver '2.1.200' } -Expect { param($s)
        @($s.Req)[0] -match '"why":\s+"cli"' -and @($s.Req)[0] -match '"cli":\s+"2.1.200"' }
    & $akTwin 'answers from the phone off: nothing written, the dialog alone logged' -Prep { $c = Get-ChatqConfig; $c.ask.on = $false; Save-ChatqJson $script:ChatqConfigPath $c } -Expect { param($s)
        $s.Out -eq '' -and -not @($s.Req).Count -and ($s.Log -join "`n") -match 'off: the dialog alone' }
    & $akTwin 'stdin that is no JSON' -In 'this is not json' -Expect { param($s) $s.Out -eq '' -and $s.Code -eq 0 -and -not @($s.Req).Count -and ($s.Log -join "`n") -match 'stdin did not read' }
    # busy: one question held (a lock held by the test) with room for one
    & $akTwin 'declined busy: open at maxOpen' -Seeded @('busyseeded') -Prep {
        $c = Get-ChatqConfig; $c.ask | Add-Member -NotePropertyName maxOpen -NotePropertyValue 1 -Force; Save-ChatqJson $script:ChatqConfigPath $c
        New-ChatqDir $script:ChatqAskDir
        $script:akLockFs = & $akLock 'busyseeded'
        & $akReq 'busyseeded' -At (Get-Date) -More @{ lock = $true; hookPid = 2147483000 }
    } -After { if ($script:akLockFs) { $script:akLockFs.Dispose(); $script:akLockFs = $null } } -Expect { param($s) @($s.Req)[0] -match '"why":\s+"busy"' }
    & $akTwin 'declined busy: 30 in the last hour' -Seeded @(1..30 | ForEach-Object { 'hourseed{0:d2}' -f $_ }) -Prep {
        New-ChatqDir $script:ChatqAskDir
        foreach ($i in 1..30) { & $akReq ('hourseed{0:d2}' -f $i) 'pc' -At (Get-Date).AddMinutes(-5) }
    } -Expect { param($s) @($s.Req)[0] -match '"why":\s+"busy"' }
    & $akTwin 'answers switched off while it waits' -Drive { $q = & $akWaitOpen; Start-Sleep -Milliseconds 300; $c = Get-ChatqConfig; $c.ask.on = $false; Save-ChatqJson $script:ChatqConfigPath $c } -Expect { param($s)
        $s.Out -eq '' -and @($s.Req)[0] -match '"state":\s+"off"' }
    & $akTwin 'its call not in the transcript, then answered' -Prep { $null = & $akWrite 20 @() } -Drive { $q = & $akWaitOpen; if ($q) { & $akGood $q } } -Expect { param($s)
        $s.Out.Contains('"behavior":"allow"') -and @($s.Req)[0] -match '"toolUseId":\s+null' -and ($s.Log -join "`n") -match 'its call not found in the transcript' }
    & $akTwin 'a chatq3c answer that does not verify, then a good one' -Drive {
        $q = & $akWaitOpen
        if ($q) {
            $pl = [ordered]@{ v = 3; act = 'answer'; h = 'aaaaaa'; id = $akId.Substring(0, 8); rid = $q.rid; qh = $q.qh; a = @(@(2), @(0, 1)); o = @('', ''); nonce = (ConvertTo-ChatqB64Url (New-ChatqRandomBytes 16)); ts = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }
            & $akPutAns $q (Protect-ChatqComposeMessage -Key (ConvertTo-ChatqB64Url (New-ChatqRandomBytes 32)) -Cid (New-ChatqRandomName 10) -Payload ($pl | ConvertTo-Json -Compress -Depth 5))
            Start-Sleep -Seconds 1
            & $akGood $q
        }
    } -Expect { param($s) $s.Out.Contains('"behavior":"allow"') -and @($s.Req)[0] -match '"badAnswer":\s+"not sealed by the phone' -and @($s.Req)[0] -match '"state":\s+"answered"' }
    & $akTwin 'a step below 20 ms is read as 1000' -Env @{ CHATQ_ASK_STEP_MS = 5 } -Drive { $q = & $akWaitOpen; if ($q) { & $akGood $q } } -Expect { param($s) $s.Out.Contains('"behavior":"allow"') }
    # the exe gone since the command was written: the wrapper runs the PowerShell hook, which answers
    & $akTwin 'the exe renamed away: the PowerShell hook behind the wrapper answers' -MissingExe -Drive { $q = & $akWaitOpen; if ($q) { & $akGood $q } } -Expect { param($s) $s.Out.Contains('"behavior":"allow"') }
    # the lock goes with the native hook, run alone each time: held while it waits, then gone after
    # it answers, and gone after it is killed
    $script:akSeeded = @()
    foreach ($lkHow in 'answered', 'killed') {
        Remove-Item -LiteralPath $script:ChatqAskDir -Recurse -Force -EA SilentlyContinue
        & $akBase
        $lkH = & $runHook (& $hookIn) -Wrapper (& $akWrap $akExe) -Bash $akBash
        $lkQ = & $akWaitOpen
        $lkPath = if ($lkQ) { Join-Path $script:ChatqAskDir "$($lkQ.rid).lock" } else { '' }
        $lkWas = [bool]$lkQ -and (Test-ChatqLockHeld $lkPath)
        if ($lkQ -and $lkHow -eq 'answered') { & $akGood $lkQ; $null = $lkH.P.WaitForExit(60000) }
        elseif ($lkQ) { Stop-Process -Id ([int]$lkQ.hookPid) -Force -EA SilentlyContinue }
        $lkUntil = (Get-Date).AddSeconds(10)
        while ($lkPath -and (Test-Path -LiteralPath $lkPath) -and (Get-Date) -lt $lkUntil) { Start-Sleep -Milliseconds 100 }
        $lkGone = [bool]$lkPath -and -not (Test-Path -LiteralPath $lkPath) -and -not (Test-ChatqLockHeld $lkPath)
        try { $lkH.P.Kill() } catch {}
        Check "the native hook's lock: held while it waits, gone after it is $lkHow" ($lkWas -and $lkGone) "$lkWas $lkGone"
    }
    $c = Get-ChatqConfig; $c.ask.on = $true; $c.ask.PSObject.Properties.Remove('maxOpen'); Save-ChatqJson $script:ChatqConfigPath $c
    & $akReg
}
Stop-Process -Id $fakeClaude.Id -Force -EA SilentlyContinue
Remove-Item -LiteralPath $regK -Force -EA SilentlyContinue
Remove-Item -LiteralPath $script:ChatqAskDir -Recurse -Force -EA SilentlyContinue

# --- the plugin: installed and removed by Claude Code's CLI ----------------------------------
$script:AkCli = [System.Collections.Generic.List[string]]::new()
$script:AkCliFail = $null
$script:ChatqAskCliSeam = {
    param([string[]]$ArgList)
    $line = $ArgList -join ' '
    $script:AkCli.Add($line)
    if ($script:AkCliFail -and $line -like $script:AkCliFail) { return [pscustomobject]@{ Code = 1; Out = 'Error: no network' } }
    if ($line -eq 'plugin list --json') { return [pscustomobject]@{ Code = 0; Out = $script:AkPlugins } }
    if ($line -eq 'plugin marketplace list --json') { return [pscustomobject]@{ Code = 0; Out = $script:AkMarkets } }
    [pscustomobject]@{ Code = 0; Out = '' }
}
$script:AkPlugins = '[]'; $script:AkMarkets = '[]'
$cfg = Get-ChatqConfig; $cfg.ask.on = $false; Save-ChatqJson $script:ChatqConfigPath $cfg
$sOn = Set-ChatqNotifyConfig @{ Ask = 'on' }
$plugDir = Join-Path $script:ChatqData 'claude-plugin'
$hooksJ = Read-ChatqJson (Join-Path $plugDir 'chatq-ask\hooks\hooks.json')
$cmd = [string]$hooksJ.hooks.PermissionRequest[0].hooks[0].command
# under run-tests.ps1 -Chatqd the same line stands behind the wrapper that
# tries the staged chatqd first, and that wrapper is held to the letter
$cmdPre = if ($suiteChatqd) { $akSuSq = (Join-Path $suiteBin 'chatqd.exe').Replace('\', '/').Replace("'", "'\''"); "[ -x '$akSuSq' ] && exec '$akSuSq' ask-hook --root '$(([string]$script:ChatRoot).Replace('\', '/').Replace("'", "'\''"))'; exec " } else { '' }
$cmdPs = if ($cmd.StartsWith($cmdPre, [StringComparison]::Ordinal)) { $cmd.Substring($cmdPre.Length) } else { '' }
Check 'chatnotify -Ask on: the plugin written, the marketplace added and the plugin installed by claude''s own CLI, ask.on set after' ((Get-ChatqAskConfig).On -and
    ($script:AkCli -join ' | ') -eq "plugin list --json | plugin marketplace list --json | plugin marketplace add $plugDir --scope user | plugin install chatq-ask@chatq-local --scope user" -and
    $hooksJ.hooks.PermissionRequest[0].matcher -eq 'AskUserQuestion' -and [int]$hooksJ.hooks.PermissionRequest[0].hooks[0].timeout -eq 43260 -and
    $cmdPs -like '"*/WindowsPowerShell/v1.0/powershell.exe" -NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "*/src/ask-hook.ps1"' -and
    (Read-ChatqJson (Join-Path $plugDir '.claude-plugin\marketplace.json')).name -eq 'chatq-local') "$($script:AkCli -join ' | ') / $cmd / $(@($sOn.Messages | ForEach-Object { $_.Text }) -join ' | ')"
$script:AkCli.Clear()
$script:AkPlugins = '[{"id":"chatq-ask@chatq-local","version":"0.0.1-deadbeef","scope":"user","enabled":true}]'
$script:AkMarkets = '[{"name":"chatq-local","source":{"source":"directory","path":"D:\\elsewhere\\claude-plugin"}}]'
$null = Install-ChatqAskHook
Check 'on again, installed at another version from another folder: the marketplace replaced, then updated with the plugin' (($script:AkCli -join ' | ') -eq
    "plugin list --json | plugin marketplace list --json | plugin marketplace remove chatq-local | plugin marketplace add $plugDir --scope user | plugin marketplace update chatq-local | plugin update chatq-ask@chatq-local") ($script:AkCli -join ' | ')
Check 'and the status knows the old copy' ((Get-ChatqAskStatusText) -like 'on, but the hook points at an old copy*') (Get-ChatqAskStatusText)
$cfg = Get-ChatqConfig; $cfg.ask.on = $false; Save-ChatqJson $script:ChatqConfigPath $cfg
$script:AkPlugins = '[]'; $script:AkMarkets = '[]'
$script:AkCliFail = 'plugin install*'
$sFail = Set-ChatqNotifyConfig @{ Ask = 'on' }
$script:AkCliFail = $null
Check 'an install that fails: said, and ask.on stays off' (-not (Get-ChatqAskConfig).On -and (@($sFail.Messages | ForEach-Object { $_.Text }) -join ' ') -like '*stay off*claude plugin install failed: Error: no network*') (@($sFail.Messages | ForEach-Object { $_.Text }) -join ' | ')
$script:AkCli.Clear()
$sMan = Set-ChatqNotifyConfig @{ Ask = 'on'; AskManual = $true }
Check '-Manual: nothing run, the hooks block printed, ask.on set' ($script:AkCli.Count -eq 0 -and (Get-ChatqAskConfig).On -and (Get-ChatqAskConfig).Manual -and
    (@($sMan.Messages | ForEach-Object { $_.Text }) -join ' ') -like '*"PermissionRequest"*ask-hook.ps1*') (@($sMan.Messages | ForEach-Object { $_.Text }) -join ' | ')
# the same with the hooks' decision native (native/SPEC.md 5.5.3): the -Manual block is for the user's own
# settings and keeps the PowerShell line, which Get-ChatqAskHookState -Manual reads as installed; the plugin's
# question hook is the wrapper, and the checkpoint's tries chatqd before the PowerShell line
$hkOld = @{ E = $env:CHATQ_ENGINE_HOOKS; C = $env:CHATQ_CHATQD }
$hkExe = Join-Path $sb 'hooks-chatqd.exe'
[System.IO.File]::WriteAllText($hkExe, 'not a real binary')
try {
    $hk = & {
        function Invoke-ChatqNativePreflight { param($Exe, $Version) $null }
        $wA = @{ Ask = $true; Checkpoint = $false; Any = $true }
        $env:CHATQ_ENGINE_HOOKS = 'ps'; $env:CHATQ_CHATQD = $hkExe
        $psCmd = Get-ChatqAskHookCommand; $psVer = Get-ChatqAskPluginVersion $wA; $psCk = Get-ChatqCheckpointHookCommand
        $env:CHATQ_ENGINE_HOOKS = 'native'
        $hkSMan = Set-ChatqNotifyConfig @{ Ask = 'on'; AskManual = $true }
        $hkObj = [pscustomobject]@{ Ps = (Get-ChatqAskHookPsLine); PsCmd = $psCmd; PsVer = $psVer; Cmd = (Get-ChatqAskHookCommand); Ver = (Get-ChatqAskPluginVersion $wA)
            Man = (Get-ChatqAskHooksBlock $wA -Manual).PermissionRequest[0].hooks[0].command; Blk = (Get-ChatqAskHooksBlock $wA).PermissionRequest[0].hooks[0].command
            Ck = (Get-ChatqCheckpointHookCommand); PsCk = $psCk; Printed = (@($hkSMan.Messages | ForEach-Object { $_.Text }) -join ' ') }
        # the -Manual block pasted into the user's settings reads as installed
        $hkSf = Join-Path $script:ChatClaudeHome 'settings.json'
        $hkSfWas = Read-TestFile $hkSf
        try {
            $hkBefore = (Get-ChatqAskHookState -Manual).Installed
            [System.IO.File]::WriteAllText($hkSf, ([ordered]@{ hooks = (Get-ChatqAskHooksBlock $wA -Manual) } | ConvertTo-Json -Depth 8), $utf8)
            $hkObj | Add-Member -NotePropertyName Pasted -NotePropertyValue ((Get-ChatqAskHookState -Manual).Installed -eq $true -and -not $hkBefore)
        }
        finally { Restore-TestFile $hkSf $hkSfWas }
        $hkObj
    }
}
finally { [Environment]::SetEnvironmentVariable('CHATQ_ENGINE_HOOKS', $hkOld.E); [Environment]::SetEnvironmentVariable('CHATQ_CHATQD', $hkOld.C) }
$hkSq = $hkExe.Replace('\', '/').Replace("'", "'\''")
$hkCkPart = "[ -x '$hkSq' ] && /usr/bin/timeout 5 '$hkSq' checkpoint-hook --root '$(([string]$script:ChatRoot).Replace('\', '/'))' --session `$s --sub `$a 2>/dev/null && exit 0; "
Check 'the hooks decision native: the plugin''s question hook is the wrapper, the checkpoint''s tries chatqd first, the -Manual block stays the PowerShell line, and the version follows the engine' (
    $hk.PsCmd -ceq $hk.Ps -and $hk.Cmd -ceq "[ -x '$hkSq' ] && exec '$hkSq' ask-hook --root '$(([string]$script:ChatRoot).Replace('\', '/'))'; exec $($hk.Ps)" -and
    $hk.Man -ceq $hk.Ps -and $hk.Blk -ceq $hk.Cmd -and $hk.Ck.EndsWith("exec $($hk.Ps) -Checkpoint -Session `$s -Sub `$a") -and $hk.Ver -ne $hk.PsVer -and
    $hk.Ck.Contains($hkCkPart + 'exec "') -and $hk.Ck.Replace($hkCkPart, '') -ceq $hk.PsCk -and -not $hk.Ck.Contains('${') -and
    $hk.Printed -like '*"PermissionRequest"*ask-hook.ps1*' -and $hk.Printed -notlike '*ask-hook --root*' -and $hk.Pasted) "$($hk.Cmd) / $($hk.Man) / $($hk.PsVer) $($hk.Ver)"
$null = Set-ChatqNotifyConfig @{ Ask = 'off' }
$cfg = Get-ChatqConfig; $cfg.ask.manual = $false; Save-ChatqJson $script:ChatqConfigPath $cfg
$null = Set-ChatqNotifyConfig @{ Ask = 'on' }
$script:AkCli.Clear()
# the extension's chatuninstall -All -Preflight removes nothing: no claude
# run and the plugin's files kept; it refuses only with no claude to remove
# the plugin with, as -All itself would
$pfAk = (chatuninstall -All -Force -ByExtension -Preflight *>&1 | Out-String -Width 300)
$pfAkCli = $script:AkCli.Count
$pfFindWas = ${function:Find-ChatqExe}
$pfSeamWas = $script:ChatqAskCliSeam
$script:ChatqAskCliSeam = $null
${function:Find-ChatqExe} = { param([string]$Provider) $null }
try { $pfNo = (chatuninstall -All -Force -ByExtension -Preflight *>&1 | Out-String -Width 300) }
finally { ${function:Find-ChatqExe} = $pfFindWas; $script:ChatqAskCliSeam = $pfSeamWas }
Check 'chatuninstall -All -Preflight with the hook on: preflight ok, no claude run, the plugin''s files kept; with no claude it refuses, as -All would' (
    $pfAk -match '(?m)^preflight ok\s*$' -and $pfAk -notlike '*removed the question hook*' -and $pfAkCli -eq 0 -and (Test-Path -LiteralPath $plugDir) -and
    $pfNo -like '*the question hook could not be removed (claude is not on PATH)*' -and $pfNo -notmatch 'preflight ok') "$pfAk / $pfAkCli / $pfNo"
$script:AkCli.Clear()
$null = Set-ChatqNotifyConfig @{ Ask = 'off' }
Check 'chatnotify -Ask off: ask.on cleared, the plugin uninstalled and its marketplace removed, the files gone' (-not (Get-ChatqAskConfig).On -and
    ($script:AkCli -join ' | ') -eq 'plugin uninstall chatq-ask@chatq-local | plugin marketplace remove chatq-local' -and -not (Test-Path -LiteralPath $plugDir)) ($script:AkCli -join ' | ')
$bw = Set-ChatqNotifyConfig @{ AskWait = 3 }
Check '-AskWait outside 5 to 720: refused, nothing saved' ($bw.Error -eq '-AskWait takes 5 to 720 minutes' -and (Get-ChatqAskConfig).WaitMinutes -eq 240) "$($bw.Error)"
# on by default (v1.2.3): no ask.on is on, and the watcher's start puts the
# hook in place - once per plugin version, then no claude at all
$cfg = Get-ChatqConfig; $cfg.ask.PSObject.Properties.Remove('on'); $cfg.ask.manual = $false; Save-ChatqJson $script:ChatqConfigPath $cfg
Check 'no ask.on at all counts as on' ((Get-ChatqAskConfig).On) ''
$script:AkPlugins = '[]'; $script:AkMarkets = '[]'; $script:AkCli.Clear()
Remove-Item -LiteralPath (Join-Path $script:ChatqAskDir 'hook.json') -Force -EA SilentlyContinue
$sy1 = Sync-ChatqAskHook
$cli1 = $script:AkCli -join ' | '
$script:AkCli.Clear()
$sy2 = Sync-ChatqAskHook
Check 'the watcher''s start: a hook not installed is installed by claude''s CLI, and the next start runs no claude' ($sy1 -like 'question hook installed*' -and
    $cli1 -like '*plugin install chatq-ask@chatq-local --scope user' -and $null -eq $sy2 -and $script:AkCli.Count -eq 0) "$sy1 / $cli1 / $sy2 / $($script:AkCli -join ' | ')"
$null = Set-ChatqNotifyConfig @{ Ask = 'off' }
$script:AkCli.Clear()
$sy3 = Sync-ChatqAskHook
Check 'switched off: the watcher''s start runs nothing, and -Ask off took the mark with the plugin' ($null -eq $sy3 -and $script:AkCli.Count -eq 0 -and
    -not (Test-Path -LiteralPath (Join-Path $script:ChatqAskDir 'hook.json'))) "$sy3 / $($script:AkCli -join ' | ')"

# --- the checkpoint's hook, in the same plugin (chatq -Checkpoint) ------------------------------
$wAsk = @{ Ask = $true; Checkpoint = $false; Any = $true }; $wCk = @{ Ask = $false; Checkpoint = $true; Any = $true }; $wBoth = @{ Ask = $true; Checkpoint = $true; Any = $true }
$bAsk = Get-ChatqAskHooksBlock $wAsk; $bCk = Get-ChatqAskHooksBlock $wCk; $bBoth = Get-ChatqAskHooksBlock $wBoth
Check 'the hooks block for each want: the question hook alone, the checkpoint hook alone, both - and the checkpoint command holds no ${ for the plugin''s substitution' (
    @($bAsk.Keys) -join ',' -eq 'PermissionRequest' -and @($bCk.Keys) -join ',' -eq 'PostToolUse' -and @($bBoth.Keys) -join ',' -eq 'PermissionRequest,PostToolUse' -and
    $bCk.PostToolUse[0].matcher -eq '*' -and $bCk.PostToolUse[0].hooks[0].timeout -eq 60 -and -not $bCk.PostToolUse[0].hooks[0].Contains('statusMessage') -and
    $bCk.PostToolUse[0].hooks[0].command.IndexOf('${') -lt 0) "$(@($bAsk.Keys) -join ',') / $(@($bCk.Keys) -join ',') / $(@($bBoth.Keys) -join ',')"
$vAsk = Get-ChatqAskPluginVersion $wAsk; $vCk = Get-ChatqAskPluginVersion $wCk; $vBoth = Get-ChatqAskPluginVersion $wBoth
Check 'the plugin''s version follows what the hooks block says: turning the checkpoint on or off is a new version, the same want the same one' (
    $vAsk -ne $vBoth -and $vAsk -ne $vCk -and $vCk -ne $vBoth -and $vAsk -eq (Get-ChatqAskPluginVersion $wAsk) -and $vAsk -like "$($script:ChatVersion)-*") "$vAsk $vCk $vBoth"
# what Get-ChatqPluginWant makes of the config: questions on (not -Manual), -Checkpoint (Windows only)
$wCfg = Get-ChatqConfig
$wOff = Get-ChatqPluginWant $wCfg
$wCfgCk = Get-ChatqConfig; Set-ChatqCheckpoint 90; $wOn = Get-ChatqPluginWant
$wManual = Get-ChatqConfig; Set-ChatqProp $wManual.ask 'manual' $true; $wManualWant = Get-ChatqPluginWant $wManual
$wCkOnly = Get-ChatqPluginWant (Get-ChatqConfig) $true $false
Check 'the want: questions off and no checkpoint is none; the checkpoint alone wants the plugin, -Manual questions do not, and an override stands in for the setting' (
    -not $wOff.Any -and -not $wOff.Ask -and $wOn.Checkpoint -and -not $wOn.Ask -and $wOn.Any -and $wManualWant.Checkpoint -and -not $wManualWant.Ask -and $wCkOnly.Ask -and -not $wCkOnly.Checkpoint) "$($wOff | ConvertTo-Json -Compress) $($wOn | ConvertTo-Json -Compress)"
# the watcher's start with the questions off and the checkpoint on: the plugin put in place, the gate made
Remove-Item -LiteralPath (Join-Path $script:ChatqAskDir 'hook.json') -Force -EA SilentlyContinue
Remove-Item -LiteralPath $script:ChatqCheckpointDir -Recurse -Force -EA SilentlyContinue
$script:AkPlugins = '[]'; $script:AkMarkets = '[]'; $script:AkCli.Clear()
$sc1 = Sync-ChatqAskHook
$sc1Cli = $script:AkCli -join ' | '
$sc1Hooks = Read-ChatqJson (Join-Path $plugDir 'chatq-ask\hooks\hooks.json')
$sc1Gate = [System.IO.File]::ReadAllText((Join-Path $script:ChatqCheckpointDir 'gate'))
$script:AkCli.Clear()
$sc2 = Sync-ChatqAskHook
Check 'the watcher''s start, questions off and the checkpoint on: the plugin installed with the checkpoint hook alone, the gate made, and the next start runs no claude' (
    $sc1 -like 'checkpoint hook installed*' -and $sc1Cli -like '*plugin install chatq-ask@chatq-local --scope user' -and @($sc1Hooks.hooks.PSObject.Properties.Name) -join ',' -eq 'PostToolUse' -and
    $sc1Gate -ceq "0 -`n" -and $null -eq $sc2 -and $script:AkCli.Count -eq 0) "$sc1 / $sc1Cli / $sc2"
Remove-Item -LiteralPath (Join-Path $script:ChatqCheckpointDir 'gate') -Force
$sc3 = Sync-ChatqAskHook
$sc3Gate = if (Test-Path -LiteralPath (Join-Path $script:ChatqCheckpointDir 'gate')) { [System.IO.File]::ReadAllText((Join-Path $script:ChatqCheckpointDir 'gate')) } else { $null }
Check 'a gate gone is made again, "0 -" and an LF, with nothing else to do' ($null -eq $sc3 -and $sc3Gate -ceq "0 -`n" -and $script:AkCli.Count -eq 0) "$sc3 / $sc3Gate"
$sty = Get-ChatqAskStatusText
Check 'the status with the questions off and the checkpoint on does not say the plugin may be left over' ($sty -eq 'off - the phone shows them, you answer at the PC') $sty
# the questions on and off with the checkpoint on: the plugin stays, updated, never uninstalled
$script:AkPlugins = '[{"id":"chatq-ask@chatq-local","version":"x","scope":"user","enabled":true}]'; $script:AkMarkets = '[]'; $script:AkCli.Clear()
$null = Set-ChatqNotifyConfig @{ Ask = 'on' }
$onHooks = Read-ChatqJson (Join-Path $plugDir 'chatq-ask\hooks\hooks.json')
$script:AkCli.Clear()
$offMsgs = Set-ChatqNotifyConfig @{ Ask = 'off' }
$offHooks = Read-ChatqJson (Join-Path $plugDir 'chatq-ask\hooks\hooks.json')
Check 'questions on, then off, with the checkpoint on: both hooks, then the checkpoint alone - the plugin updated, not uninstalled' (
    @($onHooks.hooks.PSObject.Properties.Name) -join ',' -eq 'PermissionRequest,PostToolUse' -and @($offHooks.hooks.PSObject.Properties.Name) -join ',' -eq 'PostToolUse' -and
    ($script:AkCli -join ' | ') -notlike '*uninstall*' -and ($script:AkCli -join ' | ') -like '*plugin update chatq-ask@chatq-local' -and -not (Get-ChatqAskConfig).On -and
    (Test-Path -LiteralPath $plugDir)) "$($script:AkCli -join ' | ') / $(@($offMsgs.Messages | ForEach-Object { $_.Text }) -join ' | ')"
Set-ChatqCheckpoint $null
Remove-Item -LiteralPath $script:ChatqCheckpointDir -Recurse -Force -EA SilentlyContinue
$null = Uninstall-ChatqAskHook

# --- the token saver's hook, in the same plugin (docs/maintenance-spec.md 8.3 and 8.4) ----------
# data/setup/choices.json is the sandbox's own (its data/ follows the script); the plugin CLI is the
# seam above, never the real claude: the op saver-plugin is called in this process, since a step's own
# process takes no seam
if (-not $script:ChatqIsWindows) { Write-Host '  skip  the token saver''s hook: Windows only' -ForegroundColor DarkGray }
else {
    $svDir = Join-Path $script:ChatqData 'setup'
    $svFile = Join-Path $svDir 'choices.json'
    $svWas = Read-TestFile $svFile
    $svSet = { param([string]$Text) New-ChatqDir $svDir; [System.IO.File]::WriteAllText($svFile, $Text, $utf8) }
    $svWant = [ordered]@{}
    foreach ($m in 'warn', 'deny', 'off') { & $svSet ('{"format":1,"tokenSaver":"' + $m + '"}'); $svWant[$m] = [bool](Get-ChatqPluginWant).Saver }
    Remove-Item -LiteralPath $svFile -Force
    $svWant['missing'] = [bool](Get-ChatqPluginWant).Saver
    & $svSet '{"format":2,"tokenSaver":"deny"}'; $svWant['newer'] = [bool](Get-ChatqPluginWant).Saver
    & $svSet 'not json {'; $svWant['garbage'] = [bool](Get-ChatqPluginWant).Saver
    & $svSet '{"tokenSaver":"deny"}'; $svWant['noformat'] = [bool](Get-ChatqPluginWant).Saver
    & $svSet '{"format":1,"tokenSaver":"Deny"}'; $svWant['case'] = [bool](Get-ChatqPluginWant).Saver
    Check 'the want: the saver is on for warn and deny (a missing format too), off for off, a missing, unreadable or newer file and a mode of another case' (
        $svWant['warn'] -and $svWant['deny'] -and $svWant['noformat'] -and -not $svWant['off'] -and -not $svWant['missing'] -and -not $svWant['newer'] -and -not $svWant['garbage'] -and -not $svWant['case']) (($svWant.Keys | ForEach-Object { "$_=$($svWant[$_])" }) -join ' ')
    $wSv = @{ Ask = $false; Checkpoint = $false; Saver = $true; Any = $true }
    $wAll = @{ Ask = $true; Checkpoint = $true; Saver = $true; Any = $true }
    $bSv = Get-ChatqAskHooksBlock $wSv; $bAll = Get-ChatqAskHooksBlock $wAll
    $svRoot = ([string]$script:ChatRoot).Replace('\', '/').TrimEnd('/')
    $svCmd = [string]$bSv.PreToolUse[0].hooks[0].command
    Check 'the hooks block with the saver: PreToolUse for Bash and Monitor, ten seconds, no status message, the stable copy asked for this root, no ${ in the command - and after the other two when all are wanted' (
        @($bSv.Keys) -join ',' -eq 'PreToolUse' -and $bSv.PreToolUse[0].matcher -ceq 'Bash|Monitor' -and $bSv.PreToolUse[0].hooks[0].timeout -eq 10 -and
        -not $bSv.PreToolUse[0].hooks[0].Contains('statusMessage') -and $svCmd.IndexOf('${') -lt 0 -and
        $svCmd -ceq ('"' + $svRoot + '/bin/current/x86_64-pc-windows-msvc/chatq-overlay.exe" hook wait --root "' + $svRoot + '"') -and
        @($bAll.Keys) -join ',' -eq 'PermissionRequest,PostToolUse,PreToolUse' -and @($bAsk.Keys) -join ',' -eq 'PermissionRequest') "$(@($bSv.Keys) -join ',') / $svCmd / $(@($bAll.Keys) -join ',')"
    $vSv = Get-ChatqAskPluginVersion $wSv
    Check 'the plugin''s version with the saver: turning the saver on or off is a new version, the same want the same one' (
        $vSv -ne $vAsk -and $vSv -ne $vCk -and $vSv -eq (Get-ChatqAskPluginVersion $wSv) -and (Get-ChatqAskPluginVersion $wAll) -ne $vBoth) "$vSv $vAsk $vCk"
    $null = Write-ChatqAskPlugin $wSv
    $svMk = Read-ChatqJson (Join-Path $plugDir '.claude-plugin\marketplace.json')
    Check 'the plugin holding the saver alone says what it does' ($svMk.plugins[0].description -ceq 'chatq: every wait a background wait') $svMk.plugins[0].description
    Remove-Item -LiteralPath $plugDir -Recurse -Force -EA SilentlyContinue

    # the op, with the saver on deny, the questions and the checkpoint off: the plugin installed with the one hook
    $cfg = Get-ChatqConfig; $cfg.ask.on = $false; $cfg.ask.manual = $false; Save-ChatqJson $script:ChatqConfigPath $cfg
    & $svSet '{"format":1,"tokenSaver":"deny"}'
    $script:AkPlugins = '[]'; $script:AkMarkets = '[]'; $script:AkCli.Clear()
    Remove-Item -LiteralPath (Join-Path $script:ChatqAskDir 'hook.json') -Force -EA SilentlyContinue
    $o1 = Invoke-ChatOverlayActStep 'saver-plugin' ([pscustomobject]@{})
    $o1Cli = $script:AkCli -join ' | '
    $o1Hooks = Read-ChatqJson (Join-Path $plugDir 'chatq-ask\hooks\hooks.json')
    $o1Mark = Read-ChatqJson (Join-Path $script:ChatqAskDir 'hook.json')
    Check 'the op saver-plugin, the saver on and nothing else in the plugin: installed through claude''s CLI with the one hook, done, the mark kept so the watcher''s next start runs no claude' (
        $o1.done -eq $true -and $o1.request.plugin -ceq 'installed' -and $o1.request.say -like '*token saver*' -and @($o1.say).Count -eq 0 -and
        $o1Cli -like '*plugin install chatq-ask@chatq-local --scope user' -and @($o1Hooks.hooks.PSObject.Properties.Name) -join ',' -eq 'PreToolUse' -and
        $o1Mark.version -ceq (Get-ChatqAskPluginVersion (Get-ChatqPluginWant)) -and $null -eq (Sync-ChatqAskHook)) "$($o1 | ConvertTo-Json -Depth 5 -Compress) / $o1Cli"
    # the questions on as well: the plugin is there for them, so updated, with both hooks
    $cfg = Get-ChatqConfig; $cfg.ask.on = $true; Save-ChatqJson $script:ChatqConfigPath $cfg
    $script:AkPlugins = '[{"id":"chatq-ask@chatq-local","version":"x","scope":"user","enabled":true}]'; $script:AkMarkets = '[]'; $script:AkCli.Clear()
    $o2 = Invoke-ChatOverlayActStep 'saver-plugin' ([pscustomobject]@{})
    $o2Hooks = Read-ChatqJson (Join-Path $plugDir 'chatq-ask\hooks\hooks.json')
    Check 'the op with the questions on: updated, the plugin holding both hooks' (
        $o2.done -eq $true -and $o2.request.plugin -ceq 'updated' -and ($script:AkCli -join ' | ') -like '*plugin update chatq-ask@chatq-local' -and
        @($o2Hooks.hooks.PSObject.Properties.Name) -join ',' -eq 'PermissionRequest,PreToolUse') "$($o2 | ConvertTo-Json -Depth 5 -Compress) / $($script:AkCli -join ' | ')"
    # the saver off, the questions still on: the plugin stays, without the saver's hook
    & $svSet '{"format":1,"tokenSaver":"off"}'; $script:AkCli.Clear()
    $o3 = Invoke-ChatOverlayActStep 'saver-plugin' ([pscustomobject]@{})
    $o3Hooks = Read-ChatqJson (Join-Path $plugDir 'chatq-ask\hooks\hooks.json')
    Check 'the op with the saver off and the questions on: the plugin updated, not uninstalled, the saver''s hook gone from it' (
        $o3.done -eq $true -and $o3.request.plugin -ceq 'updated' -and ($script:AkCli -join ' | ') -notlike '*uninstall*' -and @($o3Hooks.hooks.PSObject.Properties.Name) -join ',' -eq 'PermissionRequest') "$($o3 | ConvertTo-Json -Depth 5 -Compress) / $($script:AkCli -join ' | ')"
    # the saver off and nothing else wanted: the plugin and its marketplace removed, the folder and the mark gone
    $cfg = Get-ChatqConfig; $cfg.ask.on = $false; Save-ChatqJson $script:ChatqConfigPath $cfg
    $script:AkCli.Clear()
    $o4 = Invoke-ChatOverlayActStep 'saver-plugin' ([pscustomobject]@{})
    Check 'the op with the saver off and nothing else wanted: removed, by the CLI''s uninstall and marketplace remove, the folder and the mark gone' (
        $o4.done -eq $true -and $o4.request.plugin -ceq 'removed' -and ($script:AkCli -join ' | ') -eq 'plugin uninstall chatq-ask@chatq-local | plugin marketplace remove chatq-local' -and
        -not (Test-Path -LiteralPath $plugDir) -and -not (Test-Path -LiteralPath (Join-Path $script:ChatqAskDir 'hook.json'))) "$($o4 | ConvertTo-Json -Depth 5 -Compress) / $($script:AkCli -join ' | ')"
    # a CLI that fails: not done, said, the plugin's state failed - on the way in and on the way out
    & $svSet '{"format":1,"tokenSaver":"warn"}'
    $script:AkPlugins = '[]'; $script:AkMarkets = '[]'; $script:AkCliFail = 'plugin install*'
    $o5 = Invoke-ChatOverlayActStep 'saver-plugin' ([pscustomobject]@{})
    $script:AkCliFail = $null
    $script:AkPlugins = '[{"id":"chatq-ask@chatq-local","version":"x","scope":"user","enabled":true}]'
    & $svSet '{"format":1,"tokenSaver":"off"}'
    $script:AkCliFail = 'plugin uninstall*'
    $o6 = Invoke-ChatOverlayActStep 'saver-plugin' ([pscustomobject]@{})
    $script:AkCliFail = $null
    Check 'the op when claude''s CLI fails: not done, the plugin failed and the words say why, in and out' (
        $o5.done -eq $false -and $o5.request.plugin -ceq 'failed' -and $o5.request.say -like '*claude plugin install failed: Error: no network*' -and
        $o6.done -eq $false -and $o6.request.plugin -ceq 'failed' -and $o6.request.say -like '*claude plugin uninstall failed: Error: no network*') "$($o5 | ConvertTo-Json -Depth 5 -Compress) / $($o6 | ConvertTo-Json -Depth 5 -Compress)"
    # a policy that allows managed hooks only: blocked, nothing installed
    $svSf = Join-Path $script:ChatClaudeHome 'settings.json'
    $svSfWas = Read-TestFile $svSf
    try {
        [System.IO.File]::WriteAllText($svSf, '{"allowManagedHooksOnly":true}', $utf8)
        & $svSet '{"format":1,"tokenSaver":"deny"}'
        $script:AkPlugins = '[]'; $script:AkCli.Clear()
        $o7 = Invoke-ChatOverlayActStep 'saver-plugin' ([pscustomobject]@{})
    }
    finally { Restore-TestFile $svSf $svSfWas }
    Check 'the op under a managed-hooks-only policy: blocked, not done, no plugin installed' (
        $o7.done -eq $false -and $o7.request.plugin -ceq 'blocked' -and $o7.request.say -like '*managed hooks*' -and ($script:AkCli -join ' | ') -notlike '*plugin install*') "$($o7 | ConvertTo-Json -Depth 5 -Compress) / $($script:AkCli -join ' | ')"
    # the three places that list an op name it (a step's own process would refuse an op it does not know)
    $svNamed = @(foreach ($f in 'src\overlay-step.ps1', 'src\overlay-data.ps1', 'src\overlay-host.ps1') { if (([System.IO.File]::ReadAllText((Join-Path $root $f))) -notmatch "'saver-plugin'") { $f } })
    Check 'the op saver-plugin is named in the step, the step''s op list and the act entry' (-not $svNamed.Count) ($svNamed -join ',')
    # chatuninstall with the saver on and the plugin in place: the plain one says it stays, -All -Preflight removes nothing
    # and, with no claude, says the plugin and how to turn it off
    & $svSet '{"format":1,"tokenSaver":"deny"}'
    $script:AkPlugins = '[]'; $script:AkMarkets = '[]'
    $null = Invoke-ChatOverlayActStep 'saver-plugin' ([pscustomobject]@{})
    $script:AkCli.Clear()
    $svPlain = (chatuninstall -Force -ByExtension -Preflight *>&1 | Out-String -Width 300)
    $svAll = (chatuninstall -All -Force -ByExtension -Preflight *>&1 | Out-String -Width 300)
    $svAllCli = $script:AkCli.Count
    $svFindWas = ${function:Find-ChatqExe}
    $svSeamWas = $script:ChatqAskCliSeam
    $script:ChatqAskCliSeam = $null
    ${function:Find-ChatqExe} = { param([string]$Provider) $null }
    try { $svNo = (chatuninstall -All -Force -ByExtension -Preflight *>&1 | Out-String -Width 300) }
    finally { ${function:Find-ChatqExe} = $svFindWas; $script:ChatqAskCliSeam = $svSeamWas }
    Check 'chatuninstall with the saver on: the plain one says the saver stays, -All -Preflight runs no claude and removes nothing, and with no claude it names the plugin and Token saver Off in Settings' (
        $svPlain -like '*the token saver stays - turn it Off in Settings > Setup view to remove it*' -and $svPlain -match '(?m)^preflight ok\s*$' -and
        $svAll -match '(?m)^preflight ok\s*$' -and $svAll -notlike '*the token saver stays*' -and $svAllCli -eq 0 -and (Test-Path -LiteralPath $plugDir) -and
        $svNo -like '*the Claude Code plugin chatq-ask could not be removed (claude is not on PATH)*Token saver Off in Settings > Setup view*' -and $svNo -notmatch 'preflight ok') "$svPlain / $svAll / $svNo"
    # chatnotify -Ask off with the saver on and the checkpoint off: the plugin stays for the saver's hook,
    # updated without the question's, never uninstalled - and the status does not say it may be left over
    $cfg = Get-ChatqConfig; $cfg.ask.on = $true; $cfg.ask.manual = $false; Save-ChatqJson $script:ChatqConfigPath $cfg
    & $svSet '{"format":1,"tokenSaver":"deny"}'
    $script:AkPlugins = '[{"id":"chatq-ask@chatq-local","version":"x","scope":"user","enabled":true}]'; $script:AkMarkets = '[]'; $script:AkCli.Clear()
    $saOff = Set-ChatqNotifyConfig @{ Ask = 'off' }
    $saOffCli = $script:AkCli -join ' | '
    $saOffHooks = Read-ChatqJson (Join-Path $plugDir 'chatq-ask\hooks\hooks.json')
    $saOffSay = @($saOff.Messages | ForEach-Object { $_.Text }) -join ' | '
    $saOffStatus = Get-ChatqAskStatusText -NoCli
    Check 'chatnotify -Ask off with the saver on and the checkpoint off: the plugin updated for the saver''s hook alone, not uninstalled, and the status does not call it left over' (
        $saOffCli -notlike '*uninstall*' -and $saOffCli -like '*plugin update chatq-ask@chatq-local' -and (Test-Path -LiteralPath $plugDir) -and
        @($saOffHooks.hooks.PSObject.Properties.Name) -join ',' -eq 'PreToolUse' -and -not (Get-ChatqAskConfig).On -and
        $saOffSay -like '*the plugin chatq-ask stays for the token saver hook*' -and $saOffStatus -eq 'off - the phone shows them, you answer at the PC') "$saOffCli / $saOffSay / $saOffStatus"
    # -Ask on -Manual with the saver alone wanting the plugin: the line names the saver's hook, not the checkpoint's
    $saMan = Set-ChatqNotifyConfig @{ Ask = 'on'; AskManual = $true }
    $saManSay = @($saMan.Messages | ForEach-Object { $_.Text }) -join ' | '
    Check 'chatnotify -Ask on -Manual with only the saver wanting the plugin: the line names the token saver hook, not the checkpoint hook' (
        $saManSay -like '*the token saver hook is in the Claude Code plugin chatq-ask*' -and $saManSay -notlike '*checkpoint hook*') $saManSay
    # put back as the section found it
    $script:AkCli.Clear()
    $cfg = Get-ChatqConfig; $cfg.ask.on = $false; $cfg.ask.manual = $false; Save-ChatqJson $script:ChatqConfigPath $cfg
    Restore-TestFile $svFile $svWas
    $null = Uninstall-ChatqAskHook
}

# the gate in front of the launcher, in the bash Claude Code runs hooks in: the command's own lines, its
# launcher swapped for an echo - what it lets through, and what it stops
$ckBash = $null
foreach ($c in @($env:CLAUDE_CODE_GIT_BASH_PATH) + @(Get-Command git -All -CommandType Application -EA SilentlyContinue | ForEach-Object { Join-Path (Split-Path -Parent (Split-Path -Parent $_.Source)) 'bin\bash.exe' })) {
    if (-not $ckBash -and $c -and (Test-Path -LiteralPath $c -PathType Leaf)) { $ckBash = $c }
}
if (-not $script:ChatqIsWindows -or -not $ckBash) { Write-Host '  skip  the checkpoint gate in bash: no Git Bash here' -ForegroundColor DarkGray }
else {
    # the gate alone, whether or not this run has a chatqd
    $ckEngWas = $env:CHATQ_ENGINE_HOOKS
    $env:CHATQ_ENGINE_HOOKS = 'ps'
    try { $ckCmd = Get-ChatqCheckpointHookCommand }
    finally { [Environment]::SetEnvironmentVariable('CHATQ_ENGINE_HOOKS', $ckEngWas) }
    $ckTail = $ckCmd.IndexOf('exec "')
    $ckSh = Join-Path $sb 'ck-gate.sh'
    [System.IO.File]::WriteAllText($ckSh, $ckCmd.Substring(0, $ckTail) + "echo EXEC `$s `$a`n", (New-Object System.Text.UTF8Encoding $false))
    $ckSid = '11111111-2222-4333-8444-555555555555'
    $ckIn = '{"session_id":"' + $ckSid + '","transcript_path":"C:/x/' + $ckSid + '.jsonl","hook_event_name":"PostToolUse","tool_name":"Bash"}'
    $ckInSub = '{"session_id":"' + $ckSid + '","transcript_path":"C:/x","agent_id":"abc123","hook_event_name":"PostToolUse"}'
    $ckRun = { param($in) ((($in | & $ckBash ($ckSh.Replace('\', '/'))) -join '') -replace '\s+$', '') }
    $ckNow = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    Remove-Item -LiteralPath $script:ChatqCheckpointDir -Recurse -Force -EA SilentlyContinue
    $g1 = & $ckRun $ckIn
    Write-ChatqCheckpointGate 0 '-'
    $g2 = & $ckRun $ckIn
    Write-ChatqCheckpointGate ($ckNow + 300) '-'
    $g3 = & $ckRun $ckIn
    Write-ChatqCheckpointGate ($ckNow + 300) '5h-777'
    $g4 = & $ckRun $ckIn
    $g5 = & $ckRun $ckInSub
    New-ChatqDir (Join-Path $script:ChatqCheckpointDir "told\5h-777")
    [System.IO.File]::WriteAllText((Join-Path $script:ChatqCheckpointDir "told\5h-777\$ckSid"), '')
    $g6 = & $ckRun $ckIn
    Write-ChatqCheckpointGate 0 '5h-777'
    $g7 = & $ckRun $ckIn
    $g8 = & $ckRun $ckInSub
    [System.IO.File]::WriteAllText((Join-Path $script:ChatqCheckpointDir 'gate'), "garbage`n")
    $g9 = & $ckRun $ckIn
    Write-ChatqCheckpointGate 0 '-'
    $g10 = & $ckRun '{"hook_event_name":"PostToolUse"}'
    # agent_id behind a big tool_input, past the 4096 characters the gate reads first: a subagent all the same
    $ckPad = '"tool_input":{"x":"' + ('a' * 6000) + '"}'
    $ckInSubLate = '{"session_id":"' + $ckSid + '","transcript_path":"C:/x",' + $ckPad + ',"agent_id":"abc123","hook_event_name":"PostToolUse"}'
    $ckInBig = '{"session_id":"' + $ckSid + '","transcript_path":"C:/x",' + $ckPad + ',"hook_event_name":"PostToolUse"}'
    Remove-Item -LiteralPath (Join-Path $script:ChatqCheckpointDir 'told') -Recurse -Force
    Write-ChatqCheckpointGate ($ckNow + 300) '5h-777'
    $g11 = & $ckRun $ckInSubLate
    $g12 = & $ckRun $ckInBig
    Write-ChatqCheckpointGate 0 '5h-777'
    $g13 = & $ckRun $ckInSubLate
    Check 'the bash gate: a subagent whose agent_id comes after 4096 characters is still one - stopped when armed, passed on as one when a look is due; a big input of the chat''s own starts the launcher' (
        $g11 -eq '' -and $g12 -eq "EXEC $ckSid 0" -and $g13 -eq "EXEC $ckSid 1") "$g11 | $g12 | $g13"
    # a megabyte of tool output into a gate that stops at once: no error, exit 0
    $ckBig = '{"session_id":"' + $ckSid + '","transcript_path":"C:/x","tool_response":"' + ('b' * 1000000) + '"}'
    $ckBigOut = @()
    foreach ($ckGateState in 'none', 'future') {
        Remove-Item -LiteralPath $script:ChatqCheckpointDir -Recurse -Force -EA SilentlyContinue
        if ($ckGateState -eq 'future') { Write-ChatqCheckpointGate ($ckNow + 300) '-' }
        $ckErr = $null
        $o = try { $ckBig | & $ckBash ($ckSh.Replace('\', '/')) 2>&1 } catch { $ckErr = $_.Exception.Message }
        $ckBigOut += "$ckGateState exit $LASTEXITCODE out [$(@($o) -join '')] err [$ckErr]"
    }
    Check 'the bash gate: a megabyte of input read only in part - exit 0, nothing on stderr, whether the gate is absent or says wait' (
        @($ckBigOut | Where-Object { $_ -notmatch '^\w+ exit 0 out \[\] err \[\]$' }).Count -eq 0) ($ckBigOut -join ' / ')
    Remove-Item -LiteralPath $script:ChatqCheckpointDir -Recurse -Force -EA SilentlyContinue
    Write-ChatqCheckpointGate 0 '-'
    Check 'the bash gate: no gate file, the next look in the future, a subagent, a chat told already - all stop at bash' ($g1 -eq '' -and $g3 -eq '' -and $g5 -eq '' -and $g6 -eq '' -and $g10 -eq '') "$g1 | $g3 | $g5 | $g6 | $g10"
    Check 'the bash gate: a look due, an armed window and a chat not told, a garbage gate - the launcher starts with the chat''s id and whether it is a subagent' (
        $g2 -eq "EXEC $ckSid 0" -and $g4 -eq "EXEC $ckSid 0" -and $g7 -eq "EXEC $ckSid 0" -and $g8 -eq "EXEC $ckSid 1" -and $g9 -eq "EXEC $ckSid 0") "$g2 | $g4 | $g7 | $g8 | $g9"
    Remove-Item -LiteralPath $ckSh -Force -EA SilentlyContinue

    # the native part before the launcher: the launcher swapped for an echo, the exe for a stand-in script
    # (no .exe in its name: Windows would load that itself)
    $ckOld = @{ E = $env:CHATQ_ENGINE_HOOKS; C = $env:CHATQ_CHATQD }
    $ckNvExe = Join-Path $sb 'ck-nv-chatqd.exe'
    [System.IO.File]::WriteAllText($ckNvExe, 'not a real binary')
    try {
        $ckNvCmd = & {
            function Invoke-ChatqNativePreflight { param($Exe, $Version) $null }
            $env:CHATQ_ENGINE_HOOKS = 'native'; $env:CHATQ_CHATQD = $ckNvExe
            Get-ChatqCheckpointHookCommand
        }
    }
    finally { [Environment]::SetEnvironmentVariable('CHATQ_ENGINE_HOOKS', $ckOld.E); [Environment]::SetEnvironmentVariable('CHATQ_CHATQD', $ckOld.C) }
    $ckStand = Join-Path $sb 'ck-standin'
    $ckNoProg = Join-Path $sb 'ck-noprog.exe'
    [System.IO.File]::WriteAllBytes($ckNoProg, [byte[]](0, 1, 255, 254, 2, 128, 0, 3))
    $ckErrFile = Join-Path $sb 'ck-err.txt'
    $ckNvRun = { param($Body, $In, $Exe = $ckStand)
        if ($null -ne $Body) { [System.IO.File]::WriteAllText($ckStand, "#!/bin/sh`n$Body`n", (New-Object System.Text.UTF8Encoding $false)) }
        $text = $ckNvCmd.Substring(0, $ckNvCmd.IndexOf('exec "')).Replace((ConvertTo-ChatqBashPath $ckNvExe), (ConvertTo-ChatqBashPath $Exe))
        [System.IO.File]::WriteAllText($ckSh, "exec 2>$(ConvertTo-ChatqBashPath $ckErrFile)`n" + $text + "echo PS `$s `$a`n", (New-Object System.Text.UTF8Encoding $false))
        return (@($In | & $ckBash ($ckSh.Replace('\', '/'))) -join '|')
    }
    Write-ChatqCheckpointGate 0 '-'
    $n1 = & $ckNvRun 'echo "NV $*"; exit 0' $ckIn
    $n2 = & $ckNvRun 'exit 64' $ckIn
    $n3 = & $ckNvRun 'echo half; exit 101' $ckIn
    $n4 = & $ckNvRun $null $ckIn (Join-Path $sb 'ck-gone')
    $n5 = & $ckNvRun $null $ckIn $ckNoProg
    $n5Err = [System.IO.File]::ReadAllText($ckErrFile)
    # longer than the 5 s the command allows; left to end, it would exit 0 and no launcher would run
    $n6 = & $ckNvRun 'exec sleep 9' $ckIn
    $n7 = & $ckNvRun 'echo "NV $*"; exit 0' $ckInSub
    $ckNvRoot = ([string]$script:ChatRoot).Replace('\', '/')
    Check 'the native part: an exe that exits 0 ends the hook, its arguments the chat''s own - a subagent''s call says so' (
        $n1 -ceq "NV checkpoint-hook --root $ckNvRoot --session $ckSid --sub 0" -and $n7 -ceq "NV checkpoint-hook --root $ckNvRoot --session $ckSid --sub 1") "$n1 / $n7"
    Check 'the native part: exit 64, a crash, a missing exe, a file that is no program - the launcher runs once, nothing on stderr' (
        $n2 -ceq "PS $ckSid 0" -and $n3 -ceq "half|PS $ckSid 0" -and $n4 -ceq "PS $ckSid 0" -and $n5 -ceq "PS $ckSid 0" -and $n5Err -eq '') "$n2 / $n3 / $n4 / $n5 / $n5Err"
    Check 'the native part: an exe that hangs is ended by timeout and the launcher runs' ($n6 -ceq "PS $ckSid 0") "$n6"

    # an exe that died before its one gate write leaves the look due, so the PowerShell hook behind it tells
    $ckOvKept = Read-TestFile $script:ChatOverlayPath
    $ckStdoutKept = ${function:Write-ChatqAskStdout}
    try {
        $ms = { param($d) [DateTimeOffset]::new($d).ToUnixTimeMilliseconds() }
        $n = Get-Date
        [System.IO.File]::WriteAllText($script:ChatOverlayPath, '{"header":{"usage":[{"provider":"claude","at":' + (& $ms $n) + ',"home":' + (ConvertTo-Json ([string]$claudeHome)) + ',"windows":[{"label":"5h","percent":91,"resetsAt":' + (& $ms $n.AddHours(2)) + '}]}]}}', $utf8)
        Set-ChatqCheckpoint 90
        Write-ChatqCheckpointGate 0 '-'
        $null = & $ckNvRun 'exit 101' $ckIn
        ${function:Write-ChatqAskStdout} = { param($Line) }
        $ckAfterDead = Start-ChatqCheckpointHook -Session $ckSid -Sub 0
    }
    finally {
        Set-Item function:Write-ChatqAskStdout $ckStdoutKept
        Restore-TestFile $script:ChatOverlayPath $ckOvKept
        Set-ChatqCheckpoint $null
    }
    Check 'after an exe that died before writing the gate, the PowerShell hook tells the chat' ($ckAfterDead -eq 'told') "$ckAfterDead"
    Remove-Item -LiteralPath $ckSh, $ckStand, $ckNoProg, $ckErrFile -Force -EA SilentlyContinue
    Remove-Item -LiteralPath $script:ChatqCheckpointDir -Recurse -Force -EA SilentlyContinue
}

# Start-ChatqCheckpointHook: a fake overlay.json, the usage figure it reads
$ckOvWas = Read-TestFile $script:ChatOverlayPath
$ckStdoutWas = ${function:Write-ChatqAskStdout}
$script:CkOut = [System.Collections.Generic.List[string]]::new()
Set-Item function:Write-ChatqAskStdout { param([string]$Line) $script:CkOut.Add($Line) }
$ckMs = { param($d) [DateTimeOffset]::new($d).ToUnixTimeMilliseconds() }
$ckFig = { param($p5, $pw = 10)
    $n = Get-Date
    '{"header":{"usage":[{"provider":"Claude","source":"live","stale":false,"at":' + (& $ckMs $n.AddMinutes(-1)) + ',"home":' + (ConvertTo-Json ([string]$claudeHome)) +
    ',"windows":[{"label":"5h","percent":' + $p5 + ',"resetsAt":' + (& $ckMs $n.AddHours(2)) + ',"limited":false},{"label":"week","percent":' + $pw + ',"resetsAt":' + (& $ckMs $n.AddDays(3)) + ',"limited":false}]}]}}' }
$ckS1 = '21111111-2222-4333-8444-555555555551'; $ckS2 = '21111111-2222-4333-8444-555555555552'
try {
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $ckFig 91), $utf8)
    Remove-Item -LiteralPath $script:ChatqCheckpointDir -Recurse -Force -EA SilentlyContinue
    $ckOff1 = Start-ChatqCheckpointHook -Session $ckS1 -Sub 0
    Set-ChatqCheckpoint 90
    Write-ChatqCheckpointGate 0 '-'
    $ck1 = Start-ChatqCheckpointHook -Session $ckS1 -Sub 0
    $ck1Out = @($script:CkOut)
    $ck1Gate = ([System.IO.File]::ReadAllText((Join-Path $script:ChatqCheckpointDir 'gate'))).Trim() -split ' '
    $script:CkOut.Clear()
    $ck2 = Start-ChatqCheckpointHook -Session $ckS1 -Sub 0
    $ck2Out = $script:CkOut.Count
    $ck3 = Start-ChatqCheckpointHook -Session $ckS2 -Sub 1
    $ck3Out = $script:CkOut.Count
    $ck3Marker = Test-Path -LiteralPath (Join-Path $script:ChatqCheckpointDir "told\$($ck1Gate[1])\$ckS2")
    $ck4 = Start-ChatqCheckpointHook -Session $ckS2 -Sub 0
    $ck4Out = $script:CkOut.Count
    $ck5 = Start-ChatqCheckpointHook -Session 'not-an-id' -Sub 0
    $ckJ = $ck1Out[0] | ConvertFrom-Json
    $ckCtx = [string]$ckJ.hookSpecificOutput.additionalContext
    $ckLog = if (Test-Path -LiteralPath (Join-Path $script:ChatqLogDir 'ask.log')) { @(Get-Content -LiteralPath (Join-Path $script:ChatqLogDir 'ask.log') -Tail 20) -join "`n" } else { '' }
    # below the percent: no one told, the gate's key "-"; a week at the line arms the week
    $script:CkOut.Clear()
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $ckFig 80), $utf8)
    Write-ChatqCheckpointGate 0 '-'
    $ck6 = Start-ChatqCheckpointHook -Session $ckS1 -Sub 0
    $ck6Gate = ([System.IO.File]::ReadAllText((Join-Path $script:ChatqCheckpointDir 'gate'))).Trim() -split ' '
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $ckFig 10 92), $utf8)
    Write-ChatqCheckpointGate 0 '-'
    $ck7 = Start-ChatqCheckpointHook -Session $ckS1 -Sub 0
    $ck7Ctx = [string](($script:CkOut[0] | ConvertFrom-Json).hookSpecificOutput.additionalContext)
    # no look before the gate's time, with a figure that would arm; and a stale told folder pruned at a look
    $script:CkOut.Clear()
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $ckFig 95), $utf8)
    Write-ChatqCheckpointGate ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 300) '-'
    $ck8 = Start-ChatqCheckpointHook -Session $ckS2 -Sub 0
    $ck8Out = $script:CkOut.Count
    New-ChatqDir (Join-Path $script:ChatqCheckpointDir 'told\5h-100')
    Write-ChatqCheckpointGate 0 '-'
    $ck9 = Start-ChatqCheckpointHook -Session $ckS2 -Sub 1
    $ckPruned = -not (Test-Path -LiteralPath (Join-Path $script:ChatqCheckpointDir 'told\5h-100'))
    # the setting off: the gate removed
    Set-ChatqCheckpoint $null
    Write-ChatqCheckpointGate 0 '-'
    $ck10 = Start-ChatqCheckpointHook -Session $ckS2 -Sub 0
    $ck10Gate = Test-Path -LiteralPath (Join-Path $script:ChatqCheckpointDir 'gate')
    # a gate with an armed key whose window is gone: back to "-" at once, the next look time kept
    Set-ChatqCheckpoint 90
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $ckFig 80), $utf8)
    $ckT = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 300
    Write-ChatqCheckpointGate $ckT '5h-777'
    $ck11 = Start-ChatqCheckpointHook -Session $ckS1 -Sub 0
    $ck11Gate = ([System.IO.File]::ReadAllText((Join-Path $script:ChatqCheckpointDir 'gate'))).Trim()
    # the telling that did not happen leaves no marker, so the chat is told on its next call
    $ckS3 = '21111111-2222-4333-8444-555555555553'
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (& $ckFig 95), $utf8)
    Write-ChatqCheckpointGate 0 '-'
    $script:CkOut.Clear()
    Set-Item function:Write-ChatqAskStdout { param([string]$Line) throw 'broken pipe' }
    $ck12 = Start-ChatqCheckpointHook -Session $ckS3 -Sub 0
    Set-Item function:Write-ChatqAskStdout { param([string]$Line) $script:CkOut.Add($Line) }
    $ck12Marker = @(Get-ChildItem -LiteralPath (Join-Path $script:ChatqCheckpointDir 'told') -Recurse -File -Filter $ckS3 -EA SilentlyContinue).Count
    $ck13 = Start-ChatqCheckpointHook -Session $ckS3 -Sub 0
    $ck13Out = $script:CkOut.Count
    # a told folder of a window that reset 23 hours ago stays, one of 25 hours goes
    $ckMin = { param($h) [int64][Math]::Floor([DateTimeOffset]::UtcNow.AddHours($h).ToUnixTimeMilliseconds() / 60000) }
    $ckKeep = "5h-$(& $ckMin -23)"; $ckGone = "5h-$(& $ckMin -25)"
    foreach ($f in $ckKeep, $ckGone) { New-ChatqDir (Join-Path $script:ChatqCheckpointDir "told\$f") }
    Write-ChatqCheckpointGate 0 '-'
    $null = Start-ChatqCheckpointHook -Session $ckS3 -Sub 1
    $ckKept = Test-Path -LiteralPath (Join-Path $script:ChatqCheckpointDir "told\$ckKeep")
    $ckWent = -not (Test-Path -LiteralPath (Join-Path $script:ChatqCheckpointDir "told\$ckGone"))
}
finally {
    Set-Item function:Write-ChatqAskStdout $ckStdoutWas
    Restore-TestFile $script:ChatOverlayPath $ckOvWas
    Set-ChatqCheckpoint $null
    Remove-Item -LiteralPath $script:ChatqCheckpointDir -Recurse -Force -EA SilentlyContinue
}
Check 'Start-ChatqCheckpointHook: the setting off - nothing said' ($ckOff1 -eq 'off') "$ckOff1"
Check 'it tells a chat at work once: the PostToolUse context says the percent, the window, the reset, the mark and no file - in plain ASCII' (
    $ck1 -eq 'told' -and $ck1Out.Count -eq 1 -and $ckJ.hookSpecificOutput.hookEventName -eq 'PostToolUse' -and
    $ckCtx -like 'chatq checkpoint: Claude usage is at 91% of the 5h window, which resets at *, so this turn may be cut off by the usage limit before it ends. Before your next tool call, write a short handoff note as a message of its own, its first line exactly *, then:*Do not write it to a file.*' -and
    $ckCtx.Contains('its first line exactly [chatq checkpoint], then:') -and
    $ckCtx -match '^[\x20-\x7e]+$' -and $ck1Gate[1] -like '5h-*' -and $ckLog -like "*checkpoint: $ckS1 told*") "$ck1 / $ckCtx"
Check 'the gate then holds the next look five minutes on and the armed key; the second call for the chat is silent, a subagent''s never told, another chat told, a bad id never' (
    [int64]$ck1Gate[0] -ge [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() + 290 -and $ck2 -eq 'told already' -and $ck2Out -eq 0 -and $ck3 -eq 'a subagent' -and $ck3Out -eq 0 -and -not $ck3Marker -and
    $ck4 -eq 'told' -and $ck4Out -eq 1 -and $ck5 -eq 'no session') "$($ck1Gate -join ' ') / $ck2 / $ck3 / $ck4 / $ck5"
Check 'under the percent nobody is told and the gate says "-"; a week at the line is told as the weekly window' (
    $ck6 -eq 'not armed' -and $ck6Gate[1] -eq '-' -and $ck7 -eq 'told' -and $ck7Ctx -like '*is at 92% of the weekly window*') "$ck6 / $($ck6Gate -join ' ') / $ck7 / $ck7Ctx"
Check 'no look before the gate''s time; at a look the told folders of long-gone windows are pruned; the setting off removes the gate' (
    $ck8 -eq 'not armed' -and $ck8Out -eq 0 -and $ck9 -eq 'a subagent' -and $ckPruned -and $ck10 -eq 'off' -and -not $ck10Gate) "$ck8 / $ck9 / $ckPruned / $ck10 / $ck10Gate"
Check 'a gate holding an armed key whose window is gone (reset, or the figure under the percent) says "-" again at once, with its next look time' (
    $ck11 -eq 'not armed' -and $ck11Gate -ceq "$ckT -") "$ck11 / $ck11Gate / $ckT"
Check 'a telling that failed leaves no told marker: the chat is told on its next call' (
    $ck12 -eq 'failed' -and $ck12Marker -eq 0 -and $ck13 -eq 'told' -and $ck13Out -eq 1) "$ck12 / $ck12Marker / $ck13 / $ck13Out"
Check 'the 24 hour prune: a told folder of a window that reset 23 hours ago stays, one of 25 hours ago goes' ($ckKept -and $ckWent) "$ckKept $ckWent"
Remove-Item -LiteralPath $script:ChatqCheckpointDir -Recurse -Force -EA SilentlyContinue
$script:ChatqAskCliSeam = $null

# --- the setup window's ask op: the install, no window -------------------------------------------
# (the native window's questions box runs it; the WPF box's checks left with that window, M9)
$script:ChatqAskCliSeam = { param([string[]]$ArgList) $o = ''; if (($ArgList -join ' ') -like '*list --json') { $o = '[]' }; [pscustomobject]@{ Code = 0; Out = $o } }
$cfg = Get-ChatqConfig
if (-not ($cfg.PSObject.Properties['ask'] -and $cfg.ask)) { Set-ChatqProp $cfg 'ask' ([pscustomobject]@{}) }
Set-ChatqProp $cfg.ask 'on' $false
Save-ChatqJson $script:ChatqConfigPath $cfg
Remove-Item -LiteralPath $plugDir -Recurse -Force -EA SilentlyContinue
$awOn = Invoke-ChatqPhoneSetupOp @{ op = 'ask'; on = $true }
Check 'the ask op, on with ask.on off in the file: ok, the plugin written, ask.on set, and the words Set-ChatqNotifyConfig said are the messages' (
    $awOn.ok -and $awOn.on -eq $true -and (Get-ChatqAskConfig).On -and (Test-Path -LiteralPath (Join-Path $plugDir 'chatq-ask\hooks\hooks.json')) -and
    @($awOn.messages | Where-Object { $_.text -like 'questions from the phone on*' }).Count -ge 1) ("$($awOn.ok) $($awOn.on) / $(@($awOn.messages | ForEach-Object { $_.text }) -join ' | ')")
$awOff = Invoke-ChatqPhoneSetupOp @{ op = 'ask'; on = $false }
Check 'the ask op, off: ok, ask.on cleared in the file' ($awOff.ok -and $awOff.on -eq $false -and -not (Get-ChatqAskConfig).On) ("$($awOff.ok) $($awOff.on) / $(@($awOff.messages | ForEach-Object { $_.text }) -join ' | ')")
Remove-Item -LiteralPath $plugDir -Recurse -Force -EA SilentlyContinue
$script:ChatqAskCliSeam = $null

# --- approvals in your own chats, in the same plugin (native/SPEC.md 5.5.9) ----------------------
if (-not $script:ChatqIsWindows) { Write-Host '  skip  approvals in your own chats: Windows only' -ForegroundColor DarkGray }
else {
    $pcOld = @{ E = $env:CHATQ_ENGINE_HOOKS; C = $env:CHATQ_CHATQD }
    $pcExe = Join-Path $sb 'chats-chatqd.exe'
    [System.IO.File]::WriteAllText($pcExe, 'not a real binary')
    $script:ChatqAskCliSeam = {
        param([string[]]$ArgList)
        $line = $ArgList -join ' '
        $script:AkCli.Add($line)
        $o = if ($line -like '*list --json') { '[]' } else { '' }
        [pscustomobject]@{ Code = 0; Out = $o }
    }
    $cfg = Get-ChatqConfig; $cfg.ask.on = $false; $cfg.ask.manual = $false; $cfg.PSObject.Properties.Remove('checkpoint'); $cfg.PSObject.Properties.Remove('permit'); Save-ChatqJson $script:ChatqConfigPath $cfg
    try {
        $pc = & {
            function Invoke-ChatqNativePreflight { param($Exe, $Version) $null }
            $say = { param($r) @($r.Messages | ForEach-Object { $_.Text }) -join ' | ' }
            $env:CHATQ_CHATQD = $pcExe
            $env:CHATQ_ENGINE_HOOKS = 'ps'
            $o = @{}
            $r = Set-ChatqNotifyConfig @{ PermitChats = 'on' }
            $o.NoExe = & $say $r
            $o.NoExeSaved = (Get-ChatqPermitConfig).ChatsSet
            $env:CHATQ_ENGINE_HOOKS = 'native'
            $dfCfg = Get-ChatqConfig
            $dfCfg.PSObject.Properties.Remove('reply')   # a section before this one may have paired a phone
            $o.DfAlone = "$((Get-ChatqPluginWant $dfCfg).Permits) / $(Get-ChatqPermitChatsStatusText $dfCfg)"
            Set-ChatqProp $dfCfg 'reply' ([pscustomobject]@{ on = $true; topic = (Protect-ChatqSecret 'chatq-df'); key = (Protect-ChatqSecret ('A' * 43)) })
            $o.DfPaired = "$((Get-ChatqPluginWant $dfCfg).Permits) / $(Get-ChatqPermitChatsStatusText $dfCfg)"
            Set-ChatqProp $dfCfg 'permit' ([pscustomobject]@{ chats = $false })
            $o.DfOff = "$((Get-ChatqPluginWant $dfCfg).Permits) / $(Get-ChatqPermitChatsStatusText $dfCfg)"
            $off = @{ Ask = $true; Checkpoint = $false; Permits = $false; Any = $true }
            $o.SameOff = ((Get-ChatqAskHooksBlock $off | ConvertTo-Json -Depth 8) -ceq (Get-ChatqAskHooksBlock @{ Ask = $true; Checkpoint = $false; Any = $true } | ConvertTo-Json -Depth 8))
            $both = @{ Ask = $true; Checkpoint = $false; Permits = $true; Any = $true }
            $o.Both = @((Get-ChatqAskHooksBlock $both).PermissionRequest)
            $o.Manual = @((Get-ChatqAskHooksBlock $both -Manual).PermissionRequest)
            $script:AkCli.Clear()
            $r = Set-ChatqNotifyConfig @{ PermitChats = 'on' }
            $o.On = & $say $r
            $o.OnCli = $script:AkCli -join ' | '
            $o.OnSaved = (Get-ChatqPermitConfig).Chats
            $o.OnHooks = Read-ChatqJson (Join-Path $plugDir 'chatq-ask\hooks\hooks.json')
            $o.Desc = [string](Read-ChatqJson (Join-Path $plugDir 'chatq-ask\.claude-plugin\plugin.json')).description
            $o.Status = Get-ChatqAskStatusText -NoCli
            $o.Holds = Get-ChatqPluginHoldsText (Get-ChatqPluginWant)
            $null = Set-ChatqNotifyConfig @{ Ask = 'on' }
            $script:AkCli.Clear()
            $null = Set-ChatqNotifyConfig @{ Ask = 'off' }
            $o.AskOffCli = $script:AkCli -join ' | '
            $o.AskOffHooks = Read-ChatqJson (Join-Path $plugDir 'chatq-ask\hooks\hooks.json')
            $script:AkCli.Clear()
            $r = Set-ChatqNotifyConfig @{ PermitChats = 'off' }
            $o.Off = & $say $r
            $o.OffCli = $script:AkCli -join ' | '
            $o.OffSaved = (Get-ChatqPermitConfig).Chats
            $o
        }
    }
    finally {
        [Environment]::SetEnvironmentVariable('CHATQ_ENGINE_HOOKS', $pcOld.E); [Environment]::SetEnvironmentVariable('CHATQ_CHATQD', $pcOld.C)
        $script:ChatqAskCliSeam = $null
    }
    $pcSq = $pcExe.Replace('\', '/').Replace("'", "'\''")
    $pcCmd = "[ -x '$pcSq' ] && exec '$pcSq' permit-hook --root '$(([string]$script:ChatRoot).Replace('\', '/').Replace("'", "'\''"))'; exit 0"
    Check '-PermitChats on with no chatqd in use: said in one line, and not switched on' (
        $pc.NoExe -like '*approvals in your own chats need chatqd, which is not in use here - not switched on*' -and -not $pc.NoExeSaved) "$($pc.NoExe) / $($pc.NoExeSaved)"
    Check 'approvals nobody set: the hook wanted once a phone is paired, not before, and never after an off' (
        $pc.DfAlone -ceq 'False / on, but no phone is paired - you answer at the PC' -and $pc.DfPaired -like 'True / on - the phone can allow or deny for *' -and
        $pc.DfOff -ceq 'False / off - you answer at the PC') "$($pc.DfAlone) | $($pc.DfPaired) | $($pc.DfOff)"
    Check 'the hooks block: switched off it is what it was; on, the approval hook follows the question hook, and -Manual never holds it' (
        $pc.SameOff -and $pc.Both.Count -eq 2 -and $pc.Both[0].matcher -eq 'AskUserQuestion' -and $pc.Both[1].matcher -ceq '*' -and $pc.Both[1].hooks[0].timeout -eq 43260 -and
        -not $pc.Both[1].hooks[0].Contains('statusMessage') -and $pc.Both[1].hooks[0].command -ceq $pcCmd -and $pc.Manual.Count -eq 1) "$($pc.SameOff) $($pc.Both.Count) $($pc.Manual.Count) / $(if ($pc.Both.Count -gt 1) { $pc.Both[1].hooks[0].command })"
    Check '-PermitChats on: the plugin installed with that hook alone, permit.chats set, the reload and the PC said, and the status does not call it left over' (
        $pc.OnSaved -and $pc.OnCli -like '*plugin install chatq-ask@chatq-local --scope user' -and @($pc.OnHooks.hooks.PSObject.Properties.Name) -join ',' -eq 'PermissionRequest' -and
        @($pc.OnHooks.hooks.PermissionRequest).Count -eq 1 -and $pc.OnHooks.hooks.PermissionRequest[0].matcher -ceq '*' -and $pc.Desc -ceq "chatq: approve Claude's tool calls from your phone" -and
        $pc.On -like '*approvals in your own chats on - open chats pick it up after the VS Code window reloads or the terminal chat restarts; an Allow on the phone runs a command on this PC*' -and
        $pc.Status -eq 'off - the phone shows them, you answer at the PC' -and $pc.Holds -ceq 'the approval hook') "$($pc.OnCli) / $($pc.Desc) / $($pc.On) / $($pc.Status) / $($pc.Holds)"
    Check 'questions off with approvals on: the plugin stays for the approval hook' (
        $pc.AskOffCli -notlike '*uninstall*' -and @($pc.AskOffHooks.hooks.PermissionRequest).Count -eq 1 -and $pc.AskOffHooks.hooks.PermissionRequest[0].matcher -ceq '*') $pc.AskOffCli
    Check '-PermitChats off with nothing else wanting the plugin: cleared and removed' (
        -not $pc.OffSaved -and $pc.OffCli -like '*plugin uninstall chatq-ask@chatq-local*' -and -not (Test-Path -LiteralPath $plugDir) -and
        $pc.Off -like '*approvals in your own chats off - the plugin chatq-ask is removed*') "$($pc.OffCli) / $($pc.Off)"
}

# --- put it all back ------------------------------------------------------------------------
Remove-Item -LiteralPath $akProj -Recurse -Force -EA SilentlyContinue
Remove-Item -LiteralPath (Join-Path (Join-Path $claudeHome 'projects') (Get-Slug $akProj)) -Recurse -Force -EA SilentlyContinue
Restore-TestFile $script:ChatqConfigPath $akCfgWas
Remove-Item -LiteralPath $script:ChatqReplyPath -Force -EA SilentlyContinue
$script:ChatqJoinSeam = $akWas.Join
$script:ChatqDownSeam = $akWas.Down
$script:ChatqAskCache = @{}
$script:ChatqBoardCache = $null
