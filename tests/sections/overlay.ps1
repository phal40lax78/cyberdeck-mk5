# tests/sections/overlay.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'overlay'
# Nothing reaches the network or the real process list: a stand-in for the
# usage endpoint, and one for "is that process still the session".
$script:OvFetches = 0
# the windows reset 90 minutes from here, not from sandbox.ps1's $now: a run
# that reached this section that long after it began read them as reset
$now = [DateTimeOffset]::UtcNow
$liveJson = '{"five_hour":{"utilization":42.0,"resets_at":"' + $now.AddMinutes(90).ToString('o') + '"},"limits":[' +
'{"kind":"session","group":"session","percent":42,"severity":"normal","resets_at":"' + $now.AddMinutes(90).ToString('o') + '","scope":null},' +
'{"kind":"weekly_all","group":"weekly","percent":77,"severity":"warning","resets_at":"' + $now.AddDays(3).ToString('o') + '","scope":null},' +
'{"kind":"weekly_scoped","group":"weekly","percent":0,"severity":"normal","resets_at":null,"scope":{"model":{"display_name":"Opus"}}},' +
'{"kind":"weekly_scoped","group":"weekly","percent":5,"severity":"normal","resets_at":null,"scope":{"model":{"display_name":"Fable"}}}]}'
$script:ChatOverlayUsageSeam = { $script:OvFetches++; @{ Ok = $true; Status = 200; Windows = @(ConvertFrom-ChatqUtilization ($liveJson | ConvertFrom-Json)) } }
$script:ChatqAliveSeam = { param($e) $e.Pid -ne 444 }

# transcripts written the way Claude Code writes them: a last-prompt and an
# ai-title record every turn, then a few more records after them
$projO = Join-Path $work 'projO'
$null = New-Item -ItemType Directory -Path $projO -Force
function New-OverlayChat([string]$Id, [string[]]$Lines, [string]$Proj = $projO) {
    $dir = Join-Path (Join-Path $claudeHome 'projects') (Get-Slug $Proj)
    $null = New-Item -ItemType Directory -Path $dir -Force
    $path = Join-Path $dir "$Id.jsonl"
    [System.IO.File]::WriteAllText($path, ($Lines -join "`n") + "`n", $utf8)
    return $path
}
function OvUser([string]$Text) { [ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = $Text }; uuid = [guid]::NewGuid().ToString() } | ConvertTo-Json -Compress -Depth 5 }
function OvReply { '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"done"}]}}' }
function OvLast([string]$Text) { [ordered]@{ type = 'last-prompt'; lastPrompt = $Text; sessionId = 'x' } | ConvertTo-Json -Compress }
function OvTitle([string]$Text) { [ordered]@{ type = 'ai-title'; aiTitle = $Text; sessionId = 'x' } | ConvertTo-Json -Compress }
function OvTail { '{"type":"system","subtype":"turn_duration","durationMs":1234}' }
function OvPad([int]$Bytes) { '{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"' + ('y' * $Bytes) + '"}]}}' }
$idO1 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a01'
$idO2 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a02'
$idO3 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a03'
$idO4 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a04'
$idO5 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a05'
$idO6 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a06'
$idO7 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a07'
$idO8 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a08'
$pO1 = New-OverlayChat $idO1 @((OvUser 'the very first ask'), (OvReply), (OvPad 3000000), (OvUser 'fix the loader'), (OvReply), (OvLast 'fix the loader'), (OvTitle 'Loader fixes'), (OvTail), (OvTail), (OvTail))
$pO2 = New-OverlayChat $idO2 @((OvUser 'a prompt from before the pad'), (OvReply), (OvPad 3000000), (OvTitle 'Deep chat'), (OvTail))
$pO3 = New-OverlayChat $idO3 @((OvUser 'the real ask'), (OvReply), (OvLast '<command-name>/compact</command-name>'), (OvTitle 'Noisy chat'), (OvTail))
$tCustom = "$tSel custom name"
$null = New-OverlayChat $idO4 @((OvUser 'rename me'), (OvReply), (OvLast 'rename me'), (OvTitle 'Auto title'),
    ([ordered]@{ type = 'custom-title'; customTitle = $tCustom; sessionId = $idO4 } | ConvertTo-Json -Compress), (OvTail))

$script:ChatOverlayBytesRead = 0
$r = Find-ChatTailRecords $pO1
Check 'the newest prompt and title come from the last 256 KB of a 3 MB chat' ($r.Prompt -eq 'fix the loader' -and $r.PromptKind -eq 'last' -and $r.AiTitle -eq 'Loader fixes' -and $script:ChatOverlayBytesRead -le 262144) "$($r.Prompt) / $($r.AiTitle) / $($script:ChatOverlayBytesRead) bytes"
$r = Find-ChatTailRecords $pO2
Check 'with no record after a 3 MB line, it reads back past it' ($r.Prompt -eq 'a prompt from before the pad' -and $r.PromptKind -eq 'user' -and $r.AiTitle -eq 'Deep chat') "$($r.Prompt) / $($r.AiTitle)"
$r = Find-ChatTailRecords $pO2 -Budget 1MB
Check 'a budget stops it, keeping the title it found' (-not $r.Prompt -and $r.AiTitle -eq 'Deep chat' -and $r.Scanned -le 1MB + 262144) "$($r.Prompt) / $($r.Scanned)"
$r = Find-ChatTailRecords $pO3
Check 'a last-prompt that is machinery falls back to the real prompt' ($r.Prompt -eq 'the real ask') $r.Prompt
# a Hangul prompt cut by the first block's edge one byte into a character
$hg = (U '\uD55C\uAE00') * 300
$lead = '{"type":"last-prompt","lastPrompt":"'
$lpLine = $lead + $hg + '","sessionId":"x"}'
$ttLine = OvTitle 'Boundary'
$fill = 262144 - ($utf8.GetByteCount($lpLine) + 1 - ($utf8.GetByteCount($lead) + 1)) - ($utf8.GetByteCount($ttLine) + 1)
$padLine = '{"type":"system","pad":"' + ('z' * ($fill - 27)) + '"}'
$pO5 = New-OverlayChat $idO5 @((OvUser 'earlier'), (OvReply), $lpLine, $ttLine, $padLine)
$r = Find-ChatTailRecords $pO5
Check 'a UTF-8 character cut by a block edge is put back together' ($r.Prompt -eq $hg -and $r.AiTitle -eq 'Boundary' -and $r.Scanned -gt 262144) "$($r.Prompt.Length) chars, $($r.Scanned) bytes"

# a slash command, the way /compact goes: taken off the queue with no record
# while it runs, then written after the fact - and the last-prompt records
# after it go on naming the prompt before. Written by hand: 5.1's
# ConvertTo-Json would escape the angle brackets Claude Code writes as is.
function OvQueue([string]$Op, [datetime]$At) { '{"type":"queue-operation","operation":"' + $Op + '","timestamp":"' + $At.ToUniversalTime().ToString('o') + '","sessionId":"x"}' }
function OvStamp($At) { if ($At) { ',"timestamp":"' + ([datetime]$At).ToUniversalTime().ToString('o') + '"' } else { '' } }
function OvCommand([string]$Name, [string]$Rest = '', $At = $null) { '{"type":"user","message":{"role":"user","content":"<command-name>/' + $Name + '</command-name>\n            <command-message>' + $Name + '</command-message>\n            <command-args>' + $Rest + '</command-args>"},"uuid":"' + [guid]::NewGuid() + '"' + (OvStamp $At) + '}' }
function OvUserAt([string]$Text, $At) { '{"type":"user","message":{"role":"user","content":"' + $Text + '"},"uuid":"' + [guid]::NewGuid() + '"' + (OvStamp $At) + '}' }
$idO9 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a09'
$tq = (Get-Date).AddSeconds(-40)
$pO9 = New-OverlayChat $idO9 @((OvUser 'continue'), (OvReply), (OvLast 'continue'), (OvTitle 'Compacting chat'), (OvTail), (OvQueue 'enqueue' $tq), (OvQueue 'dequeue' $tq))
$r = Find-ChatTailRecords $pO9
Check 'while a command runs, what it took off the queue is marked pending' ($r.Prompt -eq 'continue' -and $r.Pending -and [Math]::Abs($r.Pending - [DateTimeOffset]::new($tq).ToUnixTimeMilliseconds()) -lt 1000) "$($r.Prompt) / $($r.Pending)"
$cx9 = New-ChatOverlayContext
$s9 = [pscustomobject]@{ SessionId = $idO9; Cwd = $projO }
Update-ChatOverlayText $cx9 $s9
# a message queued meanwhile: what was added holds no dequeue, and nothing
# that ends one
[System.IO.File]::AppendAllText($pO9, (OvQueue 'enqueue' (Get-Date)) + "`n", $utf8)
Update-ChatOverlayText $cx9 $s9
Check 'and stays pending while the transcript grows by records that end nothing' (
    $cx9.Text[$idO9].Pending -and [Math]::Abs($cx9.Text[$idO9].Pending - [DateTimeOffset]::new($tq).ToUnixTimeMilliseconds()) -lt 1000) "$($cx9.Text[$idO9].Pending)"
$after = @((OvLast 'continue'), (OvTitle 'Compacting chat'), '{"type":"system","subtype":"compact_boundary","content":"Conversation compacted"}',
    '{"type":"user","isCompactSummary":true,"isVisibleInTranscriptOnly":true,"message":{"role":"user","content":"This session is being continued from a previous conversation."}}',
    '{"type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>Caveat: the messages below were generated by the user</local-command-caveat>"}}',
    (OvCommand 'compact' '' $tq), '{"type":"user","message":{"role":"user","content":"<local-command-stdout>Compacted </local-command-stdout>"}}',
    (OvLast 'continue'), (OvTitle 'Compacting chat'), (OvTail), ('{"type":"system","pad":"' + ('z' * 100000) + '"}'))
[System.IO.File]::AppendAllText($pO9, (($after -join "`n") + "`n"), $utf8)
$r = Find-ChatTailRecords $pO9
Check 'once it ends, the command is the newest thing sent - not the summary, not the prompt before' ($r.Prompt -eq '/compact' -and $r.PromptKind -eq 'command' -and -not $r.Pending) "$($r.Prompt) / $($r.PromptKind) / $($r.Pending)"
Update-ChatOverlayText $cx9 $s9
# 100 KB on, the command is far behind the next read, which takes only what
# was added: from where the last whole line read ended
$grew = (((OvLast 'continue'), (OvTail)) -join "`n") + "`n"
[System.IO.File]::AppendAllText($pO9, $grew, $utf8)
$script:ChatOverlayBytesRead = 0
Update-ChatOverlayText $cx9 $s9
Check 'and stays so while only the old last-prompt is written again, read alone' (
    $cx9.Text[$idO9].Prompt -eq '/compact' -and -not $cx9.Text[$idO9].Pending -and $script:ChatOverlayBytesRead -eq $utf8.GetByteCount($grew)) (
    "$($cx9.Text[$idO9].Prompt) / $($script:ChatOverlayBytesRead) bytes read, $($utf8.GetByteCount($grew)) added")
# the same words as the prompt before, typed again: newer by its timestamp
[System.IO.File]::AppendAllText($pO9, (((OvUserAt 'continue' (Get-Date)), (OvReply), (OvLast 'continue'), (OvTail)) -join "`n") + "`n", $utf8)
Update-ChatOverlayText $cx9 $s9
Check 'the prompt before, typed again, takes the command''s place' ($cx9.Text[$idO9].Prompt -eq 'continue' -and $cx9.Text[$idO9].PromptKind -ne 'command') "$($cx9.Text[$idO9].Prompt) / $($cx9.Text[$idO9].PromptKind)"
[System.IO.File]::AppendAllText($pO9, (((OvUser 'next ask'), (OvReply), (OvLast 'next ask'), (OvTail)) -join "`n") + "`n", $utf8)
Update-ChatOverlayText $cx9 $s9
Check 'until a prompt is typed after it' ($cx9.Text[$idO9].Prompt -eq 'next ask') $cx9.Text[$idO9].Prompt
# a command read with no last-prompt beside it: the next read's, naming the
# prompt before as ever, is matched against the one read before the command
$idO13 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a13'
$pO13 = New-OverlayChat $idO13 @((OvUser 'continue'), (OvReply), (OvLast 'continue'), (OvTitle 'Command chat'), (OvTail))
$cx13 = New-ChatOverlayContext
$s13 = [pscustomobject]@{ SessionId = $idO13; Cwd = $projO }
Update-ChatOverlayText $cx13 $s13
[System.IO.File]::AppendAllText($pO13, (((OvCommand 'compact' '' $tq), '{"type":"user","message":{"role":"user","content":"<local-command-stdout>Compacted </local-command-stdout>"}}') -join "`n") + "`n", $utf8)
Update-ChatOverlayText $cx13 $s13
$cmd13 = $cx13.Text[$idO13].Prompt
[System.IO.File]::AppendAllText($pO13, (((OvLast 'continue'), (OvTail)) -join "`n") + "`n", $utf8)
Update-ChatOverlayText $cx13 $s13
Check 'a command read alone stays the newest thing sent as the old last-prompt is written after it' (
    $cmd13 -eq '/compact' -and $cx13.Text[$idO13].Prompt -eq '/compact' -and $cx13.Text[$idO13].PromptKind -eq 'command') (
    "$cmd13 / $($cx13.Text[$idO13].Prompt) / $($cx13.Text[$idO13].PromptKind)")
# a line still being written as a read comes: the next read starts at its
# beginning, and takes it whole
$idO12 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a12'
$pO12 = New-OverlayChat $idO12 @((OvUser 'first ask'), (OvReply), (OvLast 'first ask'), (OvTitle 'Cut chat'), (OvTail))
$cx12 = New-ChatOverlayContext
$s12 = [pscustomobject]@{ SessionId = $idO12; Cwd = $projO }
Update-ChatOverlayText $cx12 $s12
$cutLine = OvLast 'second ask'
[System.IO.File]::AppendAllText($pO12, $cutLine.Substring(0, 20), $utf8)
Update-ChatOverlayText $cx12 $s12
$cutHalf = $cx12.Text[$idO12].Prompt
[System.IO.File]::AppendAllText($pO12, $cutLine.Substring(20) + "`n", $utf8)
Update-ChatOverlayText $cx12 $s12
Check 'a line still being written as one read comes is taken whole by the next' ($cutHalf -eq 'first ask' -and $cx12.Text[$idO12].Prompt -eq 'second ask') "$cutHalf / $($cx12.Text[$idO12].Prompt)"
# when the chat was last at work: its newest timestamped record's time -
# not the records with none that opening it writes after
$idO14 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a14'
$tSaid = (Get-Date).AddMinutes(-70)
$pO14 = New-OverlayChat $idO14 @((OvUserAt 'old ask' $tSaid.AddSeconds(-30)),
    ('{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"done"}]}' + (OvStamp $tSaid) + '}'),
    (OvLast 'old ask'), (OvTitle 'Old chat'), (OvTail))
$saidMs = [DateTimeOffset]::new($tSaid).ToUnixTimeMilliseconds()
$r = Find-ChatTailRecords $pO14
Check 'ActiveAt is the newest timestamped record''s time' ($r.ActiveAt -and [Math]::Abs($r.ActiveAt - $saidMs) -lt 1000) "$($r.ActiveAt) vs $saidMs"
$cx14 = New-ChatOverlayContext
$s14 = [pscustomobject]@{ SessionId = $idO14; Cwd = $projO }
Update-ChatOverlayText $cx14 $s14
[System.IO.File]::AppendAllText($pO14, (((OvLast 'old ask'), '{"type":"cost-state","sessionId":"x"}', '{"type":"mode","mode":"normal","sessionId":"x"}') -join "`n") + "`n", $utf8)
Update-ChatOverlayText $cx14 $s14
Check 'and stays so as reopening the chat writes records with no time' (
    $cx14.Text[$idO14].ActiveAt -and [Math]::Abs($cx14.Text[$idO14].ActiveAt - $saidMs) -lt 1000) "$($cx14.Text[$idO14].ActiveAt) vs $saidMs"
# a chat opened with nothing sent has no transcript yet: looked for again
# every 30 s - and every 2 s once at work, as its first prompt writes one,
# which the window's note of it waits on
$idO15 = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a15'
$cx15 = New-ChatOverlayContext
$s15 = [pscustomobject]@{ SessionId = $idO15; Cwd = $projO; Status = 'idle' }
Update-ChatOverlayText $cx15 $s15
$miss15 = $cx15.Missing.ContainsKey($idO15) -and -not $cx15.Text[$idO15].Path
$null = New-OverlayChat $idO15 @((OvUser 'first prompt'), (OvLast 'first prompt'))
$cx15.Missing[$idO15] = (Get-Date).AddSeconds(-3)
Update-ChatOverlayText $cx15 $s15
$idle15 = $cx15.Text[$idO15].Path
$s15.Status = 'busy'
Update-ChatOverlayText $cx15 $s15
Check 'a chat with no transcript yet: looked for again every 30 s, and every 2 s once at work' (
    $miss15 -and -not $idle15 -and $cx15.Text[$idO15].Path -and $cx15.Text[$idO15].Prompt -eq 'first prompt' -and -not $cx15.Missing.ContainsKey($idO15)) (
    "$miss15 / $idle15 / $($cx15.Text[$idO15].Path) / $($cx15.Text[$idO15].Prompt)")
$pO10 = New-OverlayChat '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a10' @((OvUser 'first'), (OvCommand 'model' 'opus[1m]'), (OvUser 'after the switch'), (OvReply), (OvLast 'after the switch'), (OvTitle 'Switched'), (OvTail))
$r = Find-ChatTailRecords $pO10
Check 'a prompt after a command wins, arguments read with the command' ($r.Prompt -eq 'after the switch' -and $r.After -and (Read-ClaudeSlashCommand (OvCommand 'model' 'opus[1m]')) -eq '/model opus[1m]') "$($r.Prompt) / $($r.After)"
# 2.1.334 writes a command typed with its message tag first, marked typed,
# and the skill's text after it
$pO16 = New-OverlayChat '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a16' @((OvUser 'push'), (OvReply), (OvLast 'push'), (OvTitle 'Typed command'),
    '{"type":"user","message":{"role":"user","content":"<command-message>clean-thread</command-message>\n<command-name>/clean-thread</command-name>"},"origin":{"kind":"human"},"uuid":"c16"}',
    '{"type":"user","isMeta":true,"message":{"role":"user","content":[{"type":"text","text":"Base directory for this skill: C:\\x"}]},"uuid":"m16"}',
    (OvLast 'push'), (OvTail))
$r = Find-ChatTailRecords $pO16
Check 'a command typed, its message tag first and marked typed, is the newest thing sent' ($r.Prompt -eq '/clean-thread' -and $r.PromptKind -eq 'command' -and -not $r.After) "$($r.Prompt) / $($r.PromptKind) / $($r.After)"
Check 'a skill the model loads is no command typed' ($null -eq (Read-ClaudeSlashCommand '{"type":"user","message":{"role":"user","content":"<command-message>workflow-authoring</command-message>\n<command-name>workflow-authoring</command-name>"}}'))
$pend = @{ Path = 'x'; AiTitle = 't'; Prompt = 'continue'; PromptKind = 'last'; Pending = [DateTimeOffset]::new((Get-Date).AddSeconds(-30)).ToUnixTimeMilliseconds() }
$mkS = { param($st) [pscustomobject]@{ SessionId = 'p1'; Pid = 1; Status = $st; Cwd = 'C:\p\one'; StatusUpdatedAt = 1 } }
$rb = @(Get-ChatOverlayRows -Sessions @(& $mkS 'busy') -Texts @{ p1 = $pend })[0]
$ri = @(Get-ChatOverlayRows -Sessions @(& $mkS 'idle') -Texts @{ p1 = $pend })[0]
Check 'a chat working on a command not yet written says so, not the prompt before' ($rb.prompt -eq $script:ChatOverlayPendingText -and $rb.promptKind -eq 'pending' -and $ri.prompt -eq 'continue') "$($rb.prompt) / $($ri.prompt)"
$tqMs = [DateTimeOffset]::new($tq).ToUnixTimeMilliseconds()
Check 'what was last typed into an open chat is kept: the prompt typed after the command, not the command' (
    $cx9.Text[$idO9].TypedAt -and [int64]$cx9.Text[$idO9].TypedAt -gt $tqMs + 30000) "$($cx9.Text[$idO9].TypedAt) vs $tqMs"

# a job waiting on you whose chat you went on in yourself: skipped, as a
# reply from the phone skips it - the overlay went on saying "needs you"
$idAn1 = 'a0a0a0a0-0000-4000-8000-0000000000a1'
$idAn2 = 'a0a0a0a0-0000-4000-8000-0000000000a2'
$idAn3 = 'a0a0a0a0-0000-4000-8000-0000000000a3'
$pAn1 = New-FakeChat $projA $idAn1 'Answered in VS Code' 1 @('first ask')
$pAn2 = New-FakeChat $projA $idAn2 'Answered then closed' 1 @('first ask')
$pAn3 = New-FakeChat $projA $idAn3 'Still waiting on you' 1 @('first ask')
$mkAn = {
    param($Id, $Path)
    $j = (New-ChatqJob -Row (Get-ChatqRowById $Id -Path $Path) -Prompt 'from the phone' -Rule 'picked').Job
    Complete-ChatqJob $j 'needs-input' ([pscustomobject]@{ kind = 'needs-input'; reason = 'denied Bash(x)' }) 'test'
    Find-ChatqJob $j.id
}
$jAn1 = & $mkAn $idAn1 $pAn1
$jAn2 = & $mkAn $idAn2 $pAn2
$jAn3 = & $mkAn $idAn3 $pAn3
$endMs = ConvertTo-ChatOverlayMs (ConvertTo-ChatqDate $jAn1.endedAt)
Check 'a job waiting on you is answered only by something typed into its chat after it stopped' (
    -not (Test-ChatqJobAnswered $jAn1 ($endMs - 1000)) -and (Test-ChatqJobAnswered $jAn1 ($endMs + 1000)) -and -not (Test-ChatqJobAnswered $jAn1 $null) -and
    -not (Test-ChatqJobAnswered ([pscustomobject]@{ state = 'done'; endedAt = $jAn1.endedAt }) ($endMs + 1000)))
$cxA = New-ChatOverlayContext
$cxA.Jobs = @(@($jAn1, $jAn2, $jAn3) | ForEach-Object { [pscustomobject]@{ Job = $_; First = 'from the phone' } })
$cxA.Text[$idAn1] = @{ TypedAt = $endMs - 5000 }
$an0 = @(Close-ChatqAnsweredJobs $cxA)
# typed into the open one since; the closed one answered in its transcript
$cxA.Text[$idAn1] = @{ TypedAt = $endMs + 5000 }
[System.IO.File]::AppendAllText($pAn2, (OvUserAt 'answered, then closed' ((Get-Date).AddSeconds(3))) + "`n", $utf8)
$an1 = @(Close-ChatqAnsweredJobs $cxA)
$sAn1 = Find-ChatqJob $jAn1.id
$sAn2 = Find-ChatqJob $jAn2.id
$sAn3 = Find-ChatqJob $jAn3.id
Check 'a job waiting on you whose chat was typed into since - open, or closed again - is skipped as answered in the chat; one nobody answered waits on' (
    $an0.Count -eq 0 -and $an1.Count -eq 2 -and $sAn1.state -eq 'skipped' -and $sAn1.result.reason -eq 'answered in the chat' -and
    $sAn2.state -eq 'skipped' -and $sAn3.state -eq 'needs-input') "$($an0.Count) $($an1.Count) $($sAn1.state) $($sAn2.state) $($sAn3.state)"
# no overlay running: the phone's Status (and chatqlist) close it themselves
# as they list - a chat that never moved since is not read, nor closed
$null = Get-ChatqPhoneStatusReport
$sAn3 = Find-ChatqJob $jAn3.id
[System.IO.File]::AppendAllText($pAn3, (OvUserAt 'answered with no overlay' ((Get-Date).AddSeconds(3))) + "`n", $utf8)
$stAn1 = Get-ChatqPhoneStatusReport
$sAn3b = Find-ChatqJob $jAn3.id
Check 'with no overlay, the phone''s Status skips a job answered in its chat before it lists, and leaves one nobody answered' (
    $sAn3.state -eq 'needs-input' -and $sAn3b.state -eq 'skipped' -and $sAn3b.result.reason -eq 'answered in the chat' -and
    $stAn1 -notmatch "(?m)^#$($jAn3.seq) .*needs you") "$($sAn3.state) $($sAn3b.state) / $stAn1"
# a chat that moved after its job stopped - written to, a title say - with
# nothing typed in it: read, and the job waits on
$idAn5 = 'a0a0a0a0-0000-4000-8000-0000000000a5'
$pAn5 = New-FakeChat $projA $idAn5 'Moved, nobody typed' 1 @('first ask')
$jAn5 = & $mkAn $idAn5 $pAn5
Start-Sleep -Milliseconds 50
[System.IO.File]::AppendAllText($pAn5, (([ordered]@{ type = 'ai-title'; aiTitle = 'Moved, nobody typed'; sessionId = $idAn5 } | ConvertTo-Json -Compress) + "`n"), $utf8)
$movedAn5 = (Get-Item -LiteralPath $pAn5).LastWriteTimeUtc -gt (ConvertTo-ChatqDate $jAn5.endedAt).ToUniversalTime()
$syAn5 = @(Sync-ChatqAnsweredJobs @(Find-ChatqJob $jAn5.id))
$sAn5 = Find-ChatqJob $jAn5.id
Check 'a job whose chat moved since it stopped, with nothing typed into it, is not closed' ($movedAn5 -and $syAn5.Count -eq 0 -and $sAn5.state -eq 'needs-input') "$movedAn5 $($syAn5.Count) $($sAn5.state)"
$null = Remove-ChatqJob $sAn5 'test'
Remove-Item -LiteralPath $pAn5 -Force
# chatqlist the same, before it prints a line
$idAn4 = 'a0a0a0a0-0000-4000-8000-0000000000a4'
$pAn4 = New-FakeChat $projA $idAn4 'Answered before the list' 1 @('first ask')
$jAn4 = & $mkAn $idAn4 $pAn4
[System.IO.File]::AppendAllText($pAn4, (OvUserAt 'answered, then chatqlist' ((Get-Date).AddSeconds(3))) + "`n", $utf8)
$lsAn4 = (Write-ChatqList 6>&1 | Out-String -Width 400)
$sAn4 = Find-ChatqJob $jAn4.id
Check 'with no overlay, chatqlist skips a job answered in its chat before it lists it' (
    $sAn4.state -eq 'skipped' -and $sAn4.result.reason -eq 'answered in the chat' -and
    $lsAn4 -match "#$($jAn4.seq) Answered before the list \S+ answered in the chat" -and
    $lsAn4 -notmatch "Answered before the list[^#]*needs you") "$($sAn4.state) / $lsAn4"
foreach ($x in $jAn1, $jAn2, $jAn3, $jAn4) { $null = Remove-ChatqJob (Find-ChatqJob $x.id) 'test' }
Remove-Item -LiteralPath $pAn1, $pAn2, $pAn3, $pAn4 -Force

# the registry: four sessions and a dead one, and a .key locked the way a
# live session holds it - reading it would throw
$sessDir = Join-Path $claudeHome 'sessions'
$null = New-Item -ItemType Directory -Path $sessDir -Force
$nowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
function Set-OvSession([int]$ProcId, [string]$Sid, [string]$Status, [double]$MinutesAgo, $WaitingFor = $null, [string]$Name = 'derived-name', [string]$Kind = 'interactive',
    [string]$Entrypoint = 'claude-vscode') {
    $o = [ordered]@{ pid = $ProcId; sessionId = $Sid; cwd = $projO; startedAt = $nowMs - 3600000; procStart = '134346197461820071'; kind = $Kind
        entrypoint = $Entrypoint; pidDomain = "win32:$([Environment]::MachineName)"; name = $Name; status = $Status
        updatedAt = $nowMs - [int64]($MinutesAgo * 60000); statusUpdatedAt = $nowMs - [int64]($MinutesAgo * 60000) }
    if ($WaitingFor) { $o.waitingFor = $WaitingFor }
    [System.IO.File]::WriteAllText((Join-Path $sessDir "$ProcId.json"), ($o | ConvertTo-Json -Compress), $utf8)
}
Set-OvSession 111 $idO1 'waiting' 5 'permission'
Set-OvSession 112 $idO1 'idle' 40
Set-OvSession 222 $idO4 'busy' 1
Set-OvSession 333 $idO3 'idle' 30
Set-OvSession 444 $idO2 'busy' 2
Set-OvSession 555 $idO6 'busy' 2 $null 'fresh-chat-1a'
Set-OvSession 666 $idO7 'idle' 3
Set-OvSession 777 $idO8 'busy' 1 $null 'x' 'print'
$keyFile = Join-Path $sessDir '111.0fb15029164cbeb453ceb405db09b1caeff7424a77491bfef6e933a8e0cc3172.key'
[System.IO.File]::WriteAllText($keyFile, 'secret', $utf8)
$keyLock = [System.IO.File]::Open($keyFile, 'Open', 'ReadWrite', 'None')
try {
    $reg = @(Read-ChatqSessionRegistry $sessDir @{})
    $ctx = New-ChatOverlayContext
    $snap = Invoke-ChatOverlayCycle $ctx -Peek
}
finally { $keyLock.Dispose() }
Check 'the registry reads <pid>.json only, never the .key' ($reg.Count -eq 8 -and -not $snap.header.error) "$($reg.Count) $($snap.header.error)"
$row = { param($id) @($snap.rows | Where-Object { $_.sessionId -eq $id -and $_.kind -eq 'session' })[0] }
$r1 = & $row $idO1
Check 'a chat open in two windows is one row, at its more urgent state' ($r1 -and $r1.status -eq 'waiting' -and @($r1.pids).Count -eq 2 -and $r1.rank -eq 0) "$($r1.status) $(@($r1.pids) -join ',')"
Check 'its row: project, title, newest prompt, what it waits on' ($r1.project -eq 'projO' -and $r1.title -eq 'Loader fixes' -and $r1.prompt -eq 'fix the loader' -and $r1.stateText -like 'permission *') "$($r1.project) | $($r1.title) | $($r1.prompt) | $($r1.stateText)"
Check 'where it runs, from the registry''s entrypoint: a VS Code panel, in the snapshot the view key is made of' (
    $r1.where -eq 'vscode' -and $ctx.ViewSig -like '*"where":"vscode"*') "$($r1.where)"
# a rewrite that leaves the status alone (a limit reset rewrites them all)
# stamps statusUpdatedAt anew; the timer keeps the time the status began
$suDir = Join-Path $claudeHome 'sessions-su'
$null = New-Item -ItemType Directory -Force $suDir
$suWrite = { param($st, $at, $pad) [System.IO.File]::WriteAllText((Join-Path $suDir '901.json'), (@{ pid = 901; sessionId = 'su1'; status = $st; updatedAt = $at; statusUpdatedAt = $at; name = $pad } | ConvertTo-Json -Compress), $utf8) }
$suCache = @{}
& $suWrite 'busy' 1000 'a'
$su0 = @(Read-ChatqSessionRegistry $suDir $suCache)[0].StatusUpdatedAt
& $suWrite 'busy' 9000 'ab'
$su1 = @(Read-ChatqSessionRegistry $suDir $suCache)[0].StatusUpdatedAt
& $suWrite 'idle' 9500 'abc'
$su2 = @(Read-ChatqSessionRegistry $suDir $suCache)[0].StatusUpdatedAt
Check 'a registry rewrite in the same status keeps its time; a new status takes the new one' ($su0 -eq 1000 -and $su1 -eq 1000 -and $su2 -eq 9500) "$su0 $su1 $su2"
$wS = @(
    [pscustomobject]@{ SessionId = 'e-vs'; Pid = 1; Status = 'idle'; Cwd = 'C:\p\one'; StatusUpdatedAt = 1; Entrypoint = 'claude-vscode' }
    [pscustomobject]@{ SessionId = 'e-cli'; Pid = 2; Status = 'idle'; Cwd = 'C:\p\two'; StatusUpdatedAt = 1; Entrypoint = 'cli' }
    [pscustomobject]@{ SessionId = 'e-none'; Pid = 3; Status = 'idle'; Cwd = 'C:\p\three'; StatusUpdatedAt = 1 }
    # claude -p, chatq's queued prompt among them: a run, not a terminal
    [pscustomobject]@{ SessionId = 'e-sdk'; Pid = 4; Status = 'busy'; Cwd = 'C:\p\five'; StatusUpdatedAt = 1; Entrypoint = 'sdk-cli' }
    [pscustomobject]@{ SessionId = 'e-ts'; Pid = 5; Status = 'busy'; Cwd = 'C:\p\six'; StatusUpdatedAt = 1; Entrypoint = 'sdk-ts' }
    # a run going in beside a window's copy wins the mark, whichever comes first
    [pscustomobject]@{ SessionId = 'e-both'; Pid = 6; Status = 'idle'; Cwd = 'C:\p\seven'; StatusUpdatedAt = 1; Entrypoint = 'claude-vscode' }
    [pscustomobject]@{ SessionId = 'e-both'; Pid = 7; Status = 'busy'; Cwd = 'C:\p\seven'; StatusUpdatedAt = 1; Entrypoint = 'sdk-cli' }
)
$wT = @{ 'e-vs' = @{ Path = 'x'; AiTitle = 'a' }; 'e-cli' = @{ Path = 'x'; AiTitle = 'b' }; 'e-none' = @{ Path = 'x'; AiTitle = 'c' }; 'e-sdk' = @{ Path = 'x'; AiTitle = 'd' }
    'e-ts' = @{ Path = 'x'; AiTitle = 'e' }; 'e-both' = @{ Path = 'x'; AiTitle = 'f' } }
$wJ = @([pscustomobject]@{ First = 'x'; Job = [pscustomobject]@{ id = 'jw'; seq = 1; state = 'queued'; provider = 'claude'; sessionId = 'gone'; title = 't'; cwd = 'C:\p\four'; createdAt = $null } })
$wR = @(Get-ChatOverlayRows -Sessions $wS -Texts $wT -Jobs $wJ)
$wOf = { param($k) [string](@($wR | Where-Object { $_.key -eq $k })[0].where) }
Check 'claude-vscode is a VS Code panel, an SDK entrypoint (claude -p) a run, any other a terminal, none nothing; a run beside a window wins; a job runs nowhere' (
    (& $wOf 's:e-vs') -eq 'vscode' -and (& $wOf 's:e-cli') -eq 'terminal' -and (& $wOf 's:e-none') -eq '' -and (& $wOf 'j:jw') -eq '' -and
    (& $wOf 's:e-sdk') -eq 'run' -and (& $wOf 's:e-ts') -eq 'run' -and (& $wOf 's:e-both') -eq 'run' -and
    (Get-ChatOverlayWhere 'sdk-py') -eq 'run' -and (Get-ChatOverlayWhere 'SDK-CLI') -eq 'terminal') (($wR | ForEach-Object { "$($_.key)=$($_.where)" }) -join ' ')
Check 'a rename wins over the generated title' ((& $row $idO4).title -eq $tCustom) (& $row $idO4).title
Check 'a registry entry whose process is gone has no row' (-not (& $row $idO2))
Check 'a working chat with no transcript yet shows the registry name' ((& $row $idO6).title -eq 'fresh-chat-1a')
Check 'an idle one with none - a new chat tab - has no row' (-not (& $row $idO7))
Check 'chatq''s own claude -p runs are not chats' (-not (& $row $idO8))
$ranks = @($snap.rows | ForEach-Object { [int]$_.rank })
Check 'rows run most urgent first' ((($ranks | Sort-Object) -join ',') -eq ($ranks -join ',')) ($ranks -join ',')
Check 'the snapshot counts what the rows show' ($snap.counts.waiting -eq 1 -and $snap.counts.busy -eq 2 -and $snap.counts.idle -eq 1) ($snap.counts | ConvertTo-Json -Compress)
$u = @($snap.header.usage | Where-Object { $_.provider -eq 'Claude' })[0]
Check 'usage live at the top: 5h, week, and one model''s week once used' ($u.source -eq 'live' -and (@($u.windows | ForEach-Object { "$($_.label) $($_.percent)" }) -join ',') -eq '5h 42,week 77,Fable week 5') (@($u.windows | ForEach-Object { "$($_.label) $($_.percent)" }) -join ',')
Check 'with the server''s own colour for each window' (@($u.windows)[1].severity -eq 'warning' -and @($u.windows)[0].resetsAt -gt $nowMs)
Check 'config in the snapshot is the overlay''s alone' ((@($snap.config.PSObject.Properties.Name) -notcontains 'join') -and (@($snap.config.PSObject.Properties.Name) -contains 'hotkey'))
$fetched = $script:OvFetches
$null = Invoke-ChatOverlayCycle $ctx -Peek
Check 'the endpoint is not asked again on the next pass' ($script:OvFetches -eq $fetched) "$fetched -> $($script:OvFetches)"
$ctx.Live.Windows[0].ResetsAt = (Get-Date).AddSeconds(-10)
$ctx.Live.At = (Get-Date).AddMinutes(-2)
$gone = ConvertTo-ChatOverlayUsage 'Claude' 'live' $ctx.Live (Get-Date) $null @{}
$null = Invoke-ChatOverlayCycle $ctx -Peek
Check 'a window whose reset passed reads empty, and is asked about at once' (@($gone.windows)[0].percent -eq 0 -and $null -eq @($gone.windows)[0].resetsAt -and $script:OvFetches -eq $fetched + 1) "$fetched -> $($script:OvFetches)"
# two traps of the same kind: an if that yields an empty array assigns $null
$cq = New-ChatOverlayContext
$null = Invoke-ChatOverlayCycle $cq
$sq1 = Invoke-ChatOverlayCycle $cq
Check 'passes with no command in them queue no command' ($cq.Commands.Count -eq 0 -and @($sq1.commands).Count -eq 0) "$($cq.Commands.Count)"
$cxWas = $script:ChatCodexHome
$script:ChatCodexHome = Join-Path $sb 'no-codex-here'
$un = try { @(Update-ChatOverlayUsage (New-ChatOverlayContext) $true) } catch { "threw: $($_.Exception.Message)" }
$script:ChatCodexHome = $cxWas
Check 'a machine with no Codex at all still gets Claude''s usage' (@($un | Where-Object { $_.provider -eq 'Claude' }).Count -eq 1 -and -not @($un | Where-Object { $_.provider -eq 'Codex' }).Count) "$un"
# the transcript grew: only the new part is read. The slice set wide: a chat
# read before is passed over once it runs out, and a slow machine's pass
# could use it up before the chat's turn
[System.IO.File]::AppendAllText($pO1, ((@((OvUser 'now the tests'), (OvReply), (OvLast 'now the tests'), (OvTitle 'Loader fixes and tests'), (OvTail)) -join "`n") + "`n"), $utf8)
$script:ChatOverlayBytesRead = 0
$sliceWas = $script:ChatOverlaySliceMs
$script:ChatOverlaySliceMs = 60000
$snap = Invoke-ChatOverlayCycle $ctx -Peek
$script:ChatOverlaySliceMs = $sliceWas
$r1 = & $row $idO1
Check 'a transcript that grew is read from where it was, no further' ($r1.prompt -eq 'now the tests' -and $r1.title -eq 'Loader fixes and tests' -and $script:ChatOverlayBytesRead -lt 70000) "$($r1.prompt) | $($r1.title) | $($script:ChatOverlayBytesRead)"
Remove-Item -LiteralPath (Join-Path $sessDir '112.json')
$ctx.AliveAt = [datetime]::MinValue
$snap = Invoke-ChatOverlayCycle $ctx -Peek
Check 'a window closing leaves the chat''s other one' (@((& $row $idO1).pids).Count -eq 1)
# -Print marks a chat in a terminal; one in VS Code is not marked
Set-OvSession 889 $idO3 'idle' 30 $null 'derived-name' 'interactive' 'cli'
Remove-Item -LiteralPath (Join-Path $sessDir '333.json')
$prOut = (@(Write-ChatOverlayPrint 6>&1 | ForEach-Object { "$_" }) -join '')
# and a print-mode run's - a queued prompt - with a mark of its own
Set-OvSession 889 $idO3 'busy' 30 $null 'derived-name' 'interactive' 'sdk-cli'
$prRun = (@(Write-ChatOverlayPrint 6>&1 | ForEach-Object { "$_" }) -join '')
Remove-Item -LiteralPath (Join-Path $sessDir '889.json')
Set-OvSession 333 $idO3 'idle' 30
# a VS Code window's tasks, a line each: the running one, its queue, then
# those that ended
New-ChatqDir $script:ChatTasksDir
$prTask = Join-Path $script:ChatTasksDir "$PID.json"
[System.IO.File]::WriteAllText($prTask, '{"v":1,"window":"projO","running":[{"id":1,"name":"Package","start":1,"folder":"projO"}],"queued":[{"id":2,"name":"Install","folder":"projO"}],"held":[],"ended":[{"id":3,"name":"Lint","folder":"projO","exitCode":0},{"id":4,"name":"Test","folder":"projO","exitCode":3}]}', $utf8)
$prT = (@(Write-ChatOverlayPrint 6>&1 | ForEach-Object { "$_" }) -join '')
Remove-Item -LiteralPath $prTask -Force
Check '-Print lists VS Code''s tasks, [task] before the name, and none once their file is gone' (
    $prT -like '*`* `[task`] projO  Package running*o `[task`] projO  Install queued*Lint done*Test failed, exit 3*' -and $prOut -notlike '*`[task`]*') $prT
Check '-Print marks a chat in a terminal >_, one in VS Code not' ($prOut -like '*>_ projO  Noisy chat*' -and $prOut -like '*projO  Loader fixes*' -and $prOut -notlike '*>_ projO  Loader*') $prOut
Check '-Print marks a chat a queued prompt runs in |>, not >_' ($prRun -like '*|> projO  Noisy chat*' -and $prRun -notlike '*>_ projO  Noisy*') $prRun

# the watcher's own reader of the registry, when claude agents cannot run
$was = $env:CHATQ_CLAUDE
$env:CHATQ_CLAUDE = Join-Path $sb 'no-such-claude.exe'
$liveS = @(Get-ChatqLiveSessions $claudeHome)
$env:CHATQ_CLAUDE = $was
$w1 = @($liveS | Where-Object { $_.SessionId -eq $idO1 })[0]
Check 'the watcher''s fallback reads the same registry, waitingFor and all' ($w1 -and $w1.WaitingFor -eq 'permission' -and -not @($liveS | Where-Object { $_.SessionId -eq $idO2 })) "$(@($liveS).Count) $($w1.WaitingFor)"

# a status word this version does not know reads busy, the word kept beside it
$swDir = Join-Path $sb 'status-words'
New-Item -ItemType Directory -Force (Join-Path $swDir 'sessions') | Out-Null
$swWords = 'busy', 'waiting', 'idle', 'shell', 'Busy', '', $null, 'compacting'
for ($i = 0; $i -lt $swWords.Count; $i++) {
    $o = [ordered]@{ pid = 700 + $i; sessionId = "sw-$i" }
    if ($null -ne $swWords[$i]) { $o.status = $swWords[$i] }
    [System.IO.File]::WriteAllText((Join-Path $swDir "sessions\$(700 + $i).json"), ($o | ConvertTo-Json -Compress), $utf8)
}
$swGot = (@(Read-ChatqSessionRegistry (Join-Path $swDir 'sessions') | Sort-Object Pid | ForEach-Object { "$($_.Status)/$(Get-ChatField $_ 'StatusWord')" }) -join ' ')
Check 'the registry: a status word not known reads busy, the word kept; busy, waiting, idle, shell, Busy, empty and none as written' ($swGot -ceq 'busy/ waiting/ idle/ shell/ Busy/ / / busy/compacting') $swGot
Set-OvSession 889 $idO3 'compacting' 1
$was = $env:CHATQ_CLAUDE
$env:CHATQ_CLAUDE = Join-Path $sb 'no-such-claude.exe'
$swLive = @(Get-ChatqLiveSessions $claudeHome | Where-Object { $_.Pid -eq 889 })[0]
$env:CHATQ_CLAUDE = $was
Check 'the watcher''s fallback passes the word and the version on' ($swLive.Status -eq 'busy' -and $swLive.StatusWord -eq 'compacting') "$($swLive.Status) $($swLive.StatusWord)"
$swDo = Resolve-ChatqLiveAction ([pscustomobject]@{ provider = 'claude'; sessionId = $idO3; path = '' }) @($swLive)
Check 'a queued run waits for a chat whose word is not known' ($swDo.Action -eq 'defer') "$($swDo.Action)"
$env:FAKE_AGENTS = '[{"pid":1,"sessionId":"' + $idO3 + '","kind":"interactive","status":"compacting","version":"2.1.400"}]'
$swAg = @(Get-ChatqLiveSessions $claudeHome)[0]
Remove-Item env:FAKE_AGENTS
Check 'so does what claude agents answers' ($swAg.Status -eq 'busy' -and $swAg.StatusWord -eq 'compacting' -and $swAg.Version -eq '2.1.400') "$($swAg.Status) $($swAg.StatusWord) $($swAg.Version)"
$swSnap = Invoke-ChatOverlayCycle $ctx -Peek
$swNote = @($swSnap.header.notes | Where-Object { (Get-ChatField $_ 'kind') -eq 'state' })
Check 'the overlay says it in one warn note' ($swNote.Count -eq 1 -and $swNote[0].tone -eq 'warn' -and $swNote[0].text -like 'Claude Code says a chat is "compacting": not known here*Taken as working*') "$($swNote.text)"
$swDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'Claude Code says a chat is "compacting"*' })
Check 'chatdoctor warns of it' ($swDoc.Count -eq 1 -and $swDoc[0].Tag -eq 'warn') "$($swDoc.Count)"
Remove-Item -LiteralPath (Join-Path $sessDir '889.json')
$swSnap = Invoke-ChatOverlayCycle $ctx -Peek
Check 'and says nothing once no chat has such a word' (-not @($swSnap.header.notes | Where-Object { (Get-ChatField $_ 'kind') -eq 'state' }).Count -and -not @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'Claude Code says a chat is*' }).Count)

# the same session test, against a real process
$node = Get-Command node -CommandType Application -EA SilentlyContinue | Select-Object -First 1
if ($node) {
    $script:ChatqAliveSeam = $null
    $np = Start-Process -FilePath $node.Source -ArgumentList '-e', '"setTimeout(function () {}, 60000)"' -PassThru -WindowStyle Hidden
    Start-Sleep -Milliseconds 800
    $np.Refresh()
    $ft = $np.StartTime.ToFileTimeUtc()
    $sa = [DateTimeOffset]::new($np.StartTime).ToUnixTimeMilliseconds()
    $mk = { param($ps, $at, $dom = "win32:$([Environment]::MachineName)") [pscustomobject]@{ Pid = $np.Id; ProcStart = $ps; StartedAt = $at; PidDomain = $dom } }
    Check 'a process that started when its entry says is that session' (Test-ChatqSessionAlive (& $mk "$ft" $sa))
    Check 'procStart an hour off is some other process' (-not (Test-ChatqSessionAlive (& $mk "$($ft - 36000000000)" $sa)))
    Check 'so is one started long after the session did - a reused pid' (-not (Test-ChatqSessionAlive (& $mk $null ($sa - 3600000))))
    Check 'a macOS-style date procStart is not held against it' (Test-ChatqSessionAlive (& $mk 'Tue Sep 23 10:00:00 2026' $sa))
    Check 'nor is another machine''s entry this one' (-not (Test-ChatqSessionAlive (& $mk "$ft" $sa 'win32:some-other-host')))
    Stop-Process -Id $np.Id -Force -EA SilentlyContinue
    $script:ChatqAliveSeam = { param($e) $e.Pid -ne 444 }
}
else { Write-Host '  skip  real-process session checks - no node here' -ForegroundColor Yellow }

# merging and order, on the pure function
$tnow = Get-Date
$ago = { param($m) [DateTimeOffset]::new($tnow.AddMinutes(-$m)).ToUnixTimeMilliseconds() }
$S = @(
    [pscustomobject]@{ SessionId = 'w-old'; Pid = 1; Status = 'waiting'; Cwd = 'C:\p\one'; StatusUpdatedAt = (& $ago 30) }
    [pscustomobject]@{ SessionId = 'w-new'; Pid = 2; Status = 'waiting'; Cwd = 'C:\p\two'; StatusUpdatedAt = (& $ago 5) }
    [pscustomobject]@{ SessionId = 'b-old'; Pid = 3; Status = 'busy'; Cwd = 'C:\p\three'; StatusUpdatedAt = (& $ago 20) }
    [pscustomobject]@{ SessionId = 'b-new'; Pid = 4; Status = 'busy'; Cwd = 'C:\p\four'; StatusUpdatedAt = (& $ago 2) }
    [pscustomobject]@{ SessionId = 'i-1'; Pid = 5; Status = 'idle'; Cwd = 'C:\p\five'; StatusUpdatedAt = (& $ago 60) }
    [pscustomobject]@{ SessionId = 'i-2'; Pid = 6; Status = 'idle'; Cwd = 'C:\p\six'; StatusUpdatedAt = (& $ago 10) }
    [pscustomobject]@{ SessionId = 'i-2'; Pid = 7; Status = 'busy'; Cwd = 'C:\p\six'; StatusUpdatedAt = (& $ago 1) }
)
$T = @{}
foreach ($k in 'w-old', 'w-new', 'b-old', 'b-new', 'i-1', 'i-2') { $T[$k] = @{ Path = 'x'; AiTitle = "title $k"; Prompt = "prompt $k" } }
$stamp = { param($m) $tnow.AddMinutes(-$m).ToUniversalTime().ToString('o') }
$J = @(
    [pscustomobject]@{ First = 'for an open chat'; Job = [pscustomobject]@{ id = 'j1'; seq = 1; state = 'queued'; provider = 'claude'; sessionId = 'i-1'; title = 'title i-1'; cwd = 'C:\p\five'; createdAt = (& $stamp 50) } }
    [pscustomobject]@{ First = 'for a closed one'; Job = [pscustomobject]@{ id = 'j2'; seq = 2; state = 'queued'; provider = 'claude'; sessionId = 'closed-1'; title = 'Closed chat'; cwd = 'C:\p\seven'; createdAt = (& $stamp 40) } }
    [pscustomobject]@{ First = 'for codex'; Job = [pscustomobject]@{ id = 'j3'; seq = 3; state = 'queued'; provider = 'codex'; sessionId = 'cx'; title = 'Codex chat'; cwd = 'C:\p\eight'; createdAt = (& $stamp 30) } }
    [pscustomobject]@{ First = 'parked'; Job = [pscustomobject]@{ id = 'j4'; seq = 4; state = 'needs-input'; provider = 'claude'; sessionId = 'closed-2'; title = 'Parked'; cwd = 'C:\p\nine'; endedAt = (& $stamp 15); result = [pscustomobject]@{ reason = 'asked to edit' } } }
    [pscustomobject]@{ First = 'running'; Job = [pscustomobject]@{ id = 'j5'; seq = 5; state = 'running'; provider = 'claude'; sessionId = 'closed-3'; title = 'Running one'; cwd = 'C:\p\ten'; startedAt = (& $stamp 3) } }
)
$R = @(Get-ChatOverlayRows -Sessions $S -Texts $T -Jobs $J -Eta @{ j1 = '17:10'; j2 = 'after #1'; j3 = 'next' } -Now $tnow)
$want = 's:w-old,j:j4,s:w-new,s:i-2,s:b-new,s:b-old,j:j5,s:i-1,j:j2,j:j3'
Check 'waiting oldest first, then working, running, idle newest first, queued in order' (($R.key -join ',') -eq $want) ($R.key -join ',')
$ri1 = @($R | Where-Object { $_.key -eq 's:i-1' })[0]
Check 'a prompt queued for an open chat rides on its row' ($ri1.job.seq -eq 1 -and $ri1.stateText -like '#1 sends 17:10*idle*' -and -not @($R | Where-Object { $_.key -eq 'j:j1' })) $ri1.stateText
$ri2 = @($R | Where-Object { $_.key -eq 's:i-2' })[0]
Check 'the second window''s state wins when it is the more urgent' ($ri2.status -eq 'busy' -and (@($ri2.pids) -join ',') -eq '6,7') "$($ri2.status) $(@($ri2.pids) -join ',')"
Check 'a job row says what it is and carries its first line' ((@($R | Where-Object { $_.key -eq 'j:j2' })[0].stateText -eq '#2 after #1') -and (@($R | Where-Object { $_.key -eq 'j:j2' })[0].prompt -eq 'for a closed one'))
# an old chat just opened: its new process's entry says a minute ago, its
# transcript last said anything 70 minutes ago - an idle row's time is that;
# a working one keeps the entry's
$ROp = @(Get-ChatOverlayRows -Now $tnow -Texts @{ 'o-1' = @{ Path = 'x'; AiTitle = 'Old'; ActiveAt = (& $ago 70) }; 'o-2' = @{ Path = 'x'; AiTitle = 'Busy'; ActiveAt = (& $ago 70) } } -Sessions @(
        [pscustomobject]@{ SessionId = 'o-1'; Pid = 11; Status = 'idle'; Cwd = 'C:\p\old'; StatusUpdatedAt = (& $ago 1) }
        [pscustomobject]@{ SessionId = 'o-2'; Pid = 12; Status = 'busy'; Cwd = 'C:\p\old'; StatusUpdatedAt = (& $ago 1) }))
$ro1 = @($ROp | Where-Object { $_.key -eq 's:o-1' })[0]
$ro2 = @($ROp | Where-Object { $_.key -eq 's:o-2' })[0]
Check 'an old chat just opened is idle since it last said anything, not since its process started' (
    $ro1.since -eq (& $ago 70) -and $ro2.since -eq (& $ago 1)) "$($ro1.since) / $($ro2.since) vs $(& $ago 70)"
# cut off by the limit or a 529: an open idle chat takes the state, one not
# open gets a row, one a job is queued for leaves it to the job
$resetAt = $tnow.AddMinutes(90)
$C = @(
    [pscustomobject]@{ Id = 'i-1'; Title = 'title i-1'; Why = 'limit'; ResetsAt = $resetAt; At = $tnow.AddMinutes(-60); Cwd = 'C:\p\five' }
    [pscustomobject]@{ Id = 'b-new'; Title = 'title b-new'; Why = 'limit'; ResetsAt = $resetAt; At = $tnow.AddMinutes(-2); Cwd = 'C:\p\four' }
    [pscustomobject]@{ Id = 'gone-1'; Title = 'Stopped at the limit'; Why = 'limit'; ResetsAt = $resetAt; At = $tnow.AddMinutes(-30); Cwd = 'C:\p\eleven'; Path = 'C:\x.jsonl' }
    [pscustomobject]@{ Id = 'gone-2'; Title = 'Stopped by a 529'; Why = 'overloaded'; ResetsAt = $null; At = $tnow.AddMinutes(-20); Cwd = 'C:\p\twelve' }
    [pscustomobject]@{ Id = 'closed-1'; Title = 'Closed chat'; Why = 'limit'; ResetsAt = $resetAt; At = $tnow.AddMinutes(-45); Cwd = 'C:\p\seven' }
)
$S2 = @($S | Where-Object { $_.SessionId -ne 'i-1' }) + @([pscustomobject]@{ SessionId = 'i-3'; Pid = 8; Status = 'idle'; Cwd = 'C:\p\five'; StatusUpdatedAt = (& $ago 60) })
$C[0].Id = 'i-3'
$T['i-3'] = @{ Path = 'x'; AiTitle = 'title i-3'; Prompt = 'prompt i-3' }
$RC = @(Get-ChatOverlayRows -Sessions $S2 -Texts $T -Jobs $J -Eta @{ j1 = '17:10'; j2 = 'after #1'; j3 = 'next' } -Now $tnow -CutOff $C)
$r3 = @($RC | Where-Object { $_.key -eq 's:i-3' })[0]
$rg1 = @($RC | Where-Object { $_.key -eq 'c:gone-1' })[0]
$rg2 = @($RC | Where-Object { $_.key -eq 'c:gone-2' })[0]
$rbn = @($RC | Where-Object { $_.key -eq 's:b-new' })[0]
$firstCut = [array]::IndexOf(@($RC.key), 'c:gone-2')
# run after 22:30, the reset falls on tomorrow, and says its day
$resetSays = if ($resetAt.Date -eq $tnow.Date) { $resetAt.ToString('HH:mm', [System.Globalization.CultureInfo]::InvariantCulture) } else { $resetAt.ToString('ddd HH:mm', [System.Globalization.CultureInfo]::InvariantCulture) }
Check 'cut off: an open idle chat says when the limit resets; a working one has moved on' (
    $r3.status -eq 'cutoff' -and $r3.rank -eq 0.5 -and $r3.stateText -eq "cut off - resets $resetSays" -and $rbn.status -eq 'busy') "$($r3.status) $($r3.stateText) / $($rbn.status)"
Check 'one not open gets a row of its own - a 529 says what it waits on - and a queued continue replaces it' (
    $rg1.kind -eq 'cutoff' -and $rg1.project -eq 'eleven' -and $rg2.stateText -eq '529 - waits for Claude' -and -not @($RC | Where-Object { $_.key -eq 'c:closed-1' }) -and
    $firstCut -gt [array]::IndexOf(@($RC.key), 's:w-new') -and $firstCut -lt [array]::IndexOf(@($RC.key), 's:b-new')) ($RC.key -join ',')
Check 'and when the limit is over it says so' ((Format-ChatOverlayCutOff ([pscustomobject]@{ Why = 'limit'; ResetsAt = $tnow.AddMinutes(-5) }) $tnow) -eq 'cut off - limit over')
# native/vectors/overlay-events.json, written by hand: the rows each pass
# of Get-ChatOverlayRows makes - a cut-off's stop among them - which the
# native panel's events.rs reads its lines' events from (cargo test there)
$evAt = { param($v) if ($null -eq $v) { $null } else { [DateTimeOffset]::FromUnixTimeMilliseconds([int64]$v).UtcDateTime } }
$evVec = [IO.File]::ReadAllText((Join-Path $root 'native\vectors\overlay-events.json'), $utf8) | ConvertFrom-Json
$evBad = New-Object System.Collections.Generic.List[string]
$evN = 0
foreach ($evC in @($evVec.cases)) {
    foreach ($evSide in 'before', 'after') {
        $evN++
        $evIn = $evC.input.$evSide
        $evS = @(foreach ($evX in @($evIn.sessions)) { if ($evX) { $evO = [pscustomobject]@{ SessionId = $evX.SessionId; Pid = [int]$evX.Pid; Status = $evX.Status; Cwd = $evX.Cwd; StatusUpdatedAt = [int64]$evX.StatusUpdatedAt; Name = $evX.Name; WaitingFor = $evX.WaitingFor }; $evO } })
        $evCut = @(foreach ($evX in @($evIn.cutOff)) { if ($evX) { [pscustomobject]@{ Id = $evX.Id; Title = $evX.Title; Why = $evX.Why; Cause = $evX.Cause; At = (& $evAt $evX.At); ResetsAt = (& $evAt $evX.ResetsAt); Cwd = $evX.Cwd } } })
        $evJ = @(foreach ($evX in @($evIn.jobs)) {
                if ($evX) {
                    $evJob = $evX.Job
                    [pscustomobject]@{ First = $evX.First; Job = [pscustomobject]@{ id = $evJob.id; seq = [int]$evJob.seq; state = $evJob.state; provider = $evJob.provider; sessionId = $evJob.sessionId; cwd = $evJob.cwd; title = $evJob.title
                            createdAt = (& $evAt $evJob.createdAt); startedAt = (& $evAt $evJob.startedAt); endedAt = $null } }
                }
            })
        $evRows = @(Get-ChatOverlayRows -Sessions $evS -CutOff $evCut -Jobs $evJ -Now (& $evAt $evIn.now))
        $evWant = @($evC.expect.$evSide)
        $evGot = @(foreach ($evR in $evRows) {
                $evSeq = if ($evR.job) { [int]$evR.job.seq } else { $null }
                $evStop = if ($evR.PSObject.Properties['stop']) { [string]$evR.stop } else { $null }
                "$($evR.key) $($evR.status) $([int64]$evR.since) stop=$evStop seq=$evSeq" + $(if ($evR.status -eq 'waiting') { " detail=$($evR.detail)" } else { '' }) + $(if ($evR.status -eq 'cutoff') { " resetsAt=$($evR.resetsAt)" } else { '' })
            })
        $evWantS = @(foreach ($evW in $evWant) {
                "$($evW.key) $($evW.status) $([int64]$evW.since) stop=$($evW.stop) seq=$($evW.seq)" + $(if ($evW.status -eq 'waiting') { " detail=$($evW.detail)" } else { '' }) + $(if ($evW.status -eq 'cutoff') { " resetsAt=$($evW.resetsAt)" } else { '' })
            })
        if (($evGot -join '|') -cne ($evWantS -join '|')) { $evBad.Add("$($evC.name) $($evSide): $($evGot -join '|') / want $($evWantS -join '|')") }
    }
}
Check "the rows of all $evN passes of native/vectors/overlay-events.json, a cut-off's stop among them, as the file says" ($evN -ge 20 -and -not $evBad.Count) ($evBad -join '; ')
# the row clocks: what each counts (Get-ChatOverlayRowClock) - up from its
# since - in minutes, at work too; down to a cut-off's reset, a 529's
# none; down to a queued job's send time (Get-ChatqEta -SendAt)
$sendAt = $tnow.AddMinutes(12)
$RS = @(Get-ChatOverlayRows -Sessions $S2 -Texts $T -Jobs $J -Eta @{ j1 = '17:10'; j2 = 'after #1'; j3 = '17:22' } -Now $tnow -CutOff $C -SendAt @{ j3 = $sendAt })
$rsOf = { param($k) @($RS | Where-Object { $_.key -eq $k })[0] }
$clockSays = { param($r) $c = Get-ChatOverlayRowClock $r; "$($c.From)/$($c.To)/$([int]$c.Hold)$([int][bool]$c.PSObject.Properties['Live'])" }
$resetMs = ConvertTo-ChatOverlayMs $resetAt
$rcWant = [ordered]@{
    's:i-3' = "$(& $ago 60)/$resetMs/00"; 'c:gone-1' = "$(ConvertTo-ChatOverlayMs $tnow.AddMinutes(-30))/$resetMs/00"; 'c:gone-2' = "$(ConvertTo-ChatOverlayMs $tnow.AddMinutes(-20))//00"
    'j:j3' = "/$(ConvertTo-ChatOverlayMs $sendAt)/10"; 'j:j2' = '//10'; 's:b-new' = "$(& $ago 2)//00"; 's:w-old' = "$(& $ago 30)//00"
    'j:j5' = "$(ConvertTo-ChatOverlayMs $tnow.AddMinutes(-3))//00"
}
$rcBad = @(foreach ($k in $rcWant.Keys) { $got = & $clockSays (& $rsOf $k); if ($got -ne $rcWant[$k]) { "$k $got not $($rcWant[$k])" } })
$rcIdle = & $clockSays $ri1
$rcBusy = Format-ChatOverlayRowClock (Get-ChatOverlayRowClock (& $rsOf 's:b-new')) (ConvertTo-ChatOverlayMs $tnow)
Check 'a row clock counts up from its since - in minutes, a chat at work too - down to a cut-off''s reset (a 529 has none) or a queued job''s send time' (
    -not $rcBad.Count -and $rcIdle -eq "$(& $ago 60)//00" -and $rcBusy -eq ' 0h02') (($rcBad + "i-1 $rcIdle" + "b-new '$rcBusy'") -join '; ')
# and the words beside it: the state text with no age
$wB = & $rsOf 's:b-new'
$wJ = & $rsOf 'j:j2'
$wC = & $rsOf 's:i-3'
Check 'every row carries its state words: its state text with no age, a queued prompt it carries in them' (
    $wB.stateWords -eq 'working' -and $wB.stateText -like 'working ?*' -and $wJ.stateWords -eq '#2 after #1' -and $wJ.stateText -eq '#2 after #1' -and
    $wC.stateWords -eq "cut off - resets $resetSays" -and $wC.stateText -eq $wC.stateWords -and $ri1.stateWords -like '#1 sends 17:10 * idle' -and
    $ri1.stateText.StartsWith("$($ri1.stateWords) ") -and $ri1.stateText.Length -gt $ri1.stateWords.Length + 1) "'$($wB.stateWords)' '$($wJ.stateWords)' '$($wC.stateWords)' '$($ri1.stateWords)' / '$($ri1.stateText)'"
Check 'a cut-off''s reset for its clock: the limit''s, none for a 529 or a restart' (
    (Get-ChatOverlayCutOffReset $C[2]) -eq $resetMs -and $null -eq (Get-ChatOverlayCutOffReset $C[3]) -and
    $null -eq (Get-ChatOverlayCutOffReset ([pscustomobject]@{ Why = 'restart'; ResetsAt = $resetAt })))
# its five characters: hours h minutes - minutes:seconds under an hour where
# the spec says Live, as the hover card's call clock does - from a day
# days d hours (99 at most); down, the minutes rounded up and a minus where
# the first digit is blank; dashes for none
$n0 = [int64]1790000000000
$fc = { param($From, $To, [bool]$Live = $false, [bool]$Hold = $false) Format-ChatOverlayRowClock ([pscustomobject]@{ From = $From; To = $To; Live = $Live; Hold = $Hold }) $n0 }
$fcGot = @(
    (& $fc ($n0 - 307000) $null $true), (& $fc $n0 $null $true), (& $fc ($n0 - 3599000) $null $true), (& $fc ($n0 - 3600000) $null $true),
    (& $fc ($n0 - 307000) $null), (& $fc ($n0 - 45240000) $null), (& $fc ($n0 - 86340000) $null), (& $fc ($n0 - 86400000) $null), (& $fc ($n0 - 360000000) $null), (& $fc ($n0 - 86400000000) $null),
    (& $fc $null ($n0 + 5370000)), (& $fc $null ($n0 + 43200000)), (& $fc $null ($n0 + 30000)), (& $fc $null ($n0 + 500)), (& $fc $null ($n0 + 363600000)),
    (& $fc ($n0 - 600000) ($n0 - 1000)), (& $fc $null ($n0 - 1000) -Hold $true), (& $fc $null $null -Hold $true), (& $fc $null ($n0 + 720000) -Hold $true),
    (& $fc $null $null), (Format-ChatOverlayRowClock $null $n0)) -join ','
Check 'a row clock''s five characters: h and minutes - m:ss under an hour for a Live spec - from a day d and hours to 99; counting down, minutes up and a minus; dashes for none' (
    $fcGot -eq ' 5:07, 0:00,59:59, 1h00, 0h05,12h34,23h59, 1d00, 4d04,99d00,-1h30,12h00,-0h01,-0h00,-4d05, 0h10,--:--,--:--,-0h12,--:--,--:--') $fcGot
# VS Code tabs with no process (Read-ChatOpenTabs): each a row as an idle
# open chat's once its transcript was found - none where a process holds its
# chat, or with no transcript - and taking a cut-off and a job as that would
$tbT = $T.Clone()
$tbAt = $tnow.AddMinutes(-7)
$tbT['t-1'] = @{ Path = 'x'; AiTitle = 'title t-1'; Prompt = 'prompt t-1'; PromptKind = 'last'; Mode = 'plan'; Mtime = $tnow.AddMinutes(-1); ActiveAt = (ConvertTo-ChatOverlayMs $tbAt) }
$tbT['t-2'] = @{ Path = $null; Mtime = $null }
$tbT['t-3'] = @{ Path = 'x'; AiTitle = 'title t-3'; Mtime = $tnow.AddMinutes(-90) }
$tbT['closed-1'] = @{ Path = 'x'; AiTitle = 'Closed chat'; Mtime = $tnow.AddMinutes(-40) }
$tbTab = { param($sid, $cwd) [pscustomobject]@{ SessionId = $sid; Cwd = $cwd; Label = "label $sid"; Window = 'projT'; HostPid = 1 } }
$tbTabs = @((& $tbTab 't-1' 'C:\p\tabbed'), (& $tbTab 't-2' 'C:\p\tabbed'), (& $tbTab 'i-2' 'C:\p\six'), (& $tbTab 't-3' 'C:\p\cut'), (& $tbTab 't-4' 'C:\p\none'),
    (& $tbTab 'closed-1' 'C:\p\seven'))
$tbC = @([pscustomobject]@{ Id = 't-3'; Title = 'title t-3'; Why = 'limit'; ResetsAt = $resetAt; At = $tnow.AddMinutes(-90); Cwd = 'C:\p\cut' })
$TR = @(Get-ChatOverlayRows -Sessions $S -Texts $tbT -Jobs $J -Eta @{ j1 = '17:10'; j2 = 'after #1'; j3 = 'next' } -Now $tnow -CutOff $tbC -Tabs $tbTabs)
$tr1 = @($TR | Where-Object { $_.key -eq 's:t-1' })[0]
Check 'a VS Code tab with no process: a row as an idle open chat''s - no pids, where vscode, its time when the transcript last said anything (not its write time), its text, and tab' (
    $tr1 -and $tr1.kind -eq 'session' -and $tr1.status -eq 'idle' -and $tr1.chat -eq 'idle' -and $tr1.rank -eq 3 -and @($tr1.pids).Count -eq 0 -and $tr1.where -eq 'vscode' -and
    $tr1.tab -eq $true -and $tr1.since -eq (ConvertTo-ChatOverlayMs $tbAt) -and $tr1.title -eq 'title t-1' -and $tr1.prompt -eq 'prompt t-1' -and $tr1.mode -eq 'plan' -and
    $tr1.project -eq 'tabbed' -and $tr1.cwd -eq 'C:\p\tabbed' -and -not $tr1.unread -and $tr1.stateText -like 'idle*' -and
    [array]::IndexOf(@($TR.key), 's:t-1') -lt [array]::IndexOf(@($TR.key), 's:i-1')) ($tr1 | ConvertTo-Json -Compress -Depth 4)
$tri2 = @($TR | Where-Object { $_.sessionId -eq 'i-2' })
Check 'a tab whose chat a process holds keeps that one''s row; one with no transcript found, or none looked for, gets none' (
    $tri2.Count -eq 1 -and (@($tri2[0].pids) -join ',') -eq '6,7' -and -not (Get-ChatField $tri2[0] 'tab') -and
    -not @($TR | Where-Object { $_.sessionId -in 't-2', 't-4' }).Count) ($TR.key -join ',')
$tr3 = @($TR | Where-Object { $_.key -eq 's:t-3' })[0]
$trC = @($TR | Where-Object { $_.key -eq 's:closed-1' })[0]
Check 'a tab''s row takes a cut-off and a queued prompt as an idle open chat''s does: the cut-off its state, the job on it' (
    $tr3.status -eq 'cutoff' -and $tr3.rank -eq 0.5 -and $tr3.stateText -eq "cut off - resets $resetSays" -and $tr3.tab -and -not @($TR | Where-Object { $_.key -eq 'c:t-3' }).Count -and
    $trC.job.seq -eq 2 -and $trC.tab -and $trC.status -eq 'idle' -and -not @($TR | Where-Object { $_.key -eq 'j:j2' }).Count) ($TR.key -join ',')
# a job's watch tab (provider, job, state, title, endedAt on the tab): a
# Codex chat's row needs no transcript text and says how the job ended where
# it would say idle; none while a queued or running job holds its chat; a
# Claude one still needs its text. A plain tab has neither watchJob nor ended.
$wtAt = $tnow.AddMinutes(-5)
$wtTab = { param($sid, $cwd, $label, $prov, $job, $state, $title, $endedAt)
    [pscustomobject]@{ SessionId = $sid; Cwd = $cwd; Label = $label; Window = 'projT'; HostPid = 1; Front = $false; Provider = $prov; Job = $job; State = $state; Title = $title; EndedAt = $endedAt } }
$wtJob = { param($id, $seq, $state, $sid, $prov) [pscustomobject]@{ Job = [pscustomobject]@{ id = $id; seq = $seq; state = $state; provider = $prov; sessionId = $sid; title = "job $id"; cwd = 'C:\jobs'; createdAt = $tnow.AddMinutes(-3).ToUniversalTime().ToString('o'); startedAt = $tnow.AddMinutes(-3).ToUniversalTime().ToString('o') }; First = 'x' } }
$wtT = @{ 'wt-cl' = @{ Path = 'x'; AiTitle = 'claude watch title'; Prompt = 'a prompt'; PromptKind = 'last'; Mtime = $tnow.AddMinutes(-1); ActiveAt = (ConvertTo-ChatOverlayMs $tnow.AddMinutes(-20)) }
    'wt-plain' = @{ Path = 'x'; AiTitle = 'plain'; Mtime = $tnow.AddMinutes(-2) }; 'wt-cx' = @{ Path = 'x'; AiTitle = 'never read for a Codex row'; Prompt = 'nor this' } }
$wtTabs = @((& $wtTab 'wt-cx' 'C:\p\codex' 'tab label' 'codex' 'cj1' 'done' 'Codex   job title' (ConvertTo-ChatOverlayMs $wtAt)),
    (& $wtTab 'wt-bare' 'C:\p\bare' 'Only the label' 'codex' 'cj2' 'failed' '' $null),
    (& $wtTab 'wt-nojob' 'C:\p\nojob' 'no job label' 'codex' '' '' 'no job title' $null),
    (& $wtTab 'wt-q' 'C:\p\q' 'queued label' 'codex' 'cj3' 'done' 'queued title' (ConvertTo-ChatOverlayMs $wtAt)),
    (& $wtTab 'wt-r' 'C:\p\r' 'running label' 'codex' 'cj4' 'done' 'running title' (ConvertTo-ChatOverlayMs $wtAt)),
    (& $wtTab 'wt-cl' 'C:\p\cl' 'claude label' 'claude' 'cj5' 'cancelled' 'ignored title' (ConvertTo-ChatOverlayMs $wtAt)),
    (& $wtTab 'wt-plain' 'C:\p\plain' 'plain label' '' '' '' '' $null))
$wtJobs = @((& $wtJob 'q1' 41 'queued' 'wt-q' 'codex'), (& $wtJob 'r1' 42 'running' 'WT-R' 'claude'))
$WR = @(Get-ChatOverlayRows -Sessions @() -Texts $wtT -Jobs $wtJobs -Eta @{} -Now $tnow -Tabs $wtTabs -Unread @{ 'wt-cx' = $true })
$wr1 = @($WR | Where-Object { $_.key -eq 's:wt-cx' })[0]
$wr2 = @($WR | Where-Object { $_.key -eq 's:wt-bare' })[0]
$wr3 = @($WR | Where-Object { $_.key -eq 's:wt-nojob' })[0]
$wrCl = @($WR | Where-Object { $_.key -eq 's:wt-cl' })[0]
$wrPl = @($WR | Where-Object { $_.key -eq 's:wt-plain' })[0]
Check 'a Codex job''s watch tab: a row with no transcript text - provider codex, idle, rank 3, the tab''s title and time, no prompt, tab, watchJob and ended, and the ended word where idle would be' (
    $wr1 -and $wr1.kind -eq 'session' -and $wr1.provider -eq 'codex' -and $wr1.status -eq 'idle' -and $wr1.chat -eq 'idle' -and $wr1.rank -eq 3 -and $wr1.title -eq 'Codex job title' -and
    $null -eq $wr1.prompt -and $null -eq $wr1.promptKind -and $null -eq $wr1.detail -and $null -eq $wr1.mode -and $null -eq $wr1.job -and $wr1.since -eq (ConvertTo-ChatOverlayMs $wtAt) -and
    @($wr1.pids).Count -eq 0 -and $wr1.project -eq 'codex' -and $wr1.cwd -eq 'C:\p\codex' -and $wr1.where -eq 'vscode' -and $wr1.unread -and $wr1.tab -eq $true -and
    $wr1.watchJob -eq 'cj1' -and $wr1.ended -eq 'done' -and $wr1.stateText -match '^done (now|\d+m)$' -and $wr1.stateWords -eq 'done') ($wr1 | ConvertTo-Json -Compress -Depth 4)
Check 'a Codex watch tab with no title says its label, with no endedAt has no time, with no job id has no watchJob and no ended' (
    $wr2.title -eq 'Only the label' -and $null -eq $wr2.since -and $wr2.watchJob -eq 'cj2' -and $wr2.ended -eq 'failed' -and $wr2.stateText -eq 'failed' -and
    $wr3.title -eq 'no job title' -and $null -eq $wr3.since -and -not $wr3.PSObject.Properties['watchJob'] -and -not $wr3.PSObject.Properties['ended'] -and $wr3.stateText -eq 'idle') (
    @($wr2, $wr3) | ConvertTo-Json -Compress -Depth 4)
Check 'a Codex watch tab has no row beside a queued or running job of its chat (a session id in any case) - that job has its own' (
    -not @($WR | Where-Object { $_.key -in 's:wt-q', 's:wt-r' }).Count -and @($WR | Where-Object { $_.key -in 'j:q1', 'j:r1' }).Count -eq 2) ($WR.key -join ',')
Check 'a Claude watch tab still needs its text and says how its job ended; a plain Claude tab carries neither watchJob nor ended' (
    $wrCl.provider -eq 'claude' -and $wrCl.title -eq 'claude watch title' -and $wrCl.prompt -eq 'a prompt' -and $wrCl.watchJob -eq 'cj5' -and $wrCl.ended -eq 'cancelled' -and $wrCl.stateText -match '^cancelled \d+m$' -and
    -not $wrPl.PSObject.Properties['watchJob'] -and -not $wrPl.PSObject.Properties['ended'] -and $wrPl.stateText -like 'idle*' -and
    -not @(Get-ChatOverlayRows -Sessions @() -Texts @{} -Jobs @() -Eta @{} -Now $tnow -Tabs @((& $wtTab 'wt-cl' 'C:\p\cl' 'l' 'claude' 'cj5' 'done' '' $null))).Count) ($WR | ConvertTo-Json -Compress -Depth 3)
# the files they come from, one a window, read as reload-pending's are
$otDir = Join-Path $sb 'open-tabs-check'
$null = New-Item -ItemType Directory -Path $otDir -Force
$otStart = [DateTimeOffset]::new((Get-Process -Id $PID).StartTime).ToUnixTimeMilliseconds()
function Write-OtFile([int]$HostPid, [int64]$Started, [object[]]$Tabs, [string]$Dir = $otDir, [object[]]$Folders = $null) {
    $o = [ordered]@{ v = 1; pid = $HostPid; started = $Started; window = 'projT'; tabs = @($Tabs) }
    if ($null -ne $Folders) { $o['folders'] = @($Folders) }
    [System.IO.File]::WriteAllText((Join-Path $Dir "$HostPid.json"), ($o | ConvertTo-Json -Compress -Depth 5), [System.Text.UTF8Encoding]::new($true))
}
$otA = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c01'
$otB = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c02'
Write-OtFile $PID $otStart @([ordered]@{ sessionId = $otA; cwd = 'C:\p\tabbed'; label = 'Tab A' }, [ordered]@{ sessionId = $otB; cwd = 'C:\p\tabbed'; label = 'Tab B' },
    [ordered]@{ sessionId = $otA; cwd = 'C:\p\other'; label = 'Tab A again' }, [ordered]@{ sessionId = 'not-a-session'; cwd = 'C:\p'; label = 'x' }, [ordered]@{ cwd = 'C:\p'; label = 'no id' })
# a window gone: a multiple of 4 no running process has
$otPids = @(Get-Process | ForEach-Object Id)
$otGone = 4000
while ($otPids -contains $otGone) { $otGone += 4 }
Write-OtFile $otGone $otStart @([ordered]@{ sessionId = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c03'; cwd = 'C:\p'; label = 'gone' })
[System.IO.File]::WriteAllText((Join-Path $otDir 'notes.json'), '{}', $utf8)
$ot = @(Read-ChatOpenTabs -Dir $otDir)
Check 'open tabs: one a session id, the first kept, each with its window and host pid - a BOM let past, a gone window''s file removed, what names no pid passed by' (
    $ot.Count -eq 2 -and $ot[0].SessionId -eq $otA -and $ot[0].Cwd -eq 'C:\p\tabbed' -and $ot[0].Label -eq 'Tab A' -and $ot[0].Window -eq 'projT' -and $ot[0].HostPid -eq $PID -and
    $ot[1].SessionId -eq $otB -and -not (Test-Path -LiteralPath (Join-Path $otDir "$otGone.json")) -and (Test-Path -LiteralPath (Join-Path $otDir 'notes.json'))) ($ot | ConvertTo-Json -Compress)
# caught mid-write: skipped, and kept for the next look
[System.IO.File]::WriteAllText((Join-Path $otDir "$PID.json"), ('{"v":1,"pid":' + $PID + ',"tabs":[{"sessionId"'), $utf8)
$otMid = @(Read-ChatOpenTabs -Dir $otDir)
$otMidKept = Test-Path -LiteralPath (Join-Path $otDir "$PID.json")
# a pid alive but started days before the file says: another process's now
Write-OtFile $PID ($otStart - 3 * 86400000) @([ordered]@{ sessionId = $otA; cwd = 'C:\p\tabbed'; label = 'Tab A' })
$otReused = @(Read-ChatOpenTabs -Dir $otDir)
Check 'open tabs: a file caught mid-write skipped and kept; one whose pid a process started days apart has now, removed' (
    $otMid.Count -eq 0 -and $otMidKept -and $otReused.Count -eq 0 -and -not (Test-Path -LiteralPath (Join-Path $otDir "$PID.json"))) "$($otMid.Count) $otMidKept $($otReused.Count)"
Check 'open tabs: no folder at all - nothing, and no error' (@(Read-ChatOpenTabs -Dir (Join-Path $sb 'no-such-open-tabs')).Count -eq 0) ''
# a job's watch tab: provider, job, state, title and endedAt carried through; a
# tab without them has them empty, and endedAt only a whole number
$wtDir = Join-Path $sb 'open-tabs-watch'
$null = New-Item -ItemType Directory -Path $wtDir -Force
$wtS = 1..4 | ForEach-Object { "0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0d0$_" }
Write-OtFile $PID $otStart @([ordered]@{ sessionId = $wtS[0]; cwd = 'C:\p\w'; label = 'codex'; provider = 'codex'; job = 'cj1'; state = 'done'; title = 'A title'; endedAt = 1772300000123 },
    [ordered]@{ sessionId = $wtS[1]; label = 'str'; provider = 'claude'; job = 'cj2'; state = 'failed'; endedAt = '1772300000123' },
    [ordered]@{ sessionId = $wtS[2]; label = 'frac'; provider = 'codex'; job = 'cj3'; endedAt = 12.5 },
    [ordered]@{ sessionId = $wtS[3]; cwd = 'C:\p\plain'; label = 'plain' }) $wtDir
$wt = @(Read-ChatOpenTabs -Dir $wtDir)
Check 'open tabs: a watch tab carries provider, job, state, title and endedAt (epoch ms, a whole number only); a tab without them has them empty and no time' (
    $wt.Count -eq 4 -and $wt[0].Provider -eq 'codex' -and $wt[0].Job -eq 'cj1' -and $wt[0].State -eq 'done' -and $wt[0].Title -eq 'A title' -and $wt[0].EndedAt -eq 1772300000123 -and $wt[0].EndedAt -is [int64] -and
    $wt[1].Provider -eq 'claude' -and $wt[1].Job -eq 'cj2' -and $wt[1].State -eq 'failed' -and $wt[1].Title -eq '' -and $null -eq $wt[1].EndedAt -and
    $wt[2].Job -eq 'cj3' -and $wt[2].State -eq '' -and $null -eq $wt[2].EndedAt -and
    $wt[3].Provider -eq '' -and $wt[3].Job -eq '' -and $wt[3].State -eq '' -and $wt[3].Title -eq '' -and $null -eq $wt[3].EndedAt) ($wt | ConvertTo-Json -Compress)
# the folders a window has open, chat or no chat (Read-ChatOpenWindows): the
# same files, a window with no tab among them, a folder twice only once
$owDir = Join-Path $sb 'open-windows-check'
$null = New-Item -ItemType Directory -Path $owDir -Force
Write-OtFile $PID $otStart @() $owDir @('C:\p\Proj', 'c:/p/PROJ/', 'D:\q')
Write-OtFile $otGone $otStart @() $owDir @('C:\gone')
[System.IO.File]::WriteAllText((Join-Path $owDir 'notes.json'), '{}', $utf8)
$ow = @(Read-ChatOpenWindows -Dir $owDir)
Check 'open windows: a window with no tab gives its folders, one a folder key - a gone window''s file removed, what names no pid passed by' (
    $ow.Count -eq 2 -and $ow[0].Window -eq 'projT' -and $ow[0].Cwd -eq 'C:\p\Proj' -and $ow[1].Cwd -eq 'D:\q' -and
    -not (Test-Path -LiteralPath (Join-Path $owDir "$otGone.json")) -and (Test-Path -LiteralPath (Join-Path $owDir 'notes.json'))) ($ow | ConvertTo-Json -Compress)
Check 'open windows: no folder at all - nothing, and no error; the folder key is / for \, no trailing / and ASCII lower case' (
    @(Read-ChatOpenWindows -Dir (Join-Path $sb 'no-such-open-windows')).Count -eq 0 -and (Get-ChatFolderKey 'D:\Proj\App\\') -eq 'd:/proj/app' -and (Get-ChatFolderKey '') -eq '') ''
Remove-Item -LiteralPath $owDir -Recurse -Force
# read every 2 s on the panel's thread: a file parsed again only once its
# text changed, and its window looked for once in 10 s - so a window that
# died is gone 10 s on at most. A hidden ping stands in for the window.
$otPing = { Start-Process (Join-Path $env:SystemRoot 'System32\PING.EXE') -ArgumentList '-n', '60', '127.0.0.1' -WindowStyle Hidden -PassThru }
# a ping killed, then waited for until Get-Process no longer finds it - 5 s
# at most. On a busy runner Get-Process still found one right after
# WaitForExit, so Read-ChatHostFiles, which asks it, kept its tab.
$otKill = {
    param($P)
    Stop-Process -Id $P.Id -Force
    $P.WaitForExit()
    $until = (Get-Date).AddSeconds(5)
    while ((Get-Process -Id $P.Id -EA SilentlyContinue) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 50 }
}
$otChild = & $otPing
$otBack = & $otPing
try {
    $otCs = [DateTimeOffset]::new($otChild.StartTime).ToUnixTimeMilliseconds()
    $otT0 = Get-Date
    Write-OtFile $otChild.Id $otCs @([ordered]@{ sessionId = $otA; cwd = 'C:\p\tabbed'; label = 'one' })
    $otK1 = @(Read-ChatOpenTabs -Dir $otDir -Now $otT0)
    Write-OtFile $otChild.Id $otCs @([ordered]@{ sessionId = $otA; cwd = 'C:\p\tabbed'; label = 'two' })
    $otK2 = @(Read-ChatOpenTabs -Dir $otDir -Now $otT0.AddSeconds(1))
    # the same text: what was parsed, not a parse of its own
    $otD1 = @(Read-ChatHostFiles $otDir $otT0.AddSeconds(2))[0].Data
    $otD2 = @(Read-ChatHostFiles $otDir $otT0.AddSeconds(3))[0].Data
    & $otKill $otChild
    $otK9 = @(Read-ChatOpenTabs -Dir $otDir -Now $otT0.AddSeconds(9))
    $otK11 = @(Read-ChatOpenTabs -Dir $otDir -Now $otT0.AddSeconds(11))
    # the clock set back: a look taken "later" than now counts for nothing,
    # so a window gone since is let go at once, not an hour on
    Write-OtFile $otBack.Id ([DateTimeOffset]::new($otBack.StartTime).ToUnixTimeMilliseconds()) @([ordered]@{ sessionId = $otB; cwd = 'C:\p\tabbed'; label = 'back' })
    $otB1 = @(Read-ChatOpenTabs -Dir $otDir -Now $otT0.AddHours(1))
    & $otKill $otBack
    $otB2 = @(Read-ChatOpenTabs -Dir $otDir -Now $otT0)
}
finally { Stop-Process -Id $otChild.Id, $otBack.Id -Force -EA SilentlyContinue }
Check 'open tabs: a file parsed again once its text changed, and its window looked for once in 10 s - one that died listed 10 s more at most, then its file removed' (
    $otK1.Count -eq 1 -and $otK1[0].Label -eq 'one' -and $otK1[0].HostPid -eq $otChild.Id -and $otK2.Count -eq 1 -and $otK2[0].Label -eq 'two' -and
    $otD1 -and [object]::ReferenceEquals($otD1, $otD2) -and
    $otK9.Count -eq 1 -and $otK11.Count -eq 0 -and -not (Test-Path -LiteralPath (Join-Path $otDir "$($otChild.Id).json"))) "$($otK1.Count) $($otK2.Count) $([object]::ReferenceEquals($otD1, $otD2)) $($otK9.Count) $($otK11.Count)"
Check 'open tabs: a clock set back looks for the window again - one gone since is let go at once' (
    $otB1.Count -eq 1 -and $otB1[0].Label -eq 'back' -and $otB2.Count -eq 0 -and -not (Test-Path -LiteralPath (Join-Path $otDir "$($otBack.Id).json"))) "$($otB1.Count) $($otB2.Count)"
Remove-Item -LiteralPath $otDir -Recurse -Force
# the scan the overlay runs every minute reads a transcript again only once it moved
$cutCache = @{}
$script:ChatqCutOffReads = 0
$cut1 = @(Get-ChatqCutOffChats @() -Cache $cutCache)
$reads1 = $script:ChatqCutOffReads
$cut2 = @(Get-ChatqCutOffChats @() -Cache $cutCache)
$reads2 = $script:ChatqCutOffReads - $reads1
# the new chat the limit cut above: its limit record has no cwd of its own
$cutNl = @($cut1 | Where-Object { $_.Id -eq $nl.sessionId })[0]
Check 'the cut-off scan reads what moved and nothing else, and says where each chat ran' (
    $cut1.Count -ge 1 -and $cut2.Count -eq $cut1.Count -and $reads1 -ge 1 -and $reads2 -eq 0 -and $cutNl.Path -eq $nl.path -and $cutNl.Cwd -eq $newDir) "$($cut1.Count) chats, $reads1 then $reads2 reads, $($cutNl.Cwd)"
# one working now is neither read nor listed - and, forgotten by the cache,
# is read on the next pass that does not skip it
$r0 = $script:ChatqCutOffReads
$cutSkip = @(Get-ChatqCutOffChats @() -Cache $cutCache -Skip @($nl.sessionId))
$readsSkip = $script:ChatqCutOffReads - $r0
$null = @(Get-ChatqCutOffChats @() -Cache $cutCache)
# it moved on: read again, only it, and off the list
$okRec = [ordered]@{ type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); sessionId = $nl.sessionId
    message = [ordered]@{ model = 'claude-fake-1'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'carried on' }) } } | ConvertTo-Json -Compress -Depth 6
[System.IO.File]::AppendAllText($nl.path, $okRec + "`n", $utf8)
$r0 = $script:ChatqCutOffReads
$cutMoved = @(Get-ChatqCutOffChats @() -Cache $cutCache)
$readsMoved = $script:ChatqCutOffReads - $r0
Check 'one working is neither read nor listed; one that moved on is read once more, and leaves' (
    $readsSkip -eq 0 -and $cutSkip.Count -eq $cut1.Count - 1 -and -not @($cutSkip | Where-Object { $_.Id -eq $nl.sessionId }) -and
    $readsMoved -eq 1 -and $cutMoved.Count -eq $cut1.Count - 1 -and -not @($cutMoved | Where-Object { $_.Id -eq $nl.sessionId })) "skip: $readsSkip reads, $($cutSkip.Count); moved: $readsMoved reads, $($cutMoved.Count) of $($cut1.Count)"

# commands, the lock, and the handoffs
$script:ChatOverlayStopWaitMs = 400
$script:OvSpawned = 0
$script:ChatOverlaySpawn = { $script:OvSpawned++; $true }
Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
$ovLock = [System.IO.File]::Open($script:ChatOverlayLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try {
    cyberdeck *> $null
    $cmds = [System.IO.File]::ReadAllText($script:ChatOverlayCmdPath)
    Check 'a running overlay is shown, never started twice' ($script:OvSpawned -eq 0 -and $cmds -match ' show\n') $cmds
    cyberdeck -Stop *> $null
    chatinstall *> $null
    chatuninstall *> $null
    $cmds = [System.IO.File]::ReadAllText($script:ChatOverlayCmdPath)
    Check '-Stop, chatinstall and chatuninstall each tell it' ($cmds -match ' stop\n' -and $cmds -match ' restart\n' -and ([regex]::Matches($cmds, ' stop\n')).Count -eq 2) ($cmds -replace "`n", ' | ')
}
finally { $ovLock.Dispose() }
[System.IO.File]::AppendAllText($script:ChatOverlayCmdPath, "$((Get-Date).ToUniversalTime().AddMinutes(-10).ToString('o')) hide`n", $utf8)
$verbs = @(Receive-ChatOverlayCommands)
Check 'commands are taken once, and a stale one is dropped' (($verbs -join ',') -eq 'show,stop,restart,stop' -and -not (Test-Path -LiteralPath $script:ChatOverlayCmdPath)) ($verbs -join ',')
Send-ChatOverlayCommand 'restart'
$why = Invoke-ChatOverlayCollectLoop (New-ChatOverlayContext) -IntervalMs 10 -MaxCycles 3
$why2 = Invoke-ChatOverlayCollectLoop (New-ChatOverlayContext) -IntervalMs 10 -MaxCycles 2
Check 'the collector loop ends on a restart, or after its passes' ($why -eq 'restart' -and $why2 -eq 'max') "$why $why2"
# chatconsole: a running overlay is told; else one starts with the console
# open - a command left for it would be swept away as it takes its lock
function Get-OvToldCommands([scriptblock]$Do) {
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
    $ovLock = [System.IO.File]::Open($script:ChatOverlayLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
    try { & $Do *> $null; [System.IO.File]::ReadAllText($script:ChatOverlayCmdPath) } finally { $ovLock.Dispose() }
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
}
$cmdsC = Get-OvToldCommands { chatconsole }
$script:OvSpawned = 0
chatconsole *> $null
$launchC = Get-ChatOverlayLaunch -Open console -UiExe 'C:\x\chatq-overlay.exe' -Rust
Check 'chatconsole: a running overlay is told to open it; otherwise one starts with it open' (
    $cmdsC -match ' console\n' -and $script:OvSpawned -eq 1 -and $launchC.Command -like '*--open console*' -and $launchC.Command -like "*Watch-ChatOverlayRustStart `$p *-Open 'console'*") "$cmdsC / $($script:OvSpawned)"
Check 'and the snapshot it saves has no BOM and keeps Hangul' ((Test-Path -LiteralPath $script:ChatOverlayPath) -and
    ([System.IO.File]::ReadAllBytes($script:ChatOverlayPath)[0] -eq [byte][char]'{') -and
    ([System.IO.File]::ReadAllText($script:ChatOverlayPath, $utf8).Contains($tCustom)))
$saved = [System.IO.File]::ReadAllText($script:ChatOverlayPath, $utf8) | ConvertFrom-Json
Check 'schema 1, times as epoch milliseconds' ($saved.schema -eq 1 -and [double]$saved.at -gt 1.7e12 -and @($saved.rows | Where-Object { $_.since -and [double]$_.since -gt 1.7e12 }).Count)
cyberdeck -Unlock *> $null
cyberdeck -Reset *> $null
cyberdeck -Collapse *> $null
$ost = Read-ChatOverlayState
cyberdeck -Expand *> $null
Check 'not running: -Unlock, -Reset and -Collapse wait in overlay-state.json' ((-not $ost.locked) -and $null -eq $ost.x -and $ost.collapsed -and -not (Read-ChatOverlayState).collapsed)
cyberdeck -Lock *> $null
# the native panel's Skin menu pick (App::skin_verb) outlives a save made
# here; none picked is no key at all
$noSkin = -not (Read-ChatOverlayState).PSObject.Properties['skin']
$ostS = Read-ChatOverlayState
Set-ChatqProp $ostS 'skin' 'mini'
Save-ChatOverlayState $ostS
cyberdeck -Unlock *> $null
$ostS = Read-ChatOverlayState
cyberdeck -Lock *> $null
Check 'not running: the Skin menu''s pick is kept through -Unlock and -Lock' (
    $noSkin -and -not $ostS.locked -and $ostS.skin -eq 'mini' -and (Read-ChatOverlayState).skin -eq 'mini' -and (Read-ChatOverlayState).locked)
# its Panel view (App::disguise) too, and since when; and the earlier
# 0.11.11 build's unmask keys, for the native panel to migrate
$noDisguise = -not (Read-ChatOverlayState).PSObject.Properties['disguise']
$ostS = Read-ChatOverlayState
Set-ChatqProp $ostS 'disguise' $true
Set-ChatqProp $ostS 'disguiseAt' ([int64]1800000000000)
Set-ChatqProp $ostS 'unmask' 'zed'
Set-ChatqProp $ostS 'unmaskAt' ([int64]1700000000000)
Save-ChatOverlayState $ostS
cyberdeck -Unlock *> $null
$ostD = Read-ChatOverlayState
cyberdeck -Lock *> $null
Check 'not running: Panel view is kept through -Unlock and -Lock' (
    $noDisguise -and -not $ostD.locked -and $ostD.skin -eq 'mini' -and $ostD.disguise -eq $true -and $ostD.disguiseAt -eq 1800000000000 -and
    $ostD.unmask -eq 'zed' -and $ostD.unmaskAt -eq 1700000000000 -and (Read-ChatOverlayState).disguise -eq $true)
# the native panel has no lock: a stageLocked an older one wrote is not
# carried through a save made here, and -Unlock and -Lock set the WPF
# panel's lock alone
$ostS = Read-ChatOverlayState
Save-ChatOverlayState $ostS
cyberdeck -Unlock *> $null
$ostU = Read-ChatOverlayState
cyberdeck -Lock *> $null
Check 'not running: -Unlock and -Lock set the WPF panel''s lock alone, no stageLocked key' (
    -not $ostU.locked -and -not $ostU.PSObject.Properties['stageLocked'] -and
    (Read-ChatOverlayState).locked -and -not (Read-ChatOverlayState).PSObject.Properties['stageLocked'])
$ostS = Read-ChatOverlayState
$ostS.disguise = $false
$ostS.PSObject.Properties.Remove('disguiseAt')
Save-ChatOverlayState $ostS
$ostS = Read-ChatOverlayState
foreach ($k in 'skin', 'disguise', 'disguiseAt', 'unmask', 'unmaskAt') { $ostS.PSObject.Properties.Remove($k) }
Save-ChatOverlayState $ostS
cyberdeck -AutoStart on *> $null
Check '-AutoStart on is kept in config.json, and read at shell start' ((Get-ChatqConfig).overlay.autoStart -eq $true -and (Test-ChatOverlayAutoStart))
cyberdeck -AutoStart off *> $null
$offKept = (Get-ChatqConfig).overlay.autoStart -eq $false -and -not (Test-ChatOverlayAutoStart)
# Start-ChatOverlayAuto, what a shell and each VS Code window run: one line,
# and the launch's own words kept off it
$script:ChatOverlaySpawn = { $script:OvSpawned++; Write-Host 'launch noise'; $true }
$script:OvSpawned = 0
$auOff = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" })
$auOffN = $script:OvSpawned
Check '-AutoStart off is kept, and honoured: off, nothing started' ($offKept -and ($auOff -join '|') -eq 'off' -and $auOffN -eq 0) "$offKept $($auOff -join '|') $auOffN"
# -AutoStart vscode: kept as the word, on to every reader - a VS Code
# window's Start-ChatOverlayAuto starts it - but a shell's start, which asks
# Test-ChatOverlayVsCodeOnly first (the duty gate's cases are in
# tests/sections/lazy-shell.ps1)
$vsSaid = (cyberdeck -AutoStart vscode *>&1 | Out-String -Width 300).Trim()
$vsKept = (Get-ChatqConfig).overlay.autoStart
$vsOnly = Test-ChatOverlayVsCodeOnly
$vsOn = (Get-ChatOverlayConfig).autoStart -eq $true -and (Test-ChatOverlayAutoStart)
$vsGo = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" })
$vsGoN = $script:OvSpawned
cyberdeck -AutoStart on *> $null
$vsOnAgain = Test-ChatOverlayVsCodeOnly
Check '-AutoStart vscode is kept as the word, says so, reads as on, and a VS Code window starts it; -AutoStart on lifts it' (
    $vsSaid -eq 'start with every VS Code window, not a shell: vscode' -and $vsKept -eq 'vscode' -and $vsOnly -and $vsOn -and
    ($vsGo -join '|') -eq 'started' -and $vsGoN -eq 1 -and -not $vsOnAgain) "$vsSaid / $vsKept $vsOnly $vsOn / $($vsGo -join '|') $vsGoN / $vsOnAgain"
$script:OvSpawned = 0
# a shell started to run a command: none of the duties
$scr = [ordered]@{
    'none' = @(); '-NoLogo' = @('-NoLogo'); '-Command' = @('-Command', 'Get-Date'); '-command lower' = @('-command', 'x')
    '-c' = @('-c', 'x'); '/Command' = @('/Command', 'x'); '-com' = @('-com', 'x'); '-File' = @('-File', 'a.ps1'); '-f' = @('-f', 'a.ps1')
    '-EncodedCommand' = @('-EncodedCommand', 'AA=='); '-ec' = @('-ec', 'AA=='); '-e' = @('-e', 'AA=='); '-enc' = @('-enc', 'AA==')
    '--command' = @('--command', 'x'); '-NoProfile -Command' = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', 'x')
    '-NoExit -Command' = @('-noexit', '-command', 'x'); '-noe -c' = @('-noe', '-c', 'x'); '-Command then -NoExit' = @('-Command', 'x', '-NoExit')
    '-ExecutionPolicy' = @('-ExecutionPolicy', 'Bypass'); '-ex' = @('-ex', 'Bypass'); '-config' = @('-config', 'x'); '-no' = @('-no')
    '-fi' = @('-fi', 'a.ps1'); '-en' = @('-en', 'AA=='); '-co' = @('-co', 'x'); '-NonInteractive' = @('-NonInteractive')
}
$scrWant = 'none=False,-NoLogo=False,-Command=True,-command lower=True,-c=True,/Command=True,-com=True,-File=True,-f=True,-EncodedCommand=True,-ec=True,-e=True,-enc=True,--command=True,-NoProfile -Command=True,-NoExit -Command=False,-noe -c=False,-Command then -NoExit=True,-ExecutionPolicy=False,-ex=False,-config=False,-no=False,-fi=True,-en=True,-co=False,-NonInteractive=False'
$scrGot = @($scr.Keys | ForEach-Object { "$_=$(Test-ChatShellScripted -Arguments $scr[$_])" }) -join ','
Check 'Test-ChatShellScripted: -Command, -File, -EncodedCommand and their short forms are a script, -NoExit before them a shell' ($scrGot -eq $scrWant) $scrGot
cyberdeck -AutoStart on *> $null
$ovLock = [System.IO.File]::Open($script:ChatOverlayLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { $auRun = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" }) } finally { $ovLock.Dispose() }
$auRunN = $script:OvSpawned
$auGo = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" })
$auGoN = $script:OvSpawned
$script:ChatOverlaySpawn = { $script:OvSpawned++; $false }
$auBad = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" })
$script:ChatOverlaySpawn = { $script:OvSpawned++; $true }
Check 'Start-ChatOverlayAuto: running when it runs, started once through the launch, failed when that fails - one line each' (
    ($auRun -join '|') -eq 'running' -and $auRunN -eq 0 -and ($auGo -join '|') -eq 'started' -and $auGoN -eq 1 -and ($auBad -join '|') -eq 'failed') "$($auRun -join '|') $auRunN / $($auGo -join '|') $auGoN / $($auBad -join '|')"
# why it failed goes to overlay.log - the launch's own words, or what it threw -
# since nobody reads a shell's start or the extension's call
$afTag = "t$([guid]::NewGuid().ToString('N').Substring(0, 8))"
$script:ChatOverlaySpawn = { Write-Host "  cannot start the overlay: $afTag"; $false }
$afSaid = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" })
$script:ChatOverlaySpawn = { throw "threw $afTag" }
$afThrew = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" })
$script:ChatOverlaySpawn = { $script:OvSpawned++; $true }
$afLog = @([System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'overlay.log'), $utf8) | Where-Object { $_ -like "*$afTag*" })
Check 'a failed auto-start leaves one line in overlay.log with the reason, and still says only failed' (
    ($afSaid -join '|') -eq 'failed' -and ($afThrew -join '|') -eq 'failed' -and $afLog.Count -eq 2 -and
    $afLog[0].EndsWith("  auto-start failed: cannot start the overlay: $afTag") -and $afLog[1].EndsWith("  auto-start failed: threw $afTag")) "$($afSaid -join '|') $($afThrew -join '|') / $($afLog -join ' / ')"
# on by default on Windows: no overlay block, or no config.json at all
$cfgOv = [System.IO.File]::ReadAllText($script:ChatqConfigPath, $utf8)
$cfgNoOv = Get-ChatqConfig
$cfgNoOv.PSObject.Properties.Remove('overlay')
Save-ChatqJson $script:ChatqConfigPath $cfgNoOv
$defBlock = (Get-ChatOverlayConfig).autoStart
$defBlockT = Test-ChatOverlayAutoStart
Remove-Item -LiteralPath $script:ChatqConfigPath -Force
$defNone = (Get-ChatOverlayConfig).autoStart
$defNoneT = Test-ChatOverlayAutoStart
$script:OvSpawned = 0
$defGo = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" })
[System.IO.File]::WriteAllText($script:ChatqConfigPath, $cfgOv, $utf8)
Check 'autoStart on by default on Windows, with no overlay block or no config.json - and started then' (
    $defBlock -eq $script:ChatqIsWindows -and $defNone -eq $script:ChatqIsWindows -and $defBlockT -eq $script:ChatqIsWindows -and $defNoneT -eq $script:ChatqIsWindows -and
    ($defGo -join '|') -eq $(if ($script:ChatqIsWindows) { 'started' } else { 'off' }) -and $script:OvSpawned -eq [int]$script:ChatqIsWindows) "$defBlock $defBlockT $defNone $defNoneT $($defGo -join '|') $($script:OvSpawned)"
# a config.json that is there but does not read may be the one that says
# off: off, not the default
[System.IO.File]::WriteAllText($script:ChatqConfigPath, '{"overlay":{"autoStart":fal', $utf8)
$badT = Test-ChatOverlayAutoStart
$script:OvSpawned = 0
$badGo = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" })
[System.IO.File]::WriteAllText($script:ChatqConfigPath, $cfgOv, $utf8)
Check 'a config.json that does not read: off, not the default - nothing started' (-not $badT -and ($badGo -join '|') -eq 'off' -and $script:OvSpawned -eq 0) "$badT $($badGo -join '|') $($script:OvSpawned)"
# A close by hand holds until the next sign-in: kept in overlay-state.json
# against when this one began (a synthetic sign-in here), and honoured by
# the auto start - off, as -AutoStart off is - but not by the next sign-in
$script:ChatqSignInSeam = { 1700000000000 }
$script:OvSpawned = 0
$chStop = (cyberdeck -Stop *>&1 | Out-String -Width 300).Trim()
$chMark = (Read-ChatOverlayState).closedSignIn
$chAuto = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" })
$chAutoN = $script:OvSpawned
$script:ChatqSignInSeam = { 1700000900000 }
$chNext = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" })
$chNextN = $script:OvSpawned
Check 'closed by hand: -Stop keeps it against this sign-in and says so; the auto start says off and starts nothing - the next sign-in starts it' (
    $chStop -eq 'the overlay is not running - it stays closed until you next sign in, or cyberdeck starts it' -and [int64]$chMark -eq 1700000000000 -and
    ($chAuto -join '|') -eq 'off' -and $chAutoN -eq 0 -and ($chNext -join '|') -eq 'started' -and $chNextN -eq 1) "$chStop / $chMark / $($chAuto -join '|') $chAutoN / $($chNext -join '|') $chNextN"
# cyberdeck itself, and -AutoStart on, lift it; where no sign-in can be
# told, nothing is kept and nothing is promised
$script:ChatqSignInSeam = { 1700000000000 }
[void](Set-ChatOverlayClosed)
$chHeld = Test-ChatOverlayClosedByHand
# a launch that fails: lifted all the same, and no wait for one to come up
$script:ChatOverlaySpawn = { $false }
cyberdeck *> $null
$script:ChatOverlaySpawn = { $script:OvSpawned++; $true }
$chBare = (Read-ChatOverlayState).closedSignIn
[void](Set-ChatOverlayClosed)
cyberdeck -AutoStart on *> $null
$chOn = (Read-ChatOverlayState).closedSignIn
$script:ChatqSignInSeam = { $null }
$chNone = (cyberdeck -Stop *>&1 | Out-String -Width 300).Trim()
$chNoneMark = (Read-ChatOverlayState).closedSignIn
$chNoneHeld = Test-ChatOverlayClosedByHand
$script:ChatqSignInSeam = $null
Check 'cyberdeck and -AutoStart on lift a close by hand; no sign-in known: nothing kept, the -Stop says only that it is not running' (
    $chHeld -and $null -eq $chBare -and $null -eq $chOn -and $chNone -eq 'the overlay is not running' -and $null -eq $chNoneMark -and -not $chNoneHeld) "$chHeld / $chBare / $chOn / $chNone / $chNoneMark $chNoneHeld"
# chatuninstall's stop is no close: a chatinstall after it in the same
# sign-in starts the overlay again
$script:ChatqSignInSeam = { 1700000000000 }
[void](Set-ChatOverlayClosed)
$chUnWas = Test-ChatOverlayClosedByHand
chatuninstall *> $null
$chUn = (Read-ChatOverlayState).closedSignIn
$script:ChatqSignInSeam = $null
Check 'chatuninstall lifts a close by hand: a reinstall in this sign-in is not left closed' ($chUnWas -and $null -eq $chUn) "$chUnWas / $chUn"
# and it takes the Start menu's shortcut the overlay made: this copy's, not
# another folder's of the same name. A shortcut's words are UTF-16 in it, so
# bytes stand in for one here, at an odd offset; the real one is startmenu.rs's test
$smWas = $env:APPDATA
$env:APPDATA = Join-Path $sb 'start-menu'
try {
    $smDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
    [void](New-Item -ItemType Directory -Force $smDir)
    $smLink = Join-Path $smDir 'Cyberdeck Mk.5.lnk'
    $smMade = Get-ChatqNativeFile 'start-menu.json'
    [void](New-Item -ItemType Directory -Force (Split-Path $smMade -Parent))
    $smPut = { param($data) [System.IO.File]::WriteAllBytes($smLink, [byte[]](@(76) + [System.Text.Encoding]::Unicode.GetBytes("x --start `"$data`" y"))) }
    & $smPut (Join-Path $script:ChatRoot 'data')
    chatuninstall *> $null
    $smUnmade = Test-Path -LiteralPath $smLink
    Set-Content -LiteralPath $smMade -Value '{}'
    $smSaid = (chatuninstall *>&1 | Out-String -Width 300)
    $smMine = Test-Path -LiteralPath $smLink
    $smMark = Test-Path -LiteralPath $smMade
    Set-Content -LiteralPath $smMade -Value '{}'
    & $smPut 'C:\another\data'
    chatuninstall *> $null
    $smOther = Test-Path -LiteralPath $smLink
}
finally { $env:APPDATA = $smWas }
Check 'chatuninstall takes the Start menu''s Cyberdeck Mk.5 the overlay made, and says so; one it did not make, or another folder''s, stays' (
    $smUnmade -and -not $smMine -and -not $smMark -and $smOther -and $smSaid -like '*removed Cyberdeck Mk.5 from the Start menu*') "$smUnmade / $smMine $smMark / $smOther / $smSaid"
# the real sign-in, where the seams stand in everywhere else: this
# session's sihost (or Explorer) start - read, the same each time, and
# before this process began. None in a session with neither (over SSH)
if ($script:ChatqIsWindows) {
    $siSess = (Get-Process -Id $PID).SessionId
    $siDesk = @(Get-Process -Name sihost, explorer -EA SilentlyContinue | Where-Object { $_.SessionId -eq $siSess }).Count -gt 0
    $siA = Get-ChatqSignInAt
    $siB = Get-ChatqSignInAt
    $siMe = ConvertTo-ChatOverlayMs (Get-Process -Id $PID).StartTime
    if ($siDesk) {
        Check 'Get-ChatqSignInAt reads this sign-in: there, the same twice, not after this process started' (
            $null -ne $siA -and [int64]$siA -eq [int64]$siB -and [int64]$siA -le [int64]$siMe) "$siA $siB $siMe"
    }
    else { Check 'Get-ChatqSignInAt in a session with no desktop: no sign-in, both times' ($null -eq $siA -and $null -eq $siB) "$siA $siB" }
}
# The code the overlay loaded, looked at again once a minute: a change -
# a newer write, or a copy that kept the old times but not the length -
# restarts it once it has held still 5 s; none noted, never.
$csDir = Join-Path $sb 'codestamp'
$csSrc = Join-Path $csDir 'src'
New-ChatqDir $csSrc
$csMain = Join-Path $csDir 'main.ps1'
[System.IO.File]::WriteAllText($csMain, '# main')
[System.IO.File]::WriteAllText((Join-Path $csSrc 'a.ps1'), '# a')
$csFn = ${function:Get-ChatOverlayCodeStamp}
$csWas = Get-ChatOverlayCodeStamp $csMain $csSrc
${function:Get-ChatOverlayCodeStamp} = { & $csFn $csMain $csSrc }
try {
    $csCtx = New-ChatOverlayContext
    $csNever = Test-ChatOverlayCodeChanged $csCtx
    $csT0 = Get-Date
    $csCtx.CodeStamp = $csWas
    $csCtx.CodeLookAt = $csT0
    $csSame = Test-ChatOverlayCodeChanged $csCtx $csT0.AddSeconds(61)
    [System.IO.File]::WriteAllText((Join-Path $csSrc 'a.ps1'), '# a, longer')
    (Get-Item -LiteralPath (Join-Path $csSrc 'a.ps1')).LastWriteTime = [datetime]'2020-01-01'
    $csSoon = Test-ChatOverlayCodeChanged $csCtx $csT0.AddSeconds(90)
    $csSeen = Test-ChatOverlayCodeChanged $csCtx $csT0.AddSeconds(122)
    $csHeld = Test-ChatOverlayCodeChanged $csCtx $csT0.AddSeconds(124)
    $csGo = Test-ChatOverlayCodeChanged $csCtx $csT0.AddSeconds(127)
    [System.IO.File]::WriteAllText((Join-Path $csSrc 'b.ps1'), '# b')
    $csMore = Test-ChatOverlayCodeChanged $csCtx $csT0.AddSeconds(128)
    $csMoreGo = Test-ChatOverlayCodeChanged $csCtx $csT0.AddSeconds(134)
}
finally { ${function:Get-ChatOverlayCodeStamp} = $csFn }
$csGone = Get-ChatOverlayCodeStamp (Join-Path $csDir 'no-such.ps1') $csSrc
Check 'a code change: looked at once a minute, a restart only once it held 5 s - a new part holds it off again; none noted or no script, never' (
    $csWas -like 'main.ps1:*|a.ps1:*' -and -not $csNever -and -not $csSame -and -not $csSoon -and -not $csSeen -and -not $csHeld -and $csGo -and
    -not $csMore -and $csMoreGo -and $null -eq $csGone) "$csWas / $csNever $csSame $csSoon $csSeen $csHeld $csGo $csMore $csMoreGo / $csGone"
cyberdeck -AutoStart off *> $null
# the overlay log: a line once in 5 minutes, unless it is something clicked
$olTag = "open: t$([guid]::NewGuid().ToString('N').Substring(0, 8))"
Write-ChatOverlayLog $olTag
Write-ChatOverlayLog $olTag
Write-ChatOverlayLog "$olTag ended 0" -Always
Write-ChatOverlayLog "$olTag ended 0" -Always
$olLines = @([System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'overlay.log'), $utf8))
$olOnce = @($olLines | Where-Object { $_.EndsWith("  $olTag") }).Count
$olTwice = @($olLines | Where-Object { $_.EndsWith("  $olTag ended 0") }).Count
Check 'overlay.log: the same line once in 5 minutes; with -Always, every time' ($olOnce -eq 1 -and $olTwice -eq 2) "$olOnce $olTwice"
# past 500 lines held back, those 5 minutes old let go as the next is
# written - a newer one still held back, an old one written again
$olSeen = $script:ChatOverlayLogSeen
$script:ChatOverlayLogSeen = @{}
try {
    $olOld = [datetime]::Now.AddMinutes(-6)
    foreach ($i in 1..600) { $script:ChatOverlayLogSeen["$olTag old $i"] = $olOld }
    foreach ($i in 1..10) { $script:ChatOverlayLogSeen["$olTag new $i"] = [datetime]::Now }
    Write-ChatOverlayLog "$olTag next"
    $olKept = $script:ChatOverlayLogSeen.Count
    Write-ChatOverlayLog "$olTag new 3"
    Write-ChatOverlayLog "$olTag old 7"
}
finally { $script:ChatOverlayLogSeen = $olSeen }
$olLines = @([System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'overlay.log'), $utf8))
$olNew = @($olLines | Where-Object { $_.EndsWith("  $olTag new 3") }).Count
$olAgain = @($olLines | Where-Object { $_.EndsWith("  $olTag old 7") }).Count
Check 'overlay.log: past 500 lines held back, those 5 minutes old let go - a newer one still held back' ($olKept -eq 11 -and $olNew -eq 0 -and $olAgain -eq 1) "$olKept $olNew $olAgain"
cyberdeck -Hotkey 'Ctrl+Hyper+Q' *> $null
Check 'a hotkey it cannot read is refused, not saved' ((Get-ChatOverlayConfig).hotkey -eq 'Ctrl+Alt+Shift+O')
$chkDefault = (Get-ChatOverlayConfig).consoleHotkey
cyberdeck -ConsoleHotkey none *> $null
$chkNone = (Get-ChatOverlayConfig).consoleHotkey
cyberdeck -ConsoleHotkey 'Ctrl+Hyper+Q' *> $null
Check 'the console''s hotkey: Ctrl+Alt+Shift+Q unless set, none for no key, nonsense refused' (
    $chkDefault -eq 'Ctrl+Alt+Shift+Q' -and $chkNone -eq 'none' -and (Get-ChatOverlayConfig).consoleHotkey -eq 'none') "$chkDefault $chkNone"
Set-ChatOverlayConfig @{ consoleHotkey = 'Ctrl+Alt+Shift+Q' }
$chkDefault = (Get-ChatOverlayConfig).nextHotkey
cyberdeck -NextHotkey none *> $null
$chkNone = (Get-ChatOverlayConfig).nextHotkey
cyberdeck -NextHotkey 'Ctrl+Hyper+U' *> $null
Check 'the next chat''s hotkey: Ctrl+Alt+Shift+U unless set, none for no key, nonsense refused' (
    $chkDefault -eq 'Ctrl+Alt+Shift+U' -and $chkNone -eq 'none' -and (Get-ChatOverlayConfig).nextHotkey -eq 'none') "$chkDefault $chkNone"
Set-ChatOverlayConfig @{ nextHotkey = 'Ctrl+Alt+Shift+U' }
cyberdeck -Theme light -Opacity 85 *> $null
$oc = Get-ChatOverlayConfig
cyberdeck -Opacity 5 *> $null
Check '-Theme and -Opacity are kept, a percent read as one, nonsense refused' ($oc.theme -eq 'light' -and $oc.opacity -eq 0.85 -and (Get-ChatOverlayConfig).opacity -eq 0.85) "$($oc.theme) $($oc.opacity)"
Set-ChatOverlayConfig @{ theme = 'purple' }
Check 'a theme it does not know draws dark' ((Get-ChatOverlayConfig).theme -eq 'dark')
cyberdeck -Theme VSCode *> $null
Check '-Theme vscode is taken, and kept in its own word' ((Get-ChatOverlayConfig).theme -ceq 'vscode') (Get-ChatOverlayConfig).theme
Set-ChatOverlayConfig @{ theme = 'dark'; opacity = 0.94 }
# the panel's size: -Width and -Rows, kept, and a running panel told
$wrSaid = @(cyberdeck -Width 460 -Rows 12 6>&1 | ForEach-Object { "$_" })
$wr1 = Get-ChatOverlayConfig
cyberdeck -Width 200 *> $null
cyberdeck -Width 801 *> $null
cyberdeck -Rows 0 *> $null
cyberdeck -Rows 31 -Width 500 *> $null
$wr2 = Get-ChatOverlayConfig
Check '-Width and -Rows are kept and said - the width for macOS, the Windows panel as wide as a tile; out of range refused, and nothing else on that line saved either' (
    $wr1.width -eq 460 -and $wr1.maxRows -eq 12 -and ($wrSaid -join '|') -like '*width: 460 - for macOS; the panel here is as wide as a tile*' -and ($wrSaid -join '|') -like '*rows: 12 at most*' -and
    $wr2.width -eq 460 -and $wr2.maxRows -eq 12) "$($wr1.width) $($wr1.maxRows) / $($wr2.width) $($wr2.maxRows) / $($wrSaid -join '|')"
# charlie is cyberdeck's name from 0.10.11 to 0.11.10, and a profile, a
# habit or a script may still type it: an alias, the same command
$alSaid = @(charlie -Width 100 *>&1 | ForEach-Object { "$_" })
$chSaid = @(cyberdeck -Width 100 *>&1 | ForEach-Object { "$_" })
$alCmd = Get-Command charlie -EA SilentlyContinue
$alGlobal = Get-Alias -Name charlie -Scope Global -EA SilentlyContinue
$alHelp = Get-Help charlie -EA SilentlyContinue
Check 'charlie still works: -Width 100 says what cyberdeck -Width 100 says; Get-Command finds the alias of cyberdeck, set Global, and Get-Help cyberdeck''s help' (
    $chSaid.Count -and ($alSaid -join '|') -eq ($chSaid -join '|') -and $alCmd -and $alCmd.CommandType -eq 'Alias' -and $alCmd.ResolvedCommand.Name -eq 'cyberdeck' -and
    $alGlobal -and $alGlobal.Definition -eq 'cyberdeck' -and
    $alHelp -and $alHelp.Name -eq 'cyberdeck' -and "$($alHelp.Synopsis)" -like 'A small always-on-top panel*') "$($alSaid -join '|') / $($chSaid -join '|') / $($alCmd.CommandType) $($alCmd.Definition) / global $($alGlobal.Definition) / $($alHelp.Name)"
# the name it had before cyberdeck was swapped, not aliased
Check 'chatoverlay, the name before cyberdeck, is no command' (-not (Get-Command chatoverlay -EA SilentlyContinue)) "$((Get-Command chatoverlay -EA SilentlyContinue).CommandType)"
# and nothing else in the code says it: the alias and the help's note of it
# keep it - each matched by its text, wherever it moves - and each is still
# there; and the old extension ID, which Get-ChatExtensionInstalled looks for
$oldKept = 'Set-Alias -Name charlie -Value cyberdeck', 'charlie, its name from', 'charlie-and-the-chat-factory)-'
$oldSeen = @{}
$oldLeft = @(foreach ($oldFile in @(Get-ChildItem -LiteralPath (Join-Path $root 'src') -Filter '*.ps1') + @(Get-Item -LiteralPath (Join-Path $root 'Chat-Session-Agent-Mk5.ps1'))) {
        $oldN = 0
        foreach ($oldRest in [System.IO.File]::ReadAllLines($oldFile.FullName, $utf8)) {
            $oldN++
            foreach ($oldK in $oldKept) { if ($oldRest.Contains($oldK)) { $oldSeen[$oldK] = $true; $oldRest = $oldRest.Replace($oldK, '') } }
            if ($oldRest.Contains('charlie')) { "$($oldFile.Name):$oldN" }
        }
    })
Check 'the code says charlie only in the alias and the help''s note' (
    -not $oldLeft.Count -and $oldSeen.Count -eq $oldKept.Count) "left in $($oldLeft -join ', ') / $($oldSeen.Count) of $($oldKept.Count) kept"
Set-ChatOverlayConfig @{ width = 5000; maxRows = 0 }
$wrHeld = Get-ChatOverlayConfig
Set-ChatOverlayConfig @{ width = -3; maxRows = 99 }
$wrHeld2 = Get-ChatOverlayConfig
Check 'a width or row count out of range in config.json is held to it: 260 to 800, 1 to 30' (
    $wrHeld.width -eq 800 -and $wrHeld.maxRows -eq 1 -and $wrHeld2.width -eq 260 -and $wrHeld2.maxRows -eq 30) "$($wrHeld.width) $($wrHeld.maxRows) $($wrHeld2.width) $($wrHeld2.maxRows)"
$cmdsW = Get-OvToldCommands { cyberdeck -Width 420 -Rows 6 }
Check 'a running panel is told to reload them' ($cmdsW -match ' reload\n' -and (Get-ChatOverlayConfig).width -eq 420 -and (Get-ChatOverlayConfig).maxRows -eq 6) ($cmdsW -replace "`n", ' | ')
Set-ChatOverlayConfig @{ width = 380; maxRows = 8 }
$uvDefault = (Get-ChatOverlayConfig).usageView
$cxuDefault = (Get-ChatOverlayConfig).codexUsage
cyberdeck -UsageView bars -CopilotUsage off -CodexUsage off *> $null
$uvSet = Get-ChatOverlayConfig
Set-ChatOverlayConfig @{ usageView = 'sideways' }
Check 'usage as lines unless -UsageView bars; -CopilotUsage and -CodexUsage off kept; a view it does not know draws lines' (
    $uvDefault -eq 'lines' -and $uvSet.usageView -eq 'bars' -and -not $uvSet.copilotUsage -and $cxuDefault -and -not $uvSet.codexUsage -and
    (Get-ChatOverlayConfig).usageView -eq 'lines') "$uvDefault $($uvSet.usageView) $($uvSet.copilotUsage) $cxuDefault $($uvSet.codexUsage)"
Set-ChatOverlayConfig @{ usageView = 'lines'; copilotUsage = $true; codexUsage = $true }
# compact rows and the chip's rest: kept, said, a running panel told
$cmDefault = (Get-ChatOverlayConfig).prompts
$cmSaid = @(cyberdeck -Compact on -ChipDelay 250 6>&1 | ForEach-Object { "$_" })
$cm1 = Get-ChatOverlayConfig
cyberdeck -ChipDelay 50 *> $null
cyberdeck -ChipDelay 3001 -Compact off *> $null
$cm2 = Get-ChatOverlayConfig
$cmdsC = Get-OvToldCommands { cyberdeck -Compact off -ChipDelay 600 }
$cm3 = Get-ChatOverlayConfig
Check '-Compact on is compact rows, -ChipDelay kept, both said; out of range refused with the rest of its line; a running panel told' (
    $cmDefault -and -not $cm1.prompts -and $cm1.chipDelayMs -eq 250 -and ($cmSaid -join '|') -like '*compact rows: on*' -and ($cmSaid -join '|') -like '*open chip: after a 250 ms rest*' -and
    -not $cm2.prompts -and $cm2.chipDelayMs -eq 250 -and $cmdsC -match ' reload\n' -and $cm3.prompts -and $cm3.chipDelayMs -eq 600) "$($cm1.prompts) $($cm1.chipDelayMs) / $($cm2.prompts) $($cm2.chipDelayMs) / $($cm3.prompts) $($cm3.chipDelayMs) / $($cmSaid -join '|')"
Set-ChatOverlayConfig @{ prompts = $true; chipDelayMs = 400 }
# 0.12.0: Windows has one host and one panel, the Rust ones - cyberdeck has
# no -Panel and no -Host, and what config.json and the shell's environment say
# of PowerShell's host or the WPF panel is read and ignored there (said once a
# version in overlay.log).
$script:ChatOverlaySpawn = { $true }
$ovLogLike = { param($p) try { @([System.IO.File]::ReadAllLines((Join-Path $script:ChatqLogDir 'overlay.log'), $utf8) | Where-Object { $_ -like $p }) } catch { @() } }
$gnPanel = try { cyberdeck -Panel native *> $null; 'took' } catch { 'refused' }
$gnHost = try { cyberdeck -Host rust *> $null; 'took' } catch { 'refused' }
$gnParams = (Get-Command cyberdeck).Parameters
Check 'cyberdeck has no -Panel and no -Host: both refused, no parameter of either name' (
    $gnPanel -eq 'refused' -and $gnHost -eq 'refused' -and -not $gnParams.ContainsKey('Panel') -and -not $gnParams.ContainsKey('HostKind') -and -not $gnParams.ContainsKey('Host')) "$gnPanel $gnHost"
# -HostCheck: a JSON bool in config.json's overlay, said; a running overlay
# restarted for it on Windows (the Rust host reads the word at its start only),
# a reload anywhere else, and for any other setting; off Windows it says it is
# for the Rust host.
$hcKeep = @{ Win = $script:ChatqIsWindows; Cfg = Read-TestFile $script:ChatqConfigPath }
try {
    $script:ChatqIsWindows = $true
    $hcSaid = @(cyberdeck -HostCheck on 6>&1 | ForEach-Object { "$_" })
    $hcOn = (([System.IO.File]::ReadAllText($script:ChatqConfigPath) | ConvertFrom-Json).overlay).hostCheck
    $cmdsHcR = Get-OvToldCommands { cyberdeck -HostCheck off }
    $hcOff = (([System.IO.File]::ReadAllText($script:ChatqConfigPath) | ConvertFrom-Json).overlay).hostCheck
    $cmdsHcRows = Get-OvToldCommands { cyberdeck -Rows 7 }
    $script:ChatqIsWindows = $false
    $hcMacSaid = @(cyberdeck -HostCheck on 6>&1 | ForEach-Object { "$_" })
    $cmdsHcM = Get-OvToldCommands { cyberdeck -HostCheck on }
    $script:ChatqIsWindows = $true
    $hcBad = try { cyberdeck -HostCheck maybe *> $null; 'took' } catch { 'refused' }
}
finally {
    $script:ChatqIsWindows = $hcKeep.Win
    Restore-TestFile $script:ChatqConfigPath $hcKeep.Cfg
}
Check '-HostCheck on|off kept as a JSON bool and said, the line for the Rust host only off Windows; a running overlay restarted for it on Windows, a reload off it and for any other setting; a word it does not know refused' (
    $hcOn -is [bool] -and $hcOn -and $hcOff -is [bool] -and -not $hcOff -and ($hcSaid -join '|') -like '*host check: on - a PowerShell checker beside the Rust host, about 130 MB while it runs*' -and
    ($hcSaid -join '|') -notlike '*for the Rust host - Windows only*' -and ($hcMacSaid -join '|') -like '*for the Rust host - Windows only*' -and
    $cmdsHcR -match ' restart\n' -and $cmdsHcR -notmatch ' reload\n' -and $cmdsHcRows -match ' reload\n' -and $cmdsHcRows -notmatch ' restart\n' -and
    $cmdsHcM -match ' reload\n' -and $cmdsHcM -notmatch ' restart\n' -and $hcBad -eq 'refused') "$hcOn $hcOff $hcBad / $($hcSaid -join '|') / $($hcMacSaid -join '|') / $($cmdsHcR -replace "`n", ' | ') / $($cmdsHcRows -replace "`n", ' | ') / $($cmdsHcM -replace "`n", ' | ')"
# -ServiceStatus: overlay.serviceStatus, a JSON bool, said; read raw by the Rust
# host and again when config.json changes, so a running overlay is sent a
# reload - on Windows too, which -HostCheck is not; off Windows it says it is
# for the Rust host. The default (key missing) is on, so nothing writes it.
$ssKeep = @{ Win = $script:ChatqIsWindows; Cfg = Read-TestFile $script:ChatqConfigPath }
try {
    $script:ChatqIsWindows = $true
    # the default is on: another setting leaves the key unwritten
    $null = Get-OvToldCommands { cyberdeck -Rows 7 }
    $null = Get-OvToldCommands { cyberdeck -HostCheck on }
    $ssDefOv = (([System.IO.File]::ReadAllText($script:ChatqConfigPath) | ConvertFrom-Json).overlay)
    $ssDefault = $null -ne $ssDefOv -and $null -eq $ssDefOv.PSObject.Properties['serviceStatus']
    $ssSaid = @(cyberdeck -ServiceStatus off 6>&1 | ForEach-Object { "$_" })
    $ssOff = (([System.IO.File]::ReadAllText($script:ChatqConfigPath) | ConvertFrom-Json).overlay).serviceStatus
    $cmdsSs = Get-OvToldCommands { cyberdeck -ServiceStatus on }
    $ssOn = (([System.IO.File]::ReadAllText($script:ChatqConfigPath) | ConvertFrom-Json).overlay).serviceStatus
    $ssOnSaid = @(cyberdeck -ServiceStatus on 6>&1 | ForEach-Object { "$_" })
    $script:ChatqIsWindows = $false
    $ssMacSaid = @(cyberdeck -ServiceStatus off 6>&1 | ForEach-Object { "$_" })
    $script:ChatqIsWindows = $true
    $ssBad = try { cyberdeck -ServiceStatus maybe *> $null; 'took' } catch { 'refused' }
    $ssHelp = (Get-Help cyberdeck -Parameter ServiceStatus | Out-String)
    $ssEx = (Get-Help cyberdeck -Examples | Out-String)
}
finally {
    $script:ChatqIsWindows = $ssKeep.Win
    Restore-TestFile $script:ChatqConfigPath $ssKeep.Cfg
}
Check '-ServiceStatus on|off kept as a JSON bool and said, a running overlay sent a reload and never a restart, the line for the Rust host only off Windows; a word it does not know refused; it has help and an example, and a line on the cheat sheet' (
    $ssDefault -and $ssOff -is [bool] -and -not $ssOff -and $ssOn -is [bool] -and $ssOn -and ($ssSaid -join '|') -like '*service status: off - nothing asked*' -and
    ($ssOnSaid -join '|') -like '*service status: on - status.claude.com*' -and ($ssSaid -join '|') -notlike '*Windows only*' -and ($ssMacSaid -join '|') -like '*for the Rust host - Windows only*' -and
    $cmdsSs -match ' reload\n' -and $cmdsSs -notmatch ' restart\n' -and $ssBad -eq 'refused' -and $ssHelp -like '*status.claude.com*' -and $ssEx -like '*cyberdeck -ServiceStatus off*' -and
    (chat *>&1 | Out-String) -like '*cyberdeck -ServiceStatus on|off*') "$ssOff $ssOn $ssBad / $($ssSaid -join '|') / $($ssOnSaid -join '|') / $($ssMacSaid -join '|') / $($cmdsSs -replace "`n", ' | ')"
# chatqlist's status line, after the usage line: only while the overlay runs and
# a fresh reading in its header.service has a component not operational; red for
# an outage (the error tone), yellow for degraded or partial, grey for
# maintenance (Set-SvcOverlayFile and its helpers are in find-delete.ps1)
$slWas = Read-TestFile $script:ChatOverlayPath
$slInc = [ordered]@{ name = 'Elevated errors on Claude Code'; status = 'investigating'; impact = 'major'; link = 'https://stspg.io/fx0example'; since = [DateTimeOffset]::UtcNow.AddMinutes(-47).ToUnixTimeMilliseconds() }
$slSince = [DateTimeOffset]::FromUnixTimeMilliseconds($slInc.since).LocalDateTime.ToString('HH:mm')
$slCc = @(@{ name = 'Claude Code'; status = 'partial_outage' }, @{ name = 'Claude API (api.anthropic.com)'; status = 'operational' })
$script:SlSeen = New-Object System.Collections.Generic.List[object]
function Write-Host {
    # no param block: the words and the -ForegroundColor are read out of $args
    $slText = @(); $slColor = ''
    for ($slI = 0; $slI -lt $args.Count; $slI++) {
        $slA = $args[$slI]
        if ($slA -is [string] -and $slA -eq '-ForegroundColor') { $slColor = "$($args[$slI + 1])"; $slI++ }
        elseif ($slA -is [string] -and $slA -in '-NoNewline', '-BackgroundColor') { if ($slA -eq '-BackgroundColor') { $slI++ } }
        else { $slText += "$slA" }
    }
    $script:SlSeen.Add([pscustomobject]@{ Text = ($slText -join ' '); Color = $slColor })
}
$slGot = [ordered]@{}
# a usage line always printed, so "after the usage line" is a real order
$slUsageWas = ${function:Get-ChatqUsage}
try {
    ${function:Get-ChatqUsage} = { @([pscustomobject]@{ Provider = 'Claude'; Parts = @('5h 42%', 'week 18%'); AsOf = '12:00' }) }
    $slRun = {
        param($Name, $Service, [switch]$NoLock)
        Set-SvcOverlayFile $Service
        $script:SlSeen.Clear()
        Invoke-SvcOverlay { $null = Write-ChatqList } -NoLock:$NoLock
        $slGot[$Name] = @($script:SlSeen | Where-Object { $_.Text -like '  status  *' })
        $slGot["$Name-all"] = @($script:SlSeen | ForEach-Object { $_.Text })
    }
    & $slRun 'inc' (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 $slCc @($slInc)))
    & $slRun 'major' (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 @(@{ name = 'Claude Code'; status = 'major_outage' })))
    & $slRun 'maint' (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 @(@{ name = 'Claude Code'; status = 'under_maintenance' })))
    & $slRun 'two' (New-SvcState @((New-SvcProvider 'Claude' 'https://status.claude.com' 5 $slCc @($slInc)), (New-SvcProvider 'Codex' 'https://status.openai.com' 5 @(@{ name = 'CLI'; status = 'degraded_performance' }))))
    & $slRun 'ok' (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 @(@{ name = 'Claude Code'; status = 'operational' })))
    & $slRun 'stale' (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 610 $slCc @($slInc)))
    & $slRun 'off' (New-SvcState @() -On $false -CheckedAgoSec $null)
    & $slRun 'nosvc' $null
    & $slRun 'nolock' (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 $slCc @($slInc))) -NoLock
}
finally {
    ${function:Get-ChatqUsage} = $slUsageWas
    Remove-Item -LiteralPath Function:\Write-Host -Force -EA SilentlyContinue
    Restore-TestFile $script:ChatOverlayPath $slWas
}
$slL = $slGot.inc | Select-Object -First 1
$slUse = [array]::IndexOf(@($slGot['inc-all']), (@($slGot['inc-all']) | Where-Object { $_ -like '  usage  *' } | Select-Object -First 1))
$slAt = [array]::IndexOf(@($slGot['inc-all']), $slL.Text)
Check 'chatqlist: a status line after the usage line - the component, its words, the title, since HH:mm and the link, yellow for partial; red for a major outage; grey for maintenance; one line a provider' (
    $slGot.inc.Count -eq 1 -and $slL.Text -eq "  status  Claude Code: partial outage - Elevated errors on Claude Code (since $slSince) $($script:ChatqDot) https://stspg.io/fx0example" -and $slL.Color -eq 'Yellow' -and
    $slUse -ge 0 -and $slUse -lt $slAt -and $slGot.major.Count -eq 1 -and $slGot.major[0].Color -eq 'Red' -and $slGot.major[0].Text -eq "  status  Claude Code: major outage $($script:ChatqDot) https://status.claude.com" -and
    $slGot.maint.Count -eq 1 -and $slGot.maint[0].Color -eq 'DarkGray' -and $slGot.two.Count -eq 2 -and $slGot.two[1].Text -like '  status  Codex CLI: degraded performance*' -and $slGot.two[1].Color -eq 'Yellow') "$($slGot.inc.Text) / $($slGot.major.Text) / $($slGot.two.Text -join ' | ') / all: $($slGot['inc-all'] -join ' | ') / $($slGot.inc.Color) $($slGot.major.Color) $($slGot.maint.Color) $($slGot.maint.Count)"
Check 'chatqlist: no status line when all is operational, the reading is over 10 minutes old, the setting is off, the snapshot has no header.service or no overlay runs' (
    -not $slGot.ok.Count -and -not $slGot.stale.Count -and -not $slGot.off.Count -and -not $slGot.nosvc.Count -and -not $slGot.nolock.Count) "$($slGot.ok.Count) $($slGot.stale.Count) $($slGot.off.Count) $($slGot.nosvc.Count) $($slGot.nolock.Count)"
# Windows always starts the Rust host (Start-ChatOverlayProcess): the exe the
# script's version has - staged in a folder of the test's own; the seam is told
# which - whatever config.json says of host and panel, whatever CHATQ_RUST_HOST
# and a hand-over say, whatever fuse files an older version left, and whatever
# a copy older than 0.12.0 passes (-Wpf, -UiExe). -Open console is handed on.
$chKeep = @{ Root = $script:ChatRoot; Env = $env:CHATQ_RUST_HOST; Hand = $env:CHATQ_RUST_HOST_HANDOVER; Win = $script:ChatqIsWindows; Spawn = $script:ChatOverlaySpawn; Cfg = Read-TestFile $script:ChatqConfigPath
    PFuse = Read-TestFile (Get-ChatqNativeFile 'panel-fuse.json'); HFuse = Read-TestFile (Get-ChatqNativeFile 'host-fuse.json') }
$chRoot = Join-Path $script:ChatqData 'chooser-root'
$chGot = [ordered]@{}
$chExe = ''
try {
    $script:ChatRoot = $chRoot
    $chExe = [System.IO.Path]::Combine($chRoot, 'bin', (Get-ChatOverlayPanelVersion), 'x86_64-pc-windows-msvc', 'chatq-overlay.exe')
    New-Item -ItemType Directory -Force -Path ([System.IO.Path]::GetDirectoryName($chExe)) | Out-Null
    [System.IO.File]::WriteAllBytes($chExe, [byte[]]@())
    $script:ChatqIsWindows = $true
    $script:ChatOverlaySpawn = { param($Open, $UiExe, $Kind) $script:ChKind = "$Kind|$UiExe|$Open"; $true }
    $ch = {
        param([string]$Name, [hashtable]$Cfg, [string]$EnvV, [scriptblock]$Call, [string]$Hand = '')
        Set-ChatOverlayConfig $Cfg
        $env:CHATQ_RUST_HOST = $EnvV
        $env:CHATQ_RUST_HOST_HANDOVER = $Hand
        $script:ChKind = $null
        [void](& $Call)
        $chGot[$Name] = $script:ChKind
    }
    $rp = @{ host = 'rust'; panel = 'native' }
    & $ch 'all' $rp '1' { Start-ChatOverlayProcess }
    & $ch 'unset' $rp '' { Start-ChatOverlayProcess }
    & $ch 'env 0' $rp '0' { Start-ChatOverlayProcess }
    # no host word at all: the default on Windows is the Rust host
    [System.IO.File]::WriteAllText($script:ChatqConfigPath, '{"overlay":{"panel":"native"}}')
    & $ch 'no host word' @{ panel = 'native' } '1' { Start-ChatOverlayProcess }
    & $ch 'host ps' @{ host = 'ps'; panel = 'native' } '1' { Start-ChatOverlayProcess }
    & $ch 'host shadow' @{ host = 'shadow'; panel = 'native' } '1' { Start-ChatOverlayProcess }
    & $ch 'panel ps' @{ host = 'rust'; panel = 'ps' } '1' { Start-ChatOverlayProcess }
    & $ch 'console' $rp '1' { Start-ChatOverlayProcess -Open console }
    # what a copy older than 0.12.0 sends: -Wpf, and an exe of its own finding
    & $ch 'wpf' $rp '1' { Start-ChatOverlayProcess -Wpf }
    & $ch 'given' $rp '1' { Start-ChatOverlayProcess -UiExe 'C:\no\such\chatq-overlay.exe' -Open console }
    # the fuse files an older version left, this version's: nothing reads them
    Save-ChatqJson (Get-ChatqNativeFile 'panel-fuse.json') ([ordered]@{ version = (Get-ChatOverlayPanelVersion); why = 'test'; told = $false })
    Save-ChatqJson (Get-ChatqNativeFile 'host-fuse.json') ([ordered]@{ version = (Get-ChatOverlayPanelVersion); why = 'test'; told = $false })
    & $ch 'fuses' $rp '1' { Start-ChatOverlayProcess }
    # the Rust host's hand-over, which an older exe sets: ignored, this version's or not
    & $ch 'handover this version' $rp '' { Start-ChatOverlayProcess } (Get-ChatOverlayPanelVersion)
    & $ch 'handover other version' $rp '' { Start-ChatOverlayProcess } '0.0.1'
    # the old headless host's name: a shim that starts the Rust host, -UiExe ignored
    & $ch 'headless shim' $rp '' { Start-ChatOverlayHeadlessHost -UiExe 'C:\old\chatq-overlay.exe' -Open console }
    & $ch 'headless shim, no open' $rp '' { Start-ChatOverlayHeadlessHost -UiExe 'C:\old\chatq-overlay.exe' }
    # none staged: the seam is told no exe, and this is the Rust host's start still
    $script:ChatRoot = Join-Path $script:ChatqData 'chooser-empty-root'
    & $ch 'none staged' $rp '1' { Start-ChatOverlayProcess }
    $script:ChatRoot = $chRoot
    $script:ChatqIsWindows = $false
    & $ch 'not Windows' $rp '1' { Start-ChatOverlayProcess -UiExe $chExe }
}
finally {
    $script:ChatRoot = $chKeep.Root
    $env:CHATQ_RUST_HOST = $chKeep.Env
    $env:CHATQ_RUST_HOST_HANDOVER = $chKeep.Hand
    $script:ChatqIsWindows = $chKeep.Win
    $script:ChatOverlaySpawn = $chKeep.Spawn
    Restore-TestFile $script:ChatqConfigPath $chKeep.Cfg
    Restore-TestFile (Get-ChatqNativeFile 'panel-fuse.json') $chKeep.PFuse
    Restore-TestFile (Get-ChatqNativeFile 'host-fuse.json') $chKeep.HFuse
    Remove-Item -LiteralPath $chRoot -Recurse -Force -EA SilentlyContinue
}
$chWant = [ordered]@{
    'all' = "rust|$chExe|"; 'unset' = "rust|$chExe|"; 'env 0' = "rust|$chExe|"; 'no host word' = "rust|$chExe|"; 'host ps' = "rust|$chExe|"; 'host shadow' = "rust|$chExe|"; 'panel ps' = "rust|$chExe|"
    'console' = "rust|$chExe|console"; 'wpf' = "rust|$chExe|"; 'given' = "rust|$chExe|console"; 'fuses' = "rust|$chExe|"
    'handover this version' = "rust|$chExe|"; 'handover other version' = "rust|$chExe|"; 'headless shim' = "rust|$chExe|console"; 'headless shim, no open' = "rust|$chExe|"
    'none staged' = 'rust||'; 'not Windows' = 'ps||'
}
$chOff = @($chWant.Keys | Where-Object { $chGot[$_] -ne $chWant[$_] } | ForEach-Object { "$_ = $($chGot[$_])" })
$chFn = "${function:Get-ChatOverlayRustArgs}"
$chArgs = Get-ChatOverlayRustArgs 'console'
Check 'Windows always starts the Rust host: the version''s exe given --host and the data folder, and --open console, hidden - whatever host or panel config.json says, CHATQ_RUST_HOST, a hand-over, a fuse file left behind, -Wpf or a -UiExe say; the old headless host''s name is a shim for the same start' (
    -not $chOff -and $chFn.Contains('''--host "'' + ([string]$script:ChatqData).TrimEnd(''\'') + ''"''') -and $chFn.Contains('" --open $Open"') -and
    $chArgs -eq ('--host "' + ([string]$script:ChatqData).TrimEnd('\') + '" --open console') -and (Get-ChatOverlayRustArgs) -notlike '*--open*' -and
    "${function:Start-ChatOverlayRustExe}".Contains('-WindowStyle Hidden')) "$($chOff -join '; ')"
# the old WPF host's name (a copy older than 0.12.0 restarting onto this code, with
# CHATQ_ALLPARTS set): Start-ChatOverlayHost starts the Rust host, throwing what a
# start that starts nothing said
$ohKeep = @{ Win = $script:ChatqIsWindows; Spawn = $script:ChatOverlaySpawn }
try {
    $script:ChatqIsWindows = $true
    $script:OhGot = @()
    $script:ChatOverlaySpawn = { param($Open, $UiExe, $Kind) $script:OhGot += @("$Kind|$Open"); $true }
    $ohOk = try { Start-ChatOverlayHost -Open console; 'returned' } catch { "threw $($_.Exception.Message)" }
    $ohOpen = @($script:OhGot)
    $script:ChatOverlaySpawn = { Write-Host '  cannot start the overlay: no way'; $false }
    $ohBad = try { Start-ChatOverlayHost; 'returned' } catch { $_.Exception.Message }
    $script:ChatOverlaySpawn = { $false }
    $ohBare = try { Start-ChatOverlayHost; 'returned' } catch { $_.Exception.Message }
}
finally { $script:ChatqIsWindows = $ohKeep.Win; $script:ChatOverlaySpawn = $ohKeep.Spawn }
Check 'Start-ChatOverlayHost, the old WPF host''s name, starts the Rust host and returns; where nothing started it throws what was said, or that the Rust host did not start' (
    $ohOk -eq 'returned' -and ($ohOpen -join ',') -eq 'rust|console' -and $ohBad -eq 'cannot start the overlay: no way' -and $ohBare -eq 'the Rust host did not start') "$ohOk / $($ohOpen -join ',') / $ohBad / $ohBare"
# no exe for this version (a zip install; a checkout not rebuilt since a bump): nothing
# is started - one line a version in overlay.log with what to do, said at the shell
# too, $false, and the auto start says off, not failed. Real launch, a root of the
# test's own with nothing staged. config.json asks for PowerShell's host here, and
# that is said too, once a version (host-ps-said.json).
$neKeep = @{ Root = $script:ChatRoot; Win = $script:ChatqIsWindows; Spawn = $script:ChatOverlaySpawn; Cfg = Read-TestFile $script:ChatqConfigPath; Env = $env:CHATQ_RUST_HOST
    Miss = Read-TestFile (Get-ChatqNativeFile 'panel-missing.json'); Said = Read-TestFile (Get-ChatqNativeFile 'host-ps-said.json'); Starts = Read-TestFile (Get-ChatqNativeFile 'host-starts.json') }
$neRoot = Join-Path $script:ChatqData 'noexe-root'
try {
    New-Item -ItemType Directory -Force -Path $neRoot | Out-Null
    $script:ChatRoot = $neRoot
    $script:ChatqIsWindows = $true
    $script:ChatOverlaySpawn = $null
    $env:CHATQ_RUST_HOST = $null
    Set-ChatOverlayConfig @{ host = 'ps'; autoStart = $true }
    Clear-ChatOverlayClosed
    Remove-Item -LiteralPath (Get-ChatqNativeFile 'panel-missing.json'), (Get-ChatqNativeFile 'host-ps-said.json') -Force -EA SilentlyContinue
    $neVer = Get-ChatOverlayPanelVersion
    $neN0 = (& $ovLogLike "*no overlay for $neVer - $neRoot*").Count
    $neP0 = (& $ovLogLike '*overlay.host ps is ignored on Windows*').Count
    $neF0 = (& $ovLogLike '*auto-start failed*').Count
    $ne1 = @(Start-ChatOverlayProcess *>&1)
    $neNoExe1 = $script:ChatOverlayNoExe
    $ne2 = @(Start-ChatOverlayProcess -Wpf -UiExe 'C:\old\chatq-overlay.exe' *>&1)
    $neN1 = (& $ovLogLike "*no overlay for $neVer - $neRoot*").Count
    $neP1 = (& $ovLogLike '*overlay.host ps is ignored on Windows*').Count
    $neAuto = @(Start-ChatOverlayAuto *>&1 | ForEach-Object { "$_" })
    $neF1 = (& $ovLogLike '*auto-start failed*').Count
    # another version's: said again; stage.ps1's command where there is a checkout
    [System.IO.File]::WriteAllText((Get-ChatqNativeFile 'panel-missing.json'), '{"version":"0.0.1"}')
    New-Item -ItemType Directory -Force -Path (Join-Path $neRoot 'bin\0.0.1\x86_64-pc-windows-msvc') | Out-Null
    [System.IO.File]::WriteAllBytes((Join-Path $neRoot 'bin\0.0.1\x86_64-pc-windows-msvc\chatq-overlay.exe'), [byte[]]@())
    New-Item -ItemType Directory -Force -Path (Join-Path $neRoot 'native\overlay') | Out-Null
    [System.IO.File]::WriteAllText((Join-Path $neRoot 'native\overlay\Cargo.toml'), '')
    $neRepo = Get-ChatOverlayPanelMissing $neVer
    Save-ChatqJson (Get-ChatqNativeFile 'host-starts.json') ([ordered]@{ starts = @() })
    $neByName = @(cyberdeck *>&1 | ForEach-Object { "$_" })
    $neStartsGone = -not [System.IO.File]::Exists((Get-ChatqNativeFile 'host-starts.json'))
    $neN2 = (& $ovLogLike "*no overlay for $neVer - $neRoot*").Count
    # a root with nothing at all: the zip install's
    Remove-Item -LiteralPath (Join-Path $neRoot 'bin'), (Join-Path $neRoot 'native') -Recurse -Force
    $neZip = Get-ChatOverlayPanelMissing $neVer
}
finally {
    $script:ChatRoot = $neKeep.Root
    $script:ChatqIsWindows = $neKeep.Win
    $script:ChatOverlaySpawn = $neKeep.Spawn
    $env:CHATQ_RUST_HOST = $neKeep.Env
    Restore-TestFile $script:ChatqConfigPath $neKeep.Cfg
    Restore-TestFile (Get-ChatqNativeFile 'panel-missing.json') $neKeep.Miss
    Restore-TestFile (Get-ChatqNativeFile 'host-ps-said.json') $neKeep.Said
    Restore-TestFile (Get-ChatqNativeFile 'host-starts.json') $neKeep.Starts
    Remove-Item -LiteralPath $neRoot -Recurse -Force -EA SilentlyContinue
}
$neSaid = @($ne1 | Where-Object { $_ -is [System.Management.Automation.InformationRecord] } | ForEach-Object { ([string]$_.MessageData).Trim() })
Check 'no exe for this version: nothing started, $false, said at the shell with what to do and in overlay.log once a version; -Wpf and -UiExe change nothing; the auto start says off and logs no failure' (
    $ne1[-1] -eq $false -and $ne2[-1] -eq $false -and $neNoExe1 -and ($neSaid -join '|') -like "cannot start the overlay: no chatq-overlay.exe for $neVer - install the VS Code extension, or put chatq-overlay.exe at $neRoot\bin\$neVer\x86_64-pc-windows-msvc\chatq-overlay.exe" -and
    $neN1 - $neN0 -eq 1 -and ($neAuto -join '|') -eq 'off' -and $neF1 -eq $neF0) "$($ne1 -join '|') / $($neSaid -join '|') / $neN0 $neN1 / $($neAuto -join '|') $neF0 $neF1"
Check 'no exe, config.json asking for PowerShell''s host: one line a version in overlay.log saying it is ignored on Windows' (
    $neP1 - $neP0 -eq 1) "$neP0 $neP1"
Check 'no exe, asked for by name: said in yellow at the shell, another version''s line in overlay.log; the checkout''s stage.ps1 command or the zip install''s own fix; the Rust host''s count of unclean starts forgotten first' (
    ($neByName -join '|') -like "*cannot start the overlay: no chatq-overlay.exe for $neVer - build and stage it from $neRoot`: powershell -File native\stage.ps1*" -and $neStartsGone -and $neN2 - $neN1 -eq 1 -and
    $neRepo.Fix -eq "build and stage it from $neRoot`: powershell -File native\stage.ps1" -and $neRepo.Log -like "no overlay for $neVer - $neRoot\bin\$neVer\x86_64-pc-windows-msvc\chatq-overlay.exe is not there and bin has 0.0.1 - build and stage it from *" -and
    $neZip.Fix -like "install the VS Code extension, or put chatq-overlay.exe at $neRoot\bin\$neVer\*" -and $neZip.Log -notlike '*bin has*' -and $neZip.Log -notmatch 'WPF') "$($neByName -join '|') / $neStartsGone / $($neRepo.Log) / $($neZip.Fix)"
# what config.json and the shell say of PowerShell's host or the WPF panel is
# ignored on Windows, said once a version (Write-ChatOverlayPsHostNote): the
# raw words, so a default says nothing; not on another system
$pnKeep = @{ Win = $script:ChatqIsWindows; Env = $env:CHATQ_RUST_HOST; Cfg = Read-TestFile $script:ChatqConfigPath; Said = Read-TestFile (Get-ChatqNativeFile 'host-ps-said.json') }
try {
    $script:ChatqIsWindows = $true
    $env:CHATQ_RUST_HOST = $null
    $saidFile = Get-ChatqNativeFile 'host-ps-said.json'
    $pnCount = { (& $ovLogLike '*is ignored on Windows since 0.12.0*').Count }
    Remove-Item -LiteralPath $saidFile -Force -EA SilentlyContinue
    Set-ChatOverlayConfig @{ host = 'rust'; panel = 'native' }
    $pnA = & $pnCount
    Write-ChatOverlayPsHostNote
    $pnDefault = (& $pnCount) - $pnA
    $pnNoFile = -not [System.IO.File]::Exists($saidFile)
    Set-ChatOverlayConfig @{ host = 'shadow'; panel = 'ps' }
    $pnB = & $pnCount
    Write-ChatOverlayPsHostNote
    Write-ChatOverlayPsHostNote
    $pnShadow = (& $pnCount) - $pnB
    $pnShadowLine = @(& $ovLogLike '*overlay.host shadow, overlay.panel ps is ignored on Windows since 0.12.0*').Count
    Save-ChatqJson $saidFile ([ordered]@{ version = '0.0.1'; at = 0 })
    $pnC = & $pnCount
    Write-ChatOverlayPsHostNote
    $pnNext = (& $pnCount) - $pnC
    Remove-Item -LiteralPath $saidFile -Force -EA SilentlyContinue
    Set-ChatOverlayConfig @{ host = 'rust'; panel = 'native' }
    $env:CHATQ_RUST_HOST = '0'
    $pnD = & $pnCount
    Write-ChatOverlayPsHostNote
    $pnEnv = (& $pnCount) - $pnD
    $pnEnvLine = @(& $ovLogLike '*CHATQ_RUST_HOST=0 is ignored on Windows since 0.12.0*').Count
    Remove-Item -LiteralPath $saidFile -Force -EA SilentlyContinue
    $script:ChatqIsWindows = $false
    $pnE = & $pnCount
    Write-ChatOverlayPsHostNote
    $pnMac = (& $pnCount) - $pnE
}
finally {
    $script:ChatqIsWindows = $pnKeep.Win
    $env:CHATQ_RUST_HOST = $pnKeep.Env
    Restore-TestFile $script:ChatqConfigPath $pnKeep.Cfg
    Restore-TestFile (Get-ChatqNativeFile 'host-ps-said.json') $pnKeep.Said
}
Check 'overlay.host ps or shadow, overlay.panel ps and CHATQ_RUST_HOST=0 are ignored on Windows and said once a version in overlay.log, by name; the defaults say nothing, nor does another system' (
    $pnDefault -eq 0 -and $pnNoFile -and $pnShadow -eq 1 -and $pnShadowLine -ge 1 -and $pnNext -eq 1 -and $pnEnv -eq 1 -and $pnEnvLine -ge 1 -and $pnMac -eq 0) "$pnDefault $pnNoFile $pnShadow $pnShadowLine $pnNext $pnEnv $pnEnvLine $pnMac"

# The Rust host's start watched (Wait-ChatOverlayRustStart,
# Watch-ChatOverlayRustStart): the lock held, or an exit 0, is a start; an
# exit before the lock, an exe that would not start, or no lock in time is
# not - a line in overlay.log, and nothing else: no fuse, no hand-over, no
# other host started, -Fallback or not.
$rwKeep = @{ Root = $script:ChatRoot; Env = $env:CHATQ_RUST_HOST; Hand = $env:CHATQ_RUST_HOST_HANDOVER; Win = $script:ChatqIsWindows; Spawn = $script:ChatOverlaySpawn
    Ms = $script:ChatOverlayRustWatchMs; RSeam = $script:ChatOverlayRustSpawnSeam; Cfg = Read-TestFile $script:ChatqConfigPath
    PFuse = Read-TestFile (Get-ChatqNativeFile 'panel-fuse.json'); HFuse = Read-TestFile (Get-ChatqNativeFile 'host-fuse.json'); Starts = Read-TestFile (Get-ChatqNativeFile 'host-starts.json') }
$rwRoot = Join-Path $script:ChatqData 'watch-root'
$rwGot = [ordered]@{}
try {
    $script:ChatRoot = $rwRoot
    $rwExe = [System.IO.Path]::Combine($rwRoot, 'bin', (Get-ChatOverlayPanelVersion), 'x86_64-pc-windows-msvc', 'chatq-overlay.exe')
    New-Item -ItemType Directory -Force -Path ([System.IO.Path]::GetDirectoryName($rwExe)) | Out-Null
    [System.IO.File]::WriteAllBytes($rwExe, [byte[]]@())
    $script:ChatqIsWindows = $true
    $script:ChatOverlayRustWatchMs = 300
    $env:CHATQ_RUST_HOST = $null
    $env:CHATQ_RUST_HOST_HANDOVER = $null
    Remove-Item -LiteralPath (Get-ChatqNativeFile 'panel-fuse.json'), (Get-ChatqNativeFile 'host-fuse.json') -Force -EA SilentlyContinue
    Set-ChatOverlayConfig @{ host = 'rust'; panel = 'native' }
    $rwProc = { param($Exited, $Code, $ProcId = 1) [pscustomobject]@{ HasExited = $Exited; ExitCode = $Code; Id = $ProcId } }
    # a start that is good
    $rwLock = [System.IO.File]::Open($script:ChatOverlayLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
    try { $rwGot.held = Wait-ChatOverlayRustStart (& $rwProc $false $null) } finally { $rwLock.Dispose() }
    $rwGot.exit0 = Wait-ChatOverlayRustStart (& $rwProc $true 0)
    # starts that are not
    $rwGot.exit3 = Wait-ChatOverlayRustStart (& $rwProc $true 3)
    $rwGot.string = Wait-ChatOverlayRustStart 'Access is denied'
    $rwT = Get-Date
    $rwGot.late = Wait-ChatOverlayRustStart (& $rwProc $false $null)
    $rwLateMs = ((Get-Date) - $rwT).TotalMilliseconds
    if ($rwKeep.Win) {
        # a real process: the handle taken, as Start-ChatOverlayRustExe takes it
        $rwP3 = Start-Process -FilePath 'cmd.exe' -ArgumentList '/c exit 3' -WindowStyle Hidden -PassThru
        $null = $rwP3.Handle
        $rwGot.real3 = Wait-ChatOverlayRustStart $rwP3 -Ms 10000
        $rwP0 = Start-Process -FilePath 'cmd.exe' -ArgumentList '/c exit 0' -WindowStyle Hidden -PassThru
        $null = $rwP0.Handle
        $rwGot.real0 = Wait-ChatOverlayRustStart $rwP0 -Ms 10000
    }
    # the watch: a good start says nothing; a bad one only a line in overlay.log,
    # with -Fallback or without (what a copy older than 0.12.0 sends)
    $script:ChatOverlaySpawn = { param($Open, $UiExe, $Kind) $script:RwSpawn += @("$Kind|$Open") ; $true }
    $script:RwSpawn = @()
    $rwL0 = (& $ovLogLike '*the Rust host did not start (*').Count
    $rwGot.watchGood = Watch-ChatOverlayRustStart (& $rwProc $true 0) -UiExe $rwExe -Open '' -Fallback
    $rwQuiet = (& $ovLogLike '*the Rust host did not start (*').Count -eq $rwL0 -and $script:RwSpawn.Count -eq 0
    $rwGot.watchBad = Watch-ChatOverlayRustStart (& $rwProc $true 3) -UiExe $rwExe -Open 'console' -Fallback
    $rwBadLog = @(& $ovLogLike '*the Rust host did not start (it exited (3) before it took the lock) - cyberdeck tries again')
    $rwGot.watchNoFb = Watch-ChatOverlayRustStart 'boom' -UiExe $rwExe -Open ''
    $rwNoFbLog = @(& $ovLogLike '*the Rust host did not start (it would not start: boom) - cyberdeck tries again')
    $rwNothing = $script:RwSpawn.Count -eq 0 -and -not [System.IO.File]::Exists((Get-ChatqNativeFile 'host-fuse.json')) -and -not [System.IO.File]::Exists((Get-ChatqNativeFile 'panel-fuse.json')) -and -not $env:CHATQ_RUST_HOST_HANDOVER
    # the exe's own start: through the seam, and a start that throws is a message
    $script:ChatOverlayRustSpawnSeam = { param($Exe, $Open) "seam $Exe|$Open" }
    $rwSeam = Start-ChatOverlayRustExe 'X.exe' 'console'
    $script:ChatOverlayRustSpawnSeam = $null
    $rwThrows = Start-ChatOverlayRustExe (Join-Path $rwRoot 'no-such.exe') ''
}
finally {
    $script:ChatRoot = $rwKeep.Root
    $env:CHATQ_RUST_HOST = $rwKeep.Env
    $env:CHATQ_RUST_HOST_HANDOVER = $rwKeep.Hand
    $script:ChatqIsWindows = $rwKeep.Win
    $script:ChatOverlaySpawn = $rwKeep.Spawn
    $script:ChatOverlayRustWatchMs = $rwKeep.Ms
    $script:ChatOverlayRustSpawnSeam = $rwKeep.RSeam
    Restore-TestFile $script:ChatqConfigPath $rwKeep.Cfg
    Restore-TestFile (Get-ChatqNativeFile 'panel-fuse.json') $rwKeep.PFuse
    Restore-TestFile (Get-ChatqNativeFile 'host-fuse.json') $rwKeep.HFuse
    Restore-TestFile (Get-ChatqNativeFile 'host-starts.json') $rwKeep.Starts
    Remove-Item -LiteralPath $rwRoot -Recurse -Force -EA SilentlyContinue
}
Check 'a Rust start is watched: the lock held, or an exit 0, is a start; an exit before the lock, an exe that would not start, or no lock in time is not' (
    $rwGot.held -eq '' -and $rwGot.exit0 -eq '' -and $rwGot.exit3 -eq 'it exited (3) before it took the lock' -and $rwGot.string -eq 'it would not start: Access is denied' -and
    $rwGot.late -eq 'it took no lock in 0.3 s' -and $rwLateMs -ge 250 -and $rwLateMs -lt 5000 -and
    (-not $rwKeep.Win -or ($rwGot.real3 -eq 'it exited (3) before it took the lock' -and $rwGot.real0 -eq '')) -and
    $rwSeam -eq 'seam X.exe|console' -and $rwThrows -is [string] -and $rwThrows) "$($rwGot | ConvertTo-Json -Compress) $rwLateMs / $rwSeam / $rwThrows"
Check 'a failed Rust start is a line in overlay.log with its why and nothing else - no fuse file, no hand-over, no other host started, with -Fallback or without; a good one says nothing' (
    $rwGot.watchGood -eq $true -and $rwQuiet -and $rwGot.watchBad -eq $false -and $rwBadLog.Count -ge 1 -and $rwGot.watchNoFb -eq $false -and $rwNoFbLog.Count -ge 1 -and $rwNothing) "$($rwGot | ConvertTo-Json -Compress) $rwQuiet $($rwBadLog.Count) $($rwNoFbLog.Count) $rwNothing"
# The exe's own launcher (Start-ChatOverlayLauncher): 0, 4, 5 and one still
# running are its to have; any other code, or an exe that will not start, is a
# start the old way. .cmd files stand for the exe, each writing down the words
# and the CHATQ_OVERLAY it got.
if ($script:ChatqIsWindows) {
    $lnKeep = @{ Ms = $script:ChatOverlayLauncherMs; Overlay = $env:CHATQ_OVERLAY }
    $lnDir = Join-Path $sb 'ov-launcher'
    [void][IO.Directory]::CreateDirectory($lnDir)
    $lnGot = [ordered]@{}
    $lnSaid = ''
    try {
        Remove-Item env:CHATQ_OVERLAY -EA SilentlyContinue
        foreach ($c in 0, 4, 5, 1, 64, 101) {
            $lnCmd = Join-Path $lnDir "exit$c.cmd"
            [IO.File]::WriteAllText($lnCmd, "@echo %* [%CHATQ_OVERLAY%]>`"%~dp0said$c.txt`"`r`n@exit $c`r`n")
            $script:ChatOverlayLauncherMs = 30000
            $lnGot["c$c"] = Start-ChatOverlayLauncher $lnCmd 'console'
        }
        $lnSaid = [string](Get-Content -LiteralPath (Join-Path $lnDir 'said0.txt') -Raw -EA SilentlyContinue)
        $lnSlow = Join-Path $lnDir 'slow.cmd'
        [IO.File]::WriteAllText($lnSlow, "@ping -n 6 127.0.0.1 >nul`r`n@exit 101`r`n")
        $script:ChatOverlayLauncherMs = $lnKeep.Ms
        $lnT = [Diagnostics.Stopwatch]::StartNew()
        $lnGot.slow = Start-ChatOverlayLauncher $lnSlow ''
        $lnMs = $lnT.ElapsedMilliseconds
        $lnEmpty = Join-Path $lnDir 'empty.exe'
        [IO.File]::WriteAllBytes($lnEmpty, [byte[]]@())
        $lnGot.empty = Start-ChatOverlayLauncher $lnEmpty ''
        $lnGot.none = Start-ChatOverlayLauncher (Join-Path $lnDir 'no-such.exe') ''
    }
    finally {
        $script:ChatOverlayLauncherMs = $lnKeep.Ms
        $env:CHATQ_OVERLAY = $lnKeep.Overlay
        Remove-Item -LiteralPath $lnDir -Recurse -Force -EA SilentlyContinue
    }
    Check 'the exe''s launcher has a start it ends with 0, 4 or 5, or still watches after a second; any other code, or an exe that will not start, is left to the old way' (
        $lnGot.c0 -eq $true -and $lnGot.c4 -eq $true -and $lnGot.c5 -eq $true -and $lnGot.c1 -eq $false -and $lnGot.c64 -eq $false -and $lnGot.c101 -eq $false -and
        $lnGot.slow -eq $true -and $lnMs -ge 900 -and $lnMs -lt 4500 -and $lnGot.empty -eq $false -and $lnGot.none -eq $false) "$($lnGot | ConvertTo-Json -Compress) $lnMs"
    Check 'the launcher is given --launch, the data folder and --open console, and a start sets no CHATQ_OVERLAY' (
        $lnSaid -like '--launch "*" --open console `[`]*') "'$lnSaid'"

    # which way Start-ChatOverlayProcess goes, the same answer and words either
    # way: a stand-in Start-Process for the hidden PowerShell's
    $lrKeep = @{ Root = $script:ChatRoot; Spawn = $script:ChatOverlaySpawn; Seam = $script:ChatOverlayLauncherSeam; Engine = $env:CHATQ_ENGINE_LAUNCH; Cfg = Read-TestFile $script:ChatqConfigPath }
    $lrRoot = Join-Path $script:ChatqData 'launcher-root'
    $lrGot = [ordered]@{}
    try {
        $script:ChatRoot = $lrRoot
        $lrExe = [System.IO.Path]::Combine($lrRoot, 'bin', (Get-ChatOverlayPanelVersion), 'x86_64-pc-windows-msvc', 'chatq-overlay.exe')
        [void][IO.Directory]::CreateDirectory([System.IO.Path]::GetDirectoryName($lrExe))
        [IO.File]::WriteAllBytes($lrExe, [byte[]]@())
        $script:ChatOverlaySpawn = $null
        function Start-Process { param($FilePath, $ArgumentList, $WindowStyle, $WorkingDirectory) $script:LrPs += @([IO.Path]::GetFileName($FilePath)); if ($script:LrThrow) { throw 'no room' } }
        $lrRun = {
            param([string]$Name, [bool]$Takes, [string]$Engine = '', [bool]$Throw = $false)
            $env:CHATQ_ENGINE_LAUNCH = $Engine
            $script:LrAsked = 0; $script:LrPs = @(); $script:LrThrow = $Throw; $script:LrTakes = $Takes
            $script:ChatOverlayLauncherSeam = { param($Exe, $Open) $script:LrAsked++; $script:LrTakes }
            $out = @(Start-ChatOverlayProcess -Open console *>&1)
            $lrGot[$Name] = "$($script:LrAsked)|$($script:LrPs -join ',')|$(($out | ForEach-Object { "$_".Trim() }) -join '/')"
        }
        & $lrRun 'exe' $true
        & $lrRun 'back' $false
        & $lrRun 'ps' $true ' PS '
        & $lrRun 'broke' $false '' $true
        & $lrRun 'brokePs' $true 'ps' $true
    }
    finally {
        Remove-Item function:Start-Process -EA SilentlyContinue
        $script:ChatRoot = $lrKeep.Root
        $script:ChatOverlaySpawn = $lrKeep.Spawn
        $script:ChatOverlayLauncherSeam = $lrKeep.Seam
        $env:CHATQ_ENGINE_LAUNCH = $lrKeep.Engine
        Restore-TestFile $script:ChatqConfigPath $lrKeep.Cfg
        Remove-Item -LiteralPath $lrRoot -Recurse -Force -EA SilentlyContinue
    }
    Check 'a start goes through the exe''s launcher, else the hidden PowerShell''s - which CHATQ_ENGINE_LAUNCH=ps keeps to - with the same answer and the same words' (
        $lrGot.exe -eq '1||True' -and $lrGot.back -eq '1|powershell.exe|True' -and $lrGot.ps -eq '0|powershell.exe|True' -and
        $lrGot.broke -eq '1|powershell.exe|cannot start the overlay: no room/False' -and $lrGot.brokePs -eq '0|powershell.exe|cannot start the overlay: no room/False') "$($lrGot | ConvertTo-Json -Compress)"
}
# A Mac's opt-in (overlay.host rust): PowerShell's host unless asked for, and
# the fallback where the exe is missing, not runnable or will not start.
# Windows' files have no exec bit, so a stand-in answers for it here
$mcKeep = @{ Root = $script:ChatRoot; Win = $script:ChatqIsWindows; Mac = $script:ChatIsMac; Spawn = $script:ChatOverlaySpawn; Seam = $script:ChatOverlayLauncherSeam
    Engine = $env:CHATQ_ENGINE_LAUNCH; Cfg = Read-TestFile $script:ChatqConfigPath; Miss = Read-TestFile (Get-ChatqNativeFile 'panel-missing.json')
    Pid = Read-TestFile $script:ChatOverlayPidPath; Run = ${function:Test-ChatqNativeRunnable}; Says = ${function:Get-ChatOverlayExeVersion} }
$mcRoot = Join-Path $script:ChatqData 'mac-root'
$mcGot = [ordered]@{}
try {
    $script:ChatRoot = $mcRoot
    $script:ChatqIsWindows = $false
    $script:ChatIsMac = $true
    $env:CHATQ_ENGINE_LAUNCH = $null
    function Test-ChatqNativeRunnable { param([string]$Path) return ($script:McBit -and [System.IO.File]::Exists($Path)) }
    $script:McBit = $true
    $mcVer = Get-ChatOverlayPanelVersion
    # what the empty stand-in would say to --version
    function Get-ChatOverlayExeVersion { param([string]$Path) return $script:McSays }
    $script:McSays = $mcVer
    $mcExe = [System.IO.Path]::Combine($mcRoot, 'bin', $mcVer, 'universal-apple-darwin/chatq-overlay')
    [void][IO.Directory]::CreateDirectory([System.IO.Path]::GetDirectoryName($mcExe))
    [IO.File]::WriteAllBytes($mcExe, [byte[]]@())
    $mcCfg = { param([string]$Text) [System.IO.File]::WriteAllText($script:ChatqConfigPath, $Text, $utf8) }
    $script:ChatOverlaySpawn = { param($Open, $UiExe, $Kind) $script:McKind = "$Kind|$UiExe"; $true }
    $mcPick = {
        param([string]$Name, [string]$Text, [string]$Engine = '')
        & $mcCfg $Text
        $env:CHATQ_ENGINE_LAUNCH = $Engine
        [void](Start-ChatOverlayProcess)
        $mcGot[$Name] = $script:McKind
    }
    & $mcPick 'no host' '{}'
    & $mcPick 'ps' '{"overlay":{"host":"ps"}}'
    & $mcPick 'shadow' '{"overlay":{"host":"shadow"}}'
    & $mcPick 'unreadable' '{'
    & $mcPick 'rust' '{"overlay":{"host":"RUST"}}'
    & $mcPick 'engine ps' '{"overlay":{"host":"rust"}}' ' PS '
    # the real launch: the exe's launcher and nohup's stand-ins
    $script:ChatOverlaySpawn = $null
    $env:CHATQ_ENGINE_LAUNCH = $null
    & $mcCfg '{"overlay":{"host":"rust"}}'
    Remove-Item -LiteralPath (Get-ChatqNativeFile 'panel-missing.json') -Force -EA SilentlyContinue
    function Start-Process { param($FilePath, $ArgumentList, $WorkingDirectory, $RedirectStandardOutput, $RedirectStandardError) $script:McPs += @([IO.Path]::GetFileName($FilePath)) }
    $mcRun = {
        param([string]$Name, [bool]$Takes)
        $script:McAsked = 0; $script:McPs = @(); $script:McTakes = $Takes
        $script:ChatOverlayLauncherSeam = { param($Exe, $Open) $script:McAsked++; $script:McTakes }
        $out = @(Start-ChatOverlayProcess *>&1)
        $mcGot[$Name] = "$($script:McAsked)|$($script:McPs -join ',')|$(($out | ForEach-Object { "$_".Trim() }) -join '/')"
    }
    $mcBack = "*the Rust host would not start - PowerShell's overlay is started instead*"
    & $mcRun 'takes' $true
    $mcBack0 = (& $ovLogLike $mcBack).Count
    & $mcRun 'back' $false
    $mcBack1 = (& $ovLogLike $mcBack).Count
    $script:McBit = $false
    $mcNoBit = Get-ChatOverlayPanelMissing $mcVer
    & $mcRun 'no bit' $true
    $script:McBit = $true
    # an exe of another version in this one's folder would restart without end
    $script:McSays = '0.0.1'
    & $mcRun 'other version' $true
    $mcOther = Get-ChatOverlayPanelMissing $mcVer
    $script:McSays = $mcVer
    Remove-Item -LiteralPath $mcExe -Force
    Remove-Item -LiteralPath (Get-ChatqNativeFile 'panel-missing.json') -Force -EA SilentlyContinue
    $mcMissing = "*no overlay for $mcVer - *universal-apple-darwin* - PowerShell's overlay is started instead*"
    $mcN0 = (& $ovLogLike $mcMissing).Count
    & $mcRun 'no exe' $true
    & $mcRun 'no exe again' $true
    $mcN1 = (& $ovLogLike $mcMissing).Count
    $mcNoExeFlag = $script:ChatOverlayNoExe
    # a second reason under one version is logged too, once
    [IO.File]::WriteAllBytes($mcExe, [byte[]]@())
    $script:McBit = $false
    $mcNotExec = "*no overlay for $mcVer - *is not executable*"
    $mcB0 = (& $ovLogLike $mcNotExec).Count
    & $mcRun 'then no bit' $true
    & $mcRun 'then no bit again' $true
    $mcB1 = (& $ovLogLike $mcNotExec).Count
    $script:McBit = $true
    Remove-Item -LiteralPath $mcExe -Force
    $mcZip = Get-ChatOverlayPanelMissing $mcVer
    [void][IO.Directory]::CreateDirectory((Join-Path $mcRoot 'native\overlay'))
    [IO.File]::WriteAllText((Join-Path $mcRoot 'native\overlay\Cargo.toml'), '')
    $mcRepo = Get-ChatOverlayPanelMissing $mcVer
    # the launcher itself: no window to hide off Windows, streams of its own
    $script:ChatOverlayLauncherSeam = $null
    function Start-Process {
        param($FilePath, $ArgumentList, $WindowStyle, $WorkingDirectory, $RedirectStandardOutput, $RedirectStandardError, [switch]$PassThru)
        $script:McArgs = "$ArgumentList|$WindowStyle|$([IO.Path]::GetFileName([string]$RedirectStandardOutput))|$([IO.Path]::GetFileName([string]$RedirectStandardError))"
        throw 'stop here'
    }
    $mcLaunched = Start-ChatOverlayLauncher $mcExe ''
    Remove-Item function:Start-Process
    # the closing words follow the process that holds the overlay
    [IO.File]::WriteAllText($mcExe, '')
    [IO.File]::WriteAllText($script:ChatOverlayPidPath, "$PID")
    $mcWordsPs = Test-ChatOverlayRustPanel
    function Get-Process { param($Id, $ErrorAction) [pscustomobject]@{ ProcessName = 'chatq-overlay' } }
    $mcWordsRust = Test-ChatOverlayRustPanel
    Remove-Item function:Get-Process
    Remove-Item -LiteralPath $script:ChatOverlayPidPath -Force
    $mcWordsNone = Test-ChatOverlayRustPanel
    $script:ChatIsMac = $false
    $mcNeither = Start-ChatOverlayProcess
    $mcNeitherExe = Get-ChatOverlayPanelExe
}
finally {
    Remove-Item function:Start-Process, function:Get-Process -EA SilentlyContinue
    ${function:Test-ChatqNativeRunnable} = $mcKeep.Run
    if ($mcKeep.Says) { ${function:Get-ChatOverlayExeVersion} = $mcKeep.Says }
    $script:ChatRoot = $mcKeep.Root
    $script:ChatqIsWindows = $mcKeep.Win
    $script:ChatIsMac = $mcKeep.Mac
    $script:ChatOverlaySpawn = $mcKeep.Spawn
    $script:ChatOverlayLauncherSeam = $mcKeep.Seam
    $env:CHATQ_ENGINE_LAUNCH = $mcKeep.Engine
    Restore-TestFile $script:ChatqConfigPath $mcKeep.Cfg
    Restore-TestFile (Get-ChatqNativeFile 'panel-missing.json') $mcKeep.Miss
    Restore-TestFile $script:ChatOverlayPidPath $mcKeep.Pid
    Remove-Item -LiteralPath $mcRoot -Recurse -Force -EA SilentlyContinue
}
Check 'a Mac starts PowerShell''s host unless overlay.host is rust, CHATQ_ENGINE_LAUNCH is not ps and the exe is there' (
    $mcGot['no host'] -eq 'ps|' -and $mcGot['ps'] -eq 'ps|' -and $mcGot['shadow'] -eq 'ps|' -and $mcGot['unreadable'] -eq 'ps|' -and
    $mcGot['rust'] -eq "rust|$mcExe" -and $mcGot['engine ps'] -eq 'ps|') "$($mcGot | ConvertTo-Json -Compress)"
Check 'a Mac that asked: the exe''s launcher takes it with no nohup; one that says no has PowerShell''s host started, with a line' (
    $mcGot['takes'] -eq '1||True' -and $mcGot['back'] -eq '1|nohup|True' -and $mcBack1 - $mcBack0 -eq 1) "$($mcGot['takes']) / $($mcGot['back']) / $mcBack0 $mcBack1"
Check 'a Mac that asked, with no exe or one without its exec bit: PowerShell''s host, said at the shell each time and in overlay.log once a version' (
    $mcGot['no exe'] -like "0|nohup|no chatq-overlay for $mcVer - put chatq-overlay at *, chmod 755; starting PowerShell's overlay/True" -and $mcGot['no exe again'] -eq $mcGot['no exe'] -and
    $mcGot['no bit'] -like "0|nohup|no chatq-overlay for $mcVer - * is not executable - chmod 755 *; starting PowerShell's overlay/True" -and
    $mcN1 - $mcN0 -eq 1 -and -not $mcNoExeFlag -and $mcNoBit.Log -like "no overlay for $mcVer - * is not executable - chmod 755 *" -and
    $mcZip.Fix -like 'put chatq-overlay at *universal-apple-darwin*, chmod 755' -and $mcRepo.Fix -eq "build and stage it from $mcRoot`: sh native/stage-mac.sh") "$($mcGot['no exe']) / $($mcGot['no bit']) / $mcN0 $mcN1 / $($mcZip.Fix) / $($mcRepo.Fix)"
Check 'a Mac that asked, with an exe of another version in this one''s folder: PowerShell''s host, and the line says which it is' (
    $mcGot['other version'] -like "0|nohup|no chatq-overlay for $mcVer - *; starting PowerShell's overlay/True" -and
    $mcOther.Log -like "no overlay for $mcVer - * is not $mcVer's (it says 0.0.1) - *") "$($mcGot['other version']) / $($mcOther.Log)"
Check 'a Mac''s second reason under one version is one more line in overlay.log, and no more' ($mcB1 - $mcB0 -eq 1) "$mcB0 $mcB1"
if ($script:ChatqIsWindows) {
    # the reader itself, over stand-ins Windows can run
    $mvExe = Join-Path $script:ChatqData 'says.cmd'
    [System.IO.File]::WriteAllText($mvExe, "@echo chatq-overlay 1.2.3`r`n")
    $mvSays = Get-ChatOverlayExeVersion $mvExe
    [System.IO.File]::WriteAllText($mvExe, "@exit /b 0`r`n")
    $mvNone = Get-ChatOverlayExeVersion $mvExe
    Remove-Item -LiteralPath $mvExe -Force
    Check 'the version an exe says is read from --version; one that says none, or will not start, gives none' (
        $mvSays -eq '1.2.3' -and $mvNone -eq '' -and (Get-ChatOverlayExeVersion $mvExe) -eq '') "'$mvSays' '$mvNone'"
}
Check 'a Mac''s launcher is given --launch, no window style, and files of its own for its output' (
    $mcLaunched -eq $false -and $script:McArgs -like '--launch "*"||overlay-launch.out|overlay-launch.err') "'$($script:McArgs)'"
Check 'cyberdeck''s closing words follow the process that runs: PowerShell''s after a fallback, the Rust panel''s where chatq-overlay holds overlay.pid' (
    $mcWordsPs -eq $false -and $mcWordsRust -eq $true -and $mcWordsNone -eq $true -and "${function:cyberdeck}".Contains('if (Test-ChatOverlayRustPanel)')) "$mcWordsPs $mcWordsRust $mcWordsNone"
Check 'neither Windows nor a Mac: no exe, and nothing started' ($mcNeither -eq $false -and $mcNeitherExe -eq '') "$mcNeither '$mcNeitherExe'"
# a Rust host that took the lock and then died wrote its start first: its own
# count of unclean starts has that strike, the watch does not count it again
$rsKeep = @{ Starts = Read-TestFile (Get-ChatqNativeFile 'host-starts.json') }
try {
    [System.IO.File]::WriteAllText((Get-ChatqNativeFile 'host-starts.json'), '{"starts":[{"pid":4242,"version":"x","at":0,"clean":false}]}')
    $rsOwn = Wait-ChatOverlayRustStart ([pscustomobject]@{ HasExited = $true; ExitCode = 7; Id = 4242 })
    $rsOther = Wait-ChatOverlayRustStart ([pscustomobject]@{ HasExited = $true; ExitCode = 7; Id = 4243 })
}
finally { Restore-TestFile (Get-ChatqNativeFile 'host-starts.json') $rsKeep.Starts }
Check 'a Rust host that took the lock and then died (its pid in host-starts.json) is its own count''s strike, not the watch''s' (
    $rsOwn -eq '' -and $rsOther -eq 'it exited (7) before it took the lock') "'$rsOwn' / '$rsOther'"
# no starts file, one that is not JSON, or one with no starts: a plain early exit
$rmKeep = @{ Starts = Read-TestFile (Get-ChatqNativeFile 'host-starts.json') }
$rmDead = [pscustomobject]@{ HasExited = $true; ExitCode = 7; Id = 4242 }
$rmGot = @()
try {
    Remove-Item -LiteralPath (Get-ChatqNativeFile 'host-starts.json') -Force -EA SilentlyContinue
    $rmGot += Wait-ChatOverlayRustStart $rmDead
    [System.IO.File]::WriteAllText((Get-ChatqNativeFile 'host-starts.json'), '{not json')
    $rmGot += Wait-ChatOverlayRustStart $rmDead
    [System.IO.File]::WriteAllText((Get-ChatqNativeFile 'host-starts.json'), '{"other":1}')
    $rmGot += Wait-ChatOverlayRustStart $rmDead
}
finally { Restore-TestFile (Get-ChatqNativeFile 'host-starts.json') $rmKeep.Starts }
Check 'a Rust exit before the lock with no starts file, a broken one or none of starts is a failed start' (
    @($rmGot | Where-Object { $_ -eq 'it exited (7) before it took the lock' }).Count -eq 3) "$($rmGot -join '|')"
# the launch: the exe first, with the caller's environment, its handle kept
$rlExe = 'C:\it''s\bin\chatq-overlay.exe'
$rl = Get-ChatOverlayLaunch -UiExe $rlExe -Open console -Rust
$rlDec = [System.Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($rl.Args[-1]))
$rlAt = $rlDec.IndexOf("Start-Process -FilePath 'C:\it''s\bin\chatq-overlay.exe'")
Check 'the Rust launch is a hidden PowerShell that starts the exe first with --host, the data folder and --open console, keeps its handle, then loads the loader and watches it - no -Fallback, no CHATQ_ALLPARTS' (
    $rlDec -eq $rl.Command -and $rlAt -ge 0 -and $rlAt -lt $rlDec.IndexOf('CHATQ_OVERLAY') -and $rlDec.Contains('-PassThru') -and $rlDec.Contains('$p.Handle') -and
    $rlDec.Contains('--host "') -and $rlDec.Contains('--open console') -and $rlDec.Contains('-WindowStyle Hidden') -and
    $rlDec.Contains('Watch-ChatOverlayRustStart $p') -and -not $rlDec.Contains('-Fallback') -and -not $rlDec.Contains('CHATQ_ALLPARTS=') -and
    -not $rlDec.Contains('Start-ChatOverlayHost') -and -not $rlDec.Contains('Start-ChatOverlayHeadlessHost') -and
    $rlDec.IndexOf('-PassThru') -lt $rlDec.IndexOf('Watch-ChatOverlayRustStart')) $rlDec

# the pure parts
$hk = ConvertFrom-ChatOverlayHotkey 'Ctrl+Alt+Shift+O'
$hk2 = ConvertFrom-ChatOverlayHotkey 'ctrl+win+F9'
$bad = @('O', 'Ctrl+Alt', 'Ctrl+Hyper+O') | Where-Object { try { $null = ConvertFrom-ChatOverlayHotkey $_; $true } catch { $false } }
Check 'hotkeys: modifiers and key read, none is none, nonsense refused' ($hk.Mods -eq 7 -and $hk.Vk -eq 0x4F -and $hk2.Mods -eq 10 -and $hk2.Vk -eq 0x78 -and
    $null -eq (ConvertFrom-ChatOverlayHotkey 'none') -and -not $bad) "$($hk.Mods)/$($hk.Vk) $($hk2.Mods)/$($hk2.Vk) $bad"
$scr = @([pscustomobject]@{ X = 0; Y = 0; Width = 1920; Height = 1040; Primary = $true }, [pscustomobject]@{ X = 1920; Y = 0; Width = 1920; Height = 1040; Primary = $false })
$launch = Get-ChatOverlayLaunch -Console -HostPid 42
$decoded = [System.Text.Encoding]::Unicode.GetString([Convert]::FromBase64String($launch.Args[-1]))
# with no -Console and no -Rust the entry is the Mac's: Windows has no start of its own but the Rust host's
$launchM = Get-ChatOverlayLaunch
Check 'without -Rust or -Console the launch is the Mac host''s, never PowerShell''s Windows host, the headless host or the WPF host' (
    $launchM.Command -like '*Start-ChatOverlayMacHost*' -and $launchM.Command -notlike '*Start-ChatOverlayHost*' -and $launchM.Command -notlike '*Start-ChatOverlayHeadlessHost*' -and
    $launchM.Command -like "*CHATQ_ALLPARTS='1'*") $launchM.Command
# and where it starts: your home folder, never the folder of the shell that
# started it, which it would hold for as long as the overlay is open. Started
# for real, from a folder whose [1] Windows PowerShell 5.1 reads as a
# wildcard, with a stand-in script whose host only writes down the folder it
# finds itself in, and the CHATQ_ALLPARTS its load had and its host has. On
# Windows the exe is the version's, staged empty in a folder of the test's own:
# it will not start, and the watch is told so. Started by a process without
# CHATQ_ALLPARTS. Linux has no overlay to start.
$ocwStub = Join-Path $sb 'overlay-stub-cwd.ps1'
[IO.File]::WriteAllText($ocwStub, @'
$global:OcwFile = Join-Path $PSScriptRoot 'overlay-cwd.txt'
$global:OcwAll = [string]$env:CHATQ_ALLPARTS
function Watch-ChatOverlayRustStart { [IO.File]::WriteAllText($global:OcwFile, (@([Environment]::CurrentDirectory, $global:OcwAll, $env:CHATQ_ALLPARTS, $env:CHATQ_OVERLAY) -join '|')) }
function Start-ChatOverlayMacHost { Watch-ChatOverlayRustStart }
'@, $utf8)
$ocwOut = Join-Path $sb 'overlay-cwd.txt'
$ocwFrom = Join-Path $sb 'ov[1]'
$ocwRoot = Join-Path $sb 'ov-root'
[void][IO.Directory]::CreateDirectory($ocwFrom)
if ($script:ChatqIsWindows -or $script:ChatIsMac) {
    $ocwWas = @{ Spawn = $script:ChatOverlaySpawn; Path = $script:ChatqScriptPath; All = $env:CHATQ_ALLPARTS; Root = $script:ChatRoot }
    $script:ChatOverlaySpawn = $null
    $script:ChatqScriptPath = $ocwStub
    Remove-Item env:CHATQ_ALLPARTS -EA SilentlyContinue
    $ocwExe = [System.IO.Path]::Combine($ocwRoot, 'bin', (Get-ChatOverlayPanelVersion), 'x86_64-pc-windows-msvc', 'chatq-overlay.exe')
    [void][IO.Directory]::CreateDirectory([System.IO.Path]::GetDirectoryName($ocwExe))
    [System.IO.File]::WriteAllBytes($ocwExe, [byte[]]@())
    $script:ChatRoot = $ocwRoot
    Push-Location -LiteralPath $ocwFrom
    try { $ocwOk = Start-ChatOverlayProcess }
    finally { Pop-Location; $script:ChatOverlaySpawn = $ocwWas.Spawn; $script:ChatqScriptPath = $ocwWas.Path; $env:CHATQ_ALLPARTS = $ocwWas.All; $script:ChatRoot = $ocwWas.Root }
    $ocwIn = ''
    $ocwUntil = (Get-Date).AddSeconds(60)
    while ($ocwOk -and -not $ocwIn -and (Get-Date) -lt $ocwUntil) {
        Start-Sleep -Milliseconds 200
        $ocwIn = try { [IO.File]::ReadAllText($ocwOut) } catch { '' }
    }
    $ocwAt, $ocwEnv = $ocwIn -split '\|', 2
    Check 'the overlay starts in your home folder, not the folder of the shell that started it, even one with [1] in its name' ($ocwOk -and
        ([string]$ocwAt).TrimEnd('\', '/') -eq $HOME.TrimEnd('\', '/')) "started $ocwOk, in '$ocwAt'"
    Check 'the Rust host''s start loads the collector''s parts alone - no CHATQ_ALLPARTS; a Mac''s loads every part - and what it starts holds none of it, just the guard, for what that starts' (
        $ocwEnv -eq $(if ($script:ChatqIsWindows) { '||1' } else { '1||1' })) "'$ocwEnv'"
}
Remove-Item -LiteralPath $ocwStub, $ocwOut, $ocwFrom, $ocwRoot -Recurse -Force -EA SilentlyContinue
# a screen's work area, as a stand-in for the window-picking checks below
$work = [pscustomobject]@{ X = 0; Y = 0; Width = 1920; Height = 1040 }

$tn = Get-Date '2026-09-24T12:00:00'
# the limit the preview names, from what the collector holds - nothing read
$soon = (Get-Date).AddMinutes(40)
$later = (Get-Date).AddMinutes(95)
# a job the watcher held back for a reason of its own says that reason, in
# the words every reader shares - while the hold stands, and for a queued
# job only; any other wait is the ETA's
$dfNow = [datetime]'2026-09-28T14:10:00'
# as the watcher writes them: ISO, in UTC
$dfIso = { param([datetime]$d) $d.ToUniversalTime().ToString('o') }
$dfAt = & $dfIso $dfNow.AddMinutes(-8)
$dfJob = { param($why, $untilMin, $state = 'queued', $since = $dfAt)
    [pscustomobject]@{ id = 'df'; seq = 15; state = $state; deferWhy = $why; deferSince = $since; deferNote = 'npm run dev'
        deferUntil = $(if ($null -ne $untilMin) { & $dfIso $dfNow.AddMinutes($untilMin) } else { $null }) } }
$dfBg = Format-ChatOverlayDeferral (& $dfJob 'background' 5) $dfNow
$dfBgOld = Format-ChatOverlayDeferral (& $dfJob 'background' 5 'queued' (& $dfIso ([datetime]'2026-09-25T09:30:00'))) $dfNow
$dfBgNone = Format-ChatOverlayDeferral (& $dfJob 'background' 5 'queued' $null) $dfNow
$dfTab = Format-ChatOverlayDeferral (& $dfJob 'in-use' 1) $dfNow
$dfOthers = @((Format-ChatOverlayDeferral (& $dfJob 'background' -1) $dfNow), (Format-ChatOverlayDeferral (& $dfJob 'in-use' $null) $dfNow),
    (Format-ChatOverlayDeferral (& $dfJob 'vscode' 5) $dfNow), (Format-ChatOverlayDeferral (& $dfJob $null 5) $dfNow),
    (Format-ChatOverlayDeferral (& $dfJob 'background' 5 'running') $dfNow)) | Where-Object { $_ }
Check 'a held job''s reason: waits for a background command (since when), or for you to leave its tab; nothing once the hold is over, for another reason, or not queued' (
    $dfBg -eq 'waits for a background command (since 14:02)' -and $dfBgOld -eq 'waits for a background command (since Fri 09:30)' -and
    $dfBgNone -eq 'waits for a background command' -and $dfTab -eq 'waits for you to leave its tab' -and -not @($dfOthers).Count) "$dfBg | $dfBgOld | $dfBgNone | $dfTab | $(@($dfOthers) -join ',')"
# one maker of the words: the lists' and the history's (Format-ChatqDeferWhy)
# are the panel's, word for word, a wait from last week included; a busy
# chat, a reason of its own now, has no words - its time says it
$dfWeek = & $dfIso ([datetime]'2026-09-19T09:30:00')
$dfSame = @(foreach ($dfA in @(@('background', $dfAt), @('background', (& $dfIso ([datetime]'2026-09-25T09:30:00'))), @('background', $dfWeek), @('background', $null), @('in-use', $dfAt))) {
        $jb = & $dfJob $dfA[0] 5 'queued' $dfA[1]
        if ((Format-ChatqDeferWhy $jb $dfNow) -ne (Format-ChatOverlayDeferral $jb $dfNow)) { "$($dfA[0]) $($dfA[1])" } })
$dfWeekSays = Format-ChatqDeferWhy (& $dfJob 'background' 5 'queued' $dfWeek) $dfNow
$dfBusy = @((Format-ChatqDeferWhy (& $dfJob 'busy' 5) $dfNow), (Format-ChatOverlayDeferral (& $dfJob 'busy' 5) $dfNow)) | Where-Object { $_ }
Check 'a wait''s words come from one formatter: the lists'' and the panel''s the same, a week-old start as its date; busy has none' (
    -not $dfSame.Count -and $dfWeekSays -eq 'waits for a background command (since Sep 19)' -and -not @($dfBusy).Count) "$($dfSame -join ',') | $dfWeekSays | $(@($dfBusy) -join ',')"
$in90 = [DateTimeOffset]::Now.AddMinutes(90.5).ToUnixTimeMilliseconds()
Check 'reset countdowns' ((Format-ChatOverlayReset $in90) -eq '1h 30m' -and (Format-ChatOverlayReset ($nowMs - 1000)) -eq 'reset' -and
    (Format-ChatOverlayReset ([DateTimeOffset]::Now.AddDays(3).ToUnixTimeMilliseconds())) -match '^[A-Z][a-z]{2} \d\d:\d\d$') (Format-ChatOverlayReset $in90)

# the endpoint refusing: Claude Code's own cached figure, marked, and a wait
$cu = New-ChatOverlayContext
$script:ChatOverlayUsageSeam = { $script:OvFetches++; @{ Ok = $false; Status = 401; Why = 'the usage endpoint answered 401'; Auth = $true } }
$uu = @(Update-ChatOverlayUsage $cu $true)
$uc = @($uu | Where-Object { $_.provider -eq 'Claude' })[0]
Check 'refused for the login: the cached figure, and no asking for 10 minutes' ($uc.source -eq 'cache' -and $uc.why -like '*401*' -and $cu.HoldUntil -gt (Get-Date).AddMinutes(9)) "$($uc.source) $($uc.why) $($cu.HoldUntil)"
$cu = New-ChatOverlayContext
$script:ChatOverlayUsageSeam = { @{ Ok = $false; Status = 429; Why = 'the usage endpoint answered 429' } }
$null = Update-ChatOverlayUsage $cu $true
Check 'a 429 with no Retry-After backs off 5 minutes' ($cu.HoldUntil -gt (Get-Date).AddMinutes(4.5) -and $cu.HoldUntil -lt (Get-Date).AddMinutes(5.5) -and $cu.LiveWhy -like 'rate-limited - asking again at *') "$($cu.HoldUntil) $($cu.LiveWhy)"
Request-ChatOverlayUsageRefresh $cu
$tooSoon = $cu.HoldUntil -gt (Get-Date)
$cu.LiveTriedAt = (Get-Date).AddSeconds(-30)
Request-ChatOverlayUsageRefresh $cu
Check 'the refresh button asks at once after a guessed wait, but not twice in 20 s' ($tooSoon -and $cu.HoldUntil -le (Get-Date) -and $null -eq $cu.LiveTriedAt)
# what a click did, said on the panel - an answer that moves no figure
# otherwise looks like a click that did nothing
$script:ChatOverlayUsageSeam = { @{ Ok = $true; Status = 200; Windows = @([pscustomobject]@{ Label = '5h'; Percent = 39; ResetsAt = $null; Severity = 'normal' }) } }
$cq = New-ChatOverlayContext
$cq.LiveTriedAt = (Get-Date).AddMinutes(-1)
$cq.HoldUntil = Get-Date
Request-ChatOverlayUsageRefresh $cq
$asking = Get-ChatOverlayRefreshNote $cq.Refresh $cq.Live (Get-Date)
$null = Update-ChatOverlayUsage $cq $false
$checked = Get-ChatOverlayRefreshNote $cq.Refresh $cq.Live (Get-Date)
$gone = Get-ChatOverlayRefreshNote $cq.Refresh $cq.Live (Get-Date).AddSeconds(11)
Request-ChatOverlayUsageRefresh $cq
$again = Get-ChatOverlayRefreshNote $cq.Refresh $cq.Live (Get-Date)
Check 'a refresh says it is asking, then when Claude answered, then goes; a second click says why it waits' (
    $asking -eq 'asking...' -and $checked -match '^checked \d\d:\d\d:\d\d$' -and $null -eq $gone -and $again -eq 'just asked') "$asking | $checked | $gone | $again"
$held = Get-ChatOverlayRefreshNote @{ Kind = 'held'; At = (Get-Date); Done = $null; Ok = $false } $null (Get-Date)
$null = Invoke-ChatOverlayCycle $cq
$cq.Refresh = @{ Kind = 'held'; At = (Get-Date); Done = $null; Ok = $false }
$snapR = Invoke-ChatOverlayCycle $cq -Peek
# the pass after a -Peek one saves what the -Peek one saw first
$null = Invoke-ChatOverlayCycle $cq
$savedR = Read-ChatqJson $script:ChatOverlayPath
$clOf = { param($s) @($s.header.usage | Where-Object { $_.provider -eq 'Claude' })[0].status }
Check 'inside a named wait it says it did not ask - at the end of Claude''s line, and in overlay.json on the next pass' (
    $held -like '*not asked*' -and (& $clOf $snapR) -eq 'not asked - wait' -and (& $clOf $savedR) -eq 'not asked - wait') "$held | $(& $clOf $snapR) | $(& $clOf $savedR)"
$cq.Config.usageView = 'bars'
$snapB = Invoke-ChatOverlayCycle $cq -Peek
$cq.Config.usageView = 'lines'
# the sandbox's own cut-offs may bring the reset ask's note: that is no usage note
$usageNotes = @($snapB.header.notes | Where-Object { -not ($_.PSObject.Properties['kind'] -and $_.kind -eq 'ask') })
Check 'as bars too: the same few words by the name, and no row of their own' ((& $clOf $snapB) -eq 'not asked - wait' -and -not $usageNotes.Count) "$(& $clOf $snapB) | $(@($usageNotes | ForEach-Object { $_.text }) -join ' / ')"
# each usage line's end, and when a time needs its date
$nowS = Get-Date '2026-09-23T22:30:00'
$msOf = { param($d) [DateTimeOffset]::new($d).ToUnixTimeMilliseconds() }
$march = Get-Date '2026-03-13T16:38:00'
$stLive = [pscustomobject]@{ provider = 'Claude'; source = 'live'; at = (& $msOf $nowS.AddMinutes(-3)); why = $null }
$stCache = [pscustomobject]@{ provider = 'Claude'; source = 'cache'; at = (& $msOf $march); why = $null }
$stCodex = [pscustomobject]@{ provider = 'Codex'; source = 'rollout'; at = (& $msOf $march); why = $null }
$stHeld = [pscustomobject]@{ provider = 'Claude'; source = 'live'; at = (& $msOf $nowS.AddMinutes(-20)); why = 'rate-limited until 22:40' }
Check 'a usage line ends in when its figure is from, or what is happening to it' (
    (Get-ChatOverlayUsageStatus $stLive $false $null $null $nowS) -eq '22:27' -and
    (Get-ChatOverlayUsageStatus $stLive $true $null $null $nowS) -eq 'asking...' -and
    (Get-ChatOverlayUsageStatus $stLive $false 'checked 22:29:59' $null $nowS) -eq 'checked 22:29:59' -and
    (Get-ChatOverlayUsageStatus $stCache $false $null $null $nowS) -eq 'cached Mar 13' -and
    (Get-ChatOverlayUsageStatus $stCodex $false $null $null $nowS) -eq 'last run Mar 13' -and
    (Get-ChatOverlayUsageStatus $stHeld $false $null $nowS.AddMinutes(10) $nowS) -eq '22:10, retry 22:40') (Get-ChatOverlayUsageStatus $stHeld $false $null $nowS.AddMinutes(10) $nowS)
Check 'a time six months back shows its date, not a weekday that reads as last week' (
    (Format-ChatOverlayWhen $march $nowS) -eq 'Mar 13' -and (Format-ChatOverlayWhen $nowS.AddDays(-3) $nowS) -eq 'Sun 22:30' -and (Format-ChatOverlayWhen $nowS.AddHours(-1) $nowS) -eq '21:30')
$codexOld = ConvertTo-ChatOverlayUsage 'Codex' 'rollout' ([pscustomobject]@{ Windows = @([pscustomobject]@{ Label = 'week'; Percent = 5; ResetsAt = $null; Severity = $null }); At = (Get-Date).AddDays(-2) }) (Get-Date) $null @{}
$codexSt = Get-ChatOverlayUsageStatus $codexOld $false $null $null (Get-Date)
Check 'Codex''s old figure says it is from Codex''s last run, not when anything refreshed' ($codexSt -like 'last run *') "$codexSt"
$inlN = @(Get-ChatOverlayNotes ([pscustomobject]@{ usage = @($codexOld); watcher = 'none'; next = '17:10'; error = $null }))
Check 'no usage figure takes a row of its own under the usage; the next queued prompt still does' ($inlN.Count -eq 1 -and $inlN[0].text -like 'next queued prompt*') (($inlN | ForEach-Object { $_.text }) -join ' | ')
# Copilot through gh: GitHub's answer on Copilot Free (ids left out), and on a paid plan
$freeJson = '{"copilot_plan":"individual","access_type_sku":"free_limited_copilot","quota_reset_date":"2026-10-01","quota_snapshots":{"chat":{"entitlement":200,"percent_remaining":100,"remaining":200,"unlimited":false,"has_quota":true},"completions":{"entitlement":2000,"percent_remaining":99.9,"remaining":1999,"unlimited":false,"has_quota":true},"premium_interactions":{"entitlement":0,"percent_remaining":0,"remaining":0,"unlimited":false,"has_quota":false}}}'
$proJson = '{"quota_reset_date":"2026-10-01","quota_snapshots":{"chat":{"entitlement":0,"percent_remaining":100,"unlimited":true},"completions":{"entitlement":0,"percent_remaining":100,"unlimited":true},"premium_interactions":{"entitlement":300,"percent_remaining":25,"unlimited":false}}}'
$cpFree = @(ConvertFrom-ChatqCopilotQuota ($freeJson | ConvertFrom-Json))
$cpPro = @(ConvertFrom-ChatqCopilotQuota ($proJson | ConvertFrom-Json))
Check 'Copilot: chat and code on the free plan, premium alone on a paid one, and the month''s reset' (
    ($cpFree.Label -join ',') -eq 'chat,code' -and $cpFree[0].Percent -eq 0 -and [Math]::Abs($cpFree[1].Percent - 0.1) -lt 0.01 -and
    ($cpPro.Label -join ',') -eq 'premium' -and $cpPro[0].Percent -eq 75 -and $cpFree[0].ResetsAt.ToUniversalTime().Date -eq [datetime]'2026-10-01') "$($cpFree.Label -join ',') / $($cpPro.Label -join ',') $($cpPro[0].Percent)"
$script:ChatOverlayCopilotSeam = { @{ Ok = $true; Windows = @(ConvertFrom-ChatqCopilotQuota ($freeJson | ConvertFrom-Json)) } }
$cc = New-ChatOverlayContext
$cc.Config.liveUsage = $false
$ccCop = @(@(Update-ChatOverlayUsage $cc $false) | Where-Object { $_.provider -eq 'Copilot' })[0]
$script:ChatOverlayCopilotSeam = { @{ Ok = $false; Status = 4; Why = 'gh: To get started with GitHub CLI, please run:  gh auth login'; Quiet = $true } }
$cc.CopilotTriedAt = $null
$ccOut = @(@(Update-ChatOverlayUsage $cc $false) | Where-Object { $_.provider -eq 'Copilot' })
$script:ChatOverlayCopilotSeam = $null
# CHATQ_GH points at nothing: the real path, with no gh to run
$cc2 = New-ChatOverlayContext
$cc2.Config.liveUsage = $false
$ccNone = @(@(Update-ChatOverlayUsage $cc2 $false) | Where-Object { $_.provider -eq 'Copilot' })
$olPath = Join-Path $script:ChatqLogDir 'overlay.log'
$quietLog = -not (Test-Path -LiteralPath $olPath) -or -not (Select-String -LiteralPath $olPath -SimpleMatch 'copilot usage' -Quiet)
Check 'a Copilot line from gh''s answer; none when gh is not logged in or not there - and nothing logged' (
    $ccCop -and ($ccCop.windows.label -join ',') -eq 'chat,code' -and -not $ccOut.Count -and -not $ccNone.Count -and $cc2.CopilotWhy -eq 'no GitHub CLI' -and $quietLog) "$($ccCop.windows.label -join ',') $($ccOut.Count) $($ccNone.Count) $($cc2.CopilotWhy)"
# Codex asked live (Start-ChatqCodexUsageFetch), through the seam: the
# account's answer against the rollout's snapshot, the newer shown. Each
# context gets a rollout figure of its own and no files, so nothing on
# disk moves it and no rollout reads as busy.
$cxSeamWas = $script:ChatOverlayCodexUsageSeam
$script:CxAsked = [System.Collections.Generic.List[string]]::new()
$cxMonth = @([pscustomobject]@{ Label = 'month'; Type = 'monthly'; Minutes = 43200; Percent = 7; ResetsAt = (Get-Date).AddDays(20); Severity = '' })
$cxOkSeam = { param($h) $script:CxAsked.Add([string]$h); @{ Ok = $true; Windows = $cxMonth; PlanType = 'free'; Reached = $null } }
$newCx = {
    $c = New-ChatOverlayContext
    $c.Config.liveUsage = $false
    $c.Config.copilotUsage = $false
    $c.CodexListAt = Get-Date
    $c.CodexAt = Get-Date
    $c.CodexFiles = @()
    $c.Codex = [pscustomobject]@{ Windows = @([pscustomobject]@{ Label = 'week'; Percent = 55; ResetsAt = $null; Severity = '' }); At = (Get-Date).AddHours(-5) }
    $c
}
$cxOf = { param($c, [bool]$busy) @(@(Update-ChatOverlayUsage $c $false -CodexBusy $busy) | Where-Object { $_.provider -eq 'Codex' })[0] }
try {
    $script:ChatOverlayCodexUsageSeam = $cxOkSeam
    $cl = & $newCx
    $clU = & $cxOf $cl $false
    $clSt = Get-ChatOverlayUsageStatus $clU $false $null $null (Get-Date)
    Check 'codex usage live: the account''s answer over an older rollout - its month, its plan, and the time it was asked, not "last run"' (
        $clU.source -eq 'live' -and (@($clU.windows | ForEach-Object label) -join ',') -eq 'month' -and @($clU.windows)[0].percent -eq 7 -and $clU.plan -eq 'free' -and
        $clSt -match '^\d\d:\d\d$' -and $script:CxAsked.Count -eq 1 -and $script:CxAsked[0] -eq $cl.CodexHome) "$($clU.source) $($clU.plan) $clSt / $($script:CxAsked -join ',')"
    # a turn since: the rollout is newer, and shown; not asked again so soon
    $cl.CodexLive.At = (Get-Date).AddHours(-6)
    $clR = & $cxOf $cl $false
    Check 'codex usage live: a rollout newer than the last answer wins, and an idle Codex is not asked again within 3 x usageSeconds' (
        $clR.source -eq 'rollout' -and @($clR.windows)[0].label -eq 'week' -and $script:CxAsked.Count -eq 1) "$($clR.source) $($script:CxAsked.Count)"
    # every usageSeconds while a Codex job works, three times that while idle
    $cl.CodexTriedAt = (Get-Date).AddSeconds( - ($cl.Config.usageSeconds + 5))
    $null = & $cxOf $cl $false
    $idleAsked = $script:CxAsked.Count
    $null = & $cxOf $cl $true
    Check 'codex usage live: asked every usageSeconds while a Codex job works, not while idle' ($idleAsked -eq 1 -and $script:CxAsked.Count -eq 2) "$idleAsked $($script:CxAsked.Count)"
    # and again once a window's reset passes
    $cl.CodexTriedAt = Get-Date
    $cl.CodexLive = [pscustomobject]@{ Windows = @([pscustomobject]@{ Label = '5h'; Percent = 100; ResetsAt = (Get-Date).AddSeconds(-10); Severity = '' }); At = (Get-Date).AddMinutes(-3); Plan = 'plus' }
    $null = & $cxOf $cl $false
    Check 'codex usage live: asked again once a window''s reset passes' ($script:CxAsked.Count -eq 3) "$($script:CxAsked.Count)"

    # no codex, no home, too old: no news - the rollout kept, nothing
    # logged, nothing said, and not asked again for half an hour
    $script:ChatOverlayCodexUsageSeam = { param($h) $script:CxAsked.Add([string]$h); @{ Ok = $false; Why = 'codex app-server: no codex CLI'; Quiet = $true } }
    $cq2 = & $newCx
    $cq2U = & $cxOf $cq2 $false
    $cxLog = Join-Path $script:ChatqLogDir 'overlay.log'
    $cxQuiet = -not (Test-Path -LiteralPath $cxLog) -or -not (Select-String -LiteralPath $cxLog -SimpleMatch 'codex usage' -Quiet)
    $cqHold = ($cq2.CodexHoldUntil - (Get-Date)).TotalMinutes
    Check 'codex usage live: a quiet failure keeps the rollout''s figure, logs and says nothing, and waits 30 minutes' (
        $cq2U.source -eq 'rollout' -and -not $cq2.CodexWhy -and $cxQuiet -and $cqHold -gt 29 -and $cqHold -le 30) "$($cq2U.source) $($cq2.CodexWhy) $cqHold"

    # any other failure: logged, said with the last answer, 2 then 4 minutes
    $script:ChatOverlayCodexUsageSeam = $cxOkSeam
    $cf2 = & $newCx
    $null = & $cxOf $cf2 $false
    $script:ChatOverlayCodexUsageSeam = { param($h) $script:CxAsked.Add([string]$h); @{ Ok = $false; Why = 'codex app-server: timed out'; Quiet = $false } }
    $cf2.CodexTriedAt = $null
    $cf2U = & $cxOf $cf2 $false
    $cfH1 = ($cf2.CodexHoldUntil - (Get-Date)).TotalMinutes
    $cfSt = Get-ChatOverlayUsageStatus $cf2U $false $null $cf2.CodexHoldUntil (Get-Date)
    $cf2.CodexHoldUntil = (Get-Date).AddSeconds(-1)
    $cf2.CodexTriedAt = $null
    $null = & $cxOf $cf2 $false
    $cfH2 = ($cf2.CodexHoldUntil - (Get-Date)).TotalMinutes
    $cxLogged = (Test-Path -LiteralPath $cxLog) -and (Select-String -LiteralPath $cxLog -SimpleMatch 'codex usage: codex app-server: timed out' -Quiet)
    Check 'codex usage live: a failure is logged, said after the last answer with its retry, and waits 2 then 4 minutes' (
        $cf2U.source -eq 'live' -and $cf2.CodexWhy -like '*timed out' -and $cfSt -match '^\d\d:\d\d, retry \d\d:\d\d$' -and $cxLogged -and
        $cfH1 -gt 1.9 -and $cfH1 -le 2 -and $cfH2 -gt 3.9 -and $cfH2 -le 4 -and $cf2.CodexFails -eq 2) "$($cf2U.source) $cfSt $cfH1 $cfH2 $($cf2.CodexFails)"
    # the refresh button lifts that wait: a click is how to say codex is there now
    $cf2.CodexTriedAt = (Get-Date).AddMinutes(-1)
    Request-ChatOverlayUsageRefresh $cf2
    Check 'codex usage live: the refresh button clears the wait and asks on the next pass' (
        $cf2.CodexHoldUntil -eq [datetime]::MinValue -and $null -eq $cf2.CodexTriedAt) "$($cf2.CodexHoldUntil) $($cf2.CodexTriedAt)"

    # -CodexUsage off: never asked, and a live figure from before not shown
    $script:ChatOverlayCodexUsageSeam = $cxOkSeam
    $cOffX = & $newCx
    $cOffX.Config.codexUsage = $false
    $cOffX.CodexLive = [pscustomobject]@{ Windows = $cxMonth; At = (Get-Date); Plan = 'free' }
    $askedBefore = $script:CxAsked.Count
    $cOffU = & $cxOf $cOffX $true
    Check 'codex usage live off: never asked, the rollout alone' ($script:CxAsked.Count -eq $askedBefore -and $cOffU.source -eq 'rollout') "$($script:CxAsked.Count) $($cOffU.source)"

    # a restart keeps the last answer, and does not ask again at once
    $cxKeep = & $newCx
    $cxKeepU = @(Update-ChatOverlayUsage $cxKeep $false)
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, ([pscustomobject]@{ header = [pscustomobject]@{ usage = $cxKeepU } } | ConvertTo-Json -Depth 6 -Compress), $utf8)
    $cxR = New-ChatOverlayContext
    $cxR.Config.liveUsage = $false
    Restore-ChatOverlayUsage $cxR
    # one started under another CODEX_HOME: that account's figure is not its own
    $cxROther = New-ChatOverlayContext -CodexHome (Join-Path $sb 'codex-restore-other')
    $cxROther.Config.liveUsage = $false
    Restore-ChatOverlayUsage $cxROther
    # ... and with both live flags off, the figures held are still taken back
    $cxBoth = New-ChatOverlayContext
    $cxBoth.Config.liveUsage = $false
    $cxBoth.Config.codexUsage = $false
    Restore-ChatOverlayUsage $cxBoth
    # a snapshot of 1.6.8 (entries with no spentAt) holds no figure
    $cxOld = @($cxKeepU | ForEach-Object { $e = $_ | ConvertTo-Json -Depth 6 -Compress | ConvertFrom-Json; $e.PSObject.Properties.Remove('spentAt'); $e })
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, ([pscustomobject]@{ header = [pscustomobject]@{ usage = $cxOld } } | ConvertTo-Json -Depth 6 -Compress), $utf8)
    $cxOldR = New-ChatOverlayContext
    Restore-ChatOverlayUsage $cxOldR
    Remove-Item -LiteralPath $script:ChatOverlayPath -Force -EA SilentlyContinue
    $cxKeepLive = @($cxKeepU | Where-Object { $_.provider -eq 'Codex' })[0]
    Check 'codex usage live: a restart keeps the last answer and its plan, and counts it as asked' (
        $cxR.CodexLive -and @($cxR.CodexLive.Windows)[0].Label -eq 'month' -and @($cxR.CodexLive.Windows)[0].Percent -eq 7 -and $cxR.CodexLive.Plan -eq 'free' -and
        $cxR.CodexTriedAt -and [Math]::Abs(($cxR.CodexTriedAt - $cxKeep.CodexLive.At).TotalSeconds) -lt 1) "$($cxR.CodexLive | ConvertTo-Json -Depth 4 -Compress)"
    Check 'usage spentAt: every entry carries it, and a restart takes the saved entries as the figures held (also with both live flags off; not Codex''s of another home, nor an entry with no spentAt)' (
        $cxKeepLive.PSObject.Properties['spentAt'] -and $cxR.Spent.ContainsKey('Codex') -and [int64]$cxR.Spent['Codex'].at -eq [int64]$cxKeepLive.at -and
        $cxBoth.Spent.ContainsKey('Codex') -and -not $cxROther.Spent.ContainsKey('Codex') -and $cxOldR.Spent.Count -eq 0) "$($cxR.Spent.Keys -join ',') / $($cxBoth.Spent.Keys -join ',') / $($cxOldR.Spent.Keys -join ',')"
    Check 'codex usage live: the answer names the home it was asked under, and a restart under another home leaves it' (
        $cxKeepLive.source -eq 'live' -and $cxKeepLive.home -eq $cxKeep.CodexHome -and $null -eq $cxROther.CodexLive -and $null -eq $cxROther.CodexTriedAt) (
        "$($cxKeepLive.home) / $($cxROther.CodexLive | ConvertTo-Json -Depth 4 -Compress)")
}
finally { $script:ChatOverlayCodexUsageSeam = $cxSeamWas }
# the real answer carried Retry-After: 2867, read as $null through .Delta.Value
Add-Type -AssemblyName System.Net.Http
# 429 has no name in .NET Framework's HttpStatusCode, and PowerShell will not cast to it
$s429 = [Enum]::ToObject([System.Net.HttpStatusCode], 429)
$resp = [System.Net.Http.HttpResponseMessage]::new($s429)
$resp.Headers.RetryAfter = [System.Net.Http.Headers.RetryConditionHeaderValue]::new([TimeSpan]::FromSeconds(2867))
$resp2 = [System.Net.Http.HttpResponseMessage]::new($s429)
$resp2.Headers.RetryAfter = [System.Net.Http.Headers.RetryConditionHeaderValue]::new([DateTimeOffset]::UtcNow.AddSeconds(600))
$raD = Get-ChatqRetryAfter $resp
$raT = Get-ChatqRetryAfter $resp2
Check 'Retry-After read, as seconds or as a date' ($raD -eq 2867 -and $raT -gt 590 -and $raT -le 600 -and $null -eq (Get-ChatqRetryAfter ([System.Net.Http.HttpResponseMessage]::new($s429)))) "$raD $raT"
$cu = New-ChatOverlayContext
$script:ChatOverlayUsageSeam = { @{ Ok = $false; Status = 429; Why = 'the usage endpoint answered 429'; RetryAfter = 2867 } }
$null = Update-ChatOverlayUsage $cu $true
$heldTo = $cu.HoldUntil
Request-ChatOverlayUsageRefresh $cu
Check 'a named wait is kept, refresh button or not, and shown with its end' ($heldTo -gt (Get-Date).AddMinutes(47) -and $cu.HoldUntil -eq $heldTo -and $cu.HoldKind -eq 'server' -and $cu.LiveWhy -like 'rate-limited until *') "$heldTo $($cu.LiveWhy)"
# shown on the panel with the last live figure up, not only over the cached one
$liveU = ConvertTo-ChatOverlayUsage 'Claude' 'live' ([pscustomobject]@{ Windows = @([pscustomobject]@{ Label = '5h'; Percent = 60; ResetsAt = $null; Severity = 'normal' }); At = (Get-Date).AddMinutes(-2) }) (Get-Date) $cu.LiveWhy @{}
$liveSt = Get-ChatOverlayUsageStatus $liveU $false $null $cu.HoldUntil (Get-Date)
Check 'the panel says so over the last live figure too: its time, and when it asks again' ($liveSt -match '^\d\d:\d\d, retry \d\d:\d\d$') "$liveSt"
$liveOld = [pscustomobject]@{ Windows = @([pscustomobject]@{ Label = '5h'; Percent = 60; ResetsAt = $null; Severity = 'normal' }); At = (Get-Date).AddMinutes(-16) }
Check 'a live figure 16 minutes old is not stale while idle asks are 15 apart' (-not (ConvertTo-ChatOverlayUsage 'Claude' 'live' $liveOld (Get-Date) $null @{} 20).stale -and (ConvertTo-ChatOverlayUsage 'Claude' 'cache' $liveOld (Get-Date) $null @{}).stale)
$cOff = New-ChatOverlayContext
$cOff.Config.liveUsage = $false
$cOff.Live = [pscustomobject]@{ Windows = @([pscustomobject]@{ Label = '5h'; Percent = 99; ResetsAt = $null; Severity = 'normal' }); At = (Get-Date) }
$offU = @(@(Update-ChatOverlayUsage $cOff $true) | Where-Object { $_.provider -eq 'Claude' })[0]
Check 'live usage off: the cache only, never a live figure from before' (-not $offU -or $offU.source -eq 'cache') "$($offU.source)"
# a restart keeps the last live figure and the named wait
$cu.Live = [pscustomobject]@{ Windows = @([pscustomobject]@{ Label = '5h'; Percent = 81; ResetsAt = (Get-Date).AddMinutes(70); Severity = 'warning' }); At = (Get-Date).AddMinutes(-3) }
$cu.Cache = $null
$script:ChatOverlayUsageSeam = $null
$cuSnap = [pscustomobject]@{ header = [pscustomobject]@{ usage = @(Update-ChatOverlayUsage $cu $true); usageWhy = $cu.LiveWhy; liveHold = (ConvertTo-ChatOverlayMs $cu.HoldUntil) } }
[System.IO.File]::WriteAllText($script:ChatOverlayPath, ($cuSnap | ConvertTo-Json -Depth 6 -Compress), $utf8)
$cr = New-ChatOverlayContext
Restore-ChatOverlayUsage $cr
$crU = @(@(Update-ChatOverlayUsage $cr $true) | Where-Object { $_.provider -eq 'Claude' })[0]
Check 'a restart keeps the last live figure and the wait the endpoint named' ($crU.source -eq 'live' -and @($crU.windows)[0].percent -eq 81 -and $cr.HoldKind -eq 'server' -and
    [Math]::Abs(($cr.HoldUntil - $heldTo).TotalSeconds) -lt 2 -and -not $cr.Fetch) "$($crU.source) $(@($crU.windows)[0].percent) $($cr.HoldUntil)"
Remove-Item -LiteralPath $script:ChatOverlayPath -Force -EA SilentlyContinue
# the token: read, never written anywhere - not even into the log of a failure
$cred = Join-Path $claudeHome '.credentials.json'
$tokSecret = 'sk-ant-oat01-must-never-be-logged'
[System.IO.File]::WriteAllText($cred, ('{"claudeAiOauth":{"accessToken":"' + $tokSecret + '","expiresAt":' + $nowMs + '}}'), $utf8)
$tk = Get-ChatqClaudeToken $claudeHome
Check 'an expired login is not used' (-not $tk.Token -and $tk.Auth)
[System.IO.File]::WriteAllText($cred, ('{"claudeAiOauth":{"accessToken":"' + $tokSecret + '","expiresAt":' + ($nowMs + 3600000) + '}}'), $utf8)
$script:ChatOverlayUsageSeam = $null
$urlWas = $script:ChatOverlayUsageUrl
$script:ChatOverlayUsageUrl = 'http://127.0.0.1:9/api/oauth/usage'
$cu = New-ChatOverlayContext
$null = Update-ChatOverlayUsage $cu $true -WaitMs 15000
$script:ChatOverlayUsageUrl = $urlWas
$olog = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'overlay.log'), $utf8)
Check 'a failed ask is logged, the token never' ($cu.LiveWhy -and $olog -like '*usage:*' -and $olog -notlike "*$tokSecret*" -and -not (Select-String -LiteralPath (Get-ChildItem -LiteralPath $script:ChatqData -Recurse -File).FullName -SimpleMatch $tokSecret -List)) $cu.LiveWhy
Remove-Item -LiteralPath $cred -Force

# the Recent list: the newest chats not open, from a Claude home of its own -
# a side transcript, an empty one, one with no folder and one whose folder is
# gone among them, and files that are not chats. The slice set wide, so a
# slow machine never cuts a build short but where that is the point.
$sliceWas = $script:ChatOverlaySliceMs
$script:ChatOverlaySliceMs = 60000
$rcHome = Join-Path $sb 'recent-home'
# $sb, not $work: $work names a test screen by now
$rcProj = Join-Path $sb 'projR'
$null = New-Item -ItemType Directory -Path $rcProj -Force
$rcDir = Join-Path (Join-Path $rcHome 'projects') (Get-Slug $rcProj)
$null = New-Item -ItemType Directory -Path $rcDir -Force
$rcCwd = ',"cwd":' + (ConvertTo-Json $rcProj)
function RcUser([string]$Text, [string]$Extra = '', [string]$Cwd = $rcCwd) { '{"type":"user"' + $Extra + $Cwd + ',"message":{"role":"user","content":"' + $Text + '"}}' }
function New-RecentChat([string]$Id, [string[]]$Lines, [double]$MinutesAgo, [string]$Dir = $rcDir) {
    $null = New-Item -ItemType Directory -Path $Dir -Force
    $p = Join-Path $Dir "$Id.jsonl"
    [System.IO.File]::WriteAllText($p, ($Lines -join "`n") + "`n", $utf8)
    [System.IO.File]::SetLastWriteTime($p, (Get-Date).AddMinutes(-$MinutesAgo))
    return $p
}
$idR1 = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b01'
$idR2 = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b02'
$idR3 = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b03'
$idR4 = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b04'
$idRLive = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b05'
$idRSide = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b06'
$idREmpty = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b07'
$idRNoCwd = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b08'
$idRGone = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b09'
$null = New-RecentChat $idRLive @((RcUser 'open right now'), (OvReply)) 0.5
$pR1 = New-RecentChat $idR1 @((RcUser 'ask one'), (OvReply), (OvLast 'ask one'), (OvTitle 'Newest recent'), (OvTail)) 1
$null = New-RecentChat $idRSide @((RcUser 'a subagent''s ask' ',"isSidechain":true'), (OvReply)) 2
$null = New-RecentChat $idREmpty @((OvTitle 'A ghost'), ('{"type":"mode","mode":"default"' + $rcCwd + '}')) 3
$null = New-RecentChat $idRNoCwd @((OvUser 'no folder named'), (OvReply)) 4
$null = New-RecentChat $idR2 @((RcUser 'rename ask'), (OvReply), (OvTitle 'Auto title'),
    ([ordered]@{ type = 'custom-title'; customTitle = 'Renamed recent'; sessionId = $idR2 } | ConvertTo-Json -Compress)) 5
$null = New-RecentChat $idRGone @((RcUser 'its folder went' '' (',"cwd":' + (ConvertTo-Json (Join-Path $sb 'no-such-folder')))), (OvReply)) 6
$pR3 = New-RecentChat $idR3 @((RcUser '<command-name>/clear</command-name>'), (RcUser 'the first real ask'), (OvReply)) 10
$null = New-RecentChat $idR4 @((RcUser 'oldest ask'), (OvReply), (OvTitle 'Oldest recent')) 20
# not chats: a name that is no session id, and one a folder down
[System.IO.File]::WriteAllText((Join-Path $rcDir 'notes.jsonl'), ((RcUser 'notes') + "`n"), $utf8)
$null = New-RecentChat '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b10' @((RcUser 'a subagent file'), (OvReply)) 0 (Join-Path $rcDir "$idR1\subagents")
$rc = New-ChatOverlayContext $rcHome
$script:ChatOverlayRecentReads = 0
Update-ChatOverlayRecent $rc @($idRLive)
$rcL = @($rc.Recent)
$rcOf = { param($l, $id) @($l | Where-Object { $_.sessionId -eq $id })[0] }
Check 'recent: newest first, the open one, a side transcript, an empty one and ones with no folder left out' (
    (@($rcL | ForEach-Object { $_.sessionId }) -join ',') -eq "$idR1,$idR2,$idR3,$idR4") (@($rcL | ForEach-Object { $_.sessionId }) -join ',')
$r1r = & $rcOf $rcL $idR1
Check 'recent: titled as an open row is - a rename, Claude''s own title, else the first real prompt - and its folder from the head' (
    $r1r.title -eq 'Newest recent' -and (& $rcOf $rcL $idR2).title -eq 'Renamed recent' -and (& $rcOf $rcL $idR3).title -eq 'the first real ask' -and
    $r1r.cwd -eq $rcProj -and $r1r.project -eq 'projR' -and $r1r.key -eq "recent:$idR1" -and $r1r.kind -eq 'recent' -and $r1r.provider -eq 'claude' -and
    $r1r.status -eq 'recent' -and [Math]::Abs([int64]$r1r.since - [DateTimeOffset]::new((Get-Item -LiteralPath $pR1).LastWriteTime).ToUnixTimeMilliseconds()) -lt 1000) (
    ($rcL | ForEach-Object { "$($_.title) @ $($_.cwd)" }) -join ' | ')
# a chat opened and closed again: written a minute ago, by records with no
# time, but it last said anything 30 minutes ago - its time that, and below
# one that said something 5 minutes ago
$rsHome = Join-Path $sb 'recent-said-home'
$rsDir = Join-Path (Join-Path $rsHome 'projects') (Get-Slug $rcProj)
$idRS1 = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b11'
$idRS2 = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b12'
$tRS = (Get-Date).AddMinutes(-30)
$null = New-RecentChat $idRS1 @((RcUser 'reopened ask' (OvStamp $tRS)), ('{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"done"}]}' + (OvStamp $tRS) + '}'),
    (OvLast 'reopened ask'), '{"type":"cost-state","sessionId":"x"}') 1 $rsDir
$null = New-RecentChat $idRS2 @((RcUser 'recent ask' (OvStamp (Get-Date).AddMinutes(-5))), (OvReply)) 5 $rsDir
$rs = New-ChatOverlayContext $rsHome
Update-ChatOverlayRecent $rs @()
$rsL = @($rs.Recent)
$rs1 = & $rcOf $rsL $idRS1
Check 'recent: a chat only opened since is as old as what it last said, and listed by that' (
    (@($rsL | ForEach-Object { $_.sessionId }) -join ',') -eq "$idRS2,$idRS1" -and [Math]::Abs([int64]$rs1.since - [DateTimeOffset]::new($tRS).ToUnixTimeMilliseconds()) -lt 1000) (
    "$(@($rsL | ForEach-Object { $_.sessionId }) -join ',') / $($rs1.since)")
$reads1 = $script:ChatOverlayRecentReads
$rcAt1 = $rc.RecentAt
Update-ChatOverlayRecent $rc @($idRLive)
$sameMinute = $rc.RecentAt -eq $rcAt1 -and $script:ChatOverlayRecentReads -eq $reads1
# a minute on: built, and listed, again
$rc.RecentAt = [datetime]::MinValue
$rc.RecentListAt = [datetime]::MinValue
Update-ChatOverlayRecent $rc @($idRLive)
$reads2 = $script:ChatOverlayRecentReads - $reads1
[System.IO.File]::AppendAllText($pR3, ((OvTitle 'Now titled') + "`n"), $utf8)
[System.IO.File]::SetLastWriteTime($pR3, (Get-Date).AddMinutes(-10))
$rc.RecentAt = [datetime]::MinValue
$rc.RecentListAt = [datetime]::MinValue
Update-ChatOverlayRecent $rc @($idRLive)
$reads3 = $script:ChatOverlayRecentReads - $reads1 - $reads2
Check 'recent: not built again within the minute; after it, only a transcript that moved is read again' (
    $sameMinute -and $reads2 -eq 0 -and $reads3 -eq 1 -and (& $rcOf @($rc.Recent) $idR3).title -eq 'Now titled' -and @($rc.Recent).Count -eq 4) "$sameMinute $reads1 $reads2 $reads3"
# a build that goes on before the minute is out - one a slice cut short -
# works from the listing it has; a changed set of open chats lists again
$lists0 = $script:ChatOverlayRecentLists
$rc.RecentAt = [datetime]::MinValue
Update-ChatOverlayRecent $rc @($idRLive)
$listKept = $script:ChatOverlayRecentLists -eq $lists0
$rc.RecentAt = [datetime]::MinValue
$rc.RecentListAt = (Get-Date).AddSeconds(-61)
Update-ChatOverlayRecent $rc @($idRLive)
$listAged = $script:ChatOverlayRecentLists -eq $lists0 + 1
Update-ChatOverlayRecent $rc @($idRLive, $idR4)
$listLive = $script:ChatOverlayRecentLists -eq $lists0 + 2
Check 'recent: the listing kept between builds - taken again a minute on, or when the open chats change' ($listKept -and $listAged -and $listLive) "$listKept $listAged $listLive"
Update-ChatOverlayRecent $rc @()
Check 'recent: a chat that closes is in it at once, not a minute on' (@($rc.Recent)[0].sessionId -eq $idRLive -and @($rc.Recent).Count -eq 5) (@($rc.Recent | ForEach-Object { $_.sessionId }) -join ',')
$rcCap = New-ChatOverlayContext $rcHome
$rcCap.Config.recent = 2
Update-ChatOverlayRecent $rcCap @($idRLive)
$rcOff = New-ChatOverlayContext $rcHome
$rcOff.Config.recent = 0
$readsOff = $script:ChatOverlayRecentReads
Update-ChatOverlayRecent $rcOff @()
Check 'recent: as many as overlay.recent says; 0 is off, nothing read' (
    (@($rcCap.Recent | ForEach-Object { $_.sessionId }) -join ',') -eq "$idR1,$idR2" -and -not @($rcOff.Recent).Count -and $script:ChatOverlayRecentReads -eq $readsOff) (@($rcCap.Recent | ForEach-Object { $_.sessionId }) -join ',')
# the Windows panel's pool (RecentPool): the most overlay.recent takes built
# whatever it says, 0 too - the first overlay.recent Recent, the rest
# RecentMore - and split again at a count changed, nothing read for it.
# Without the pool there is no more.
$rcIds = { param($l) @($l | ForEach-Object { $_.sessionId }) -join ',' }
$rcPool = New-ChatOverlayContext $rcHome
$rcPool.RecentPool = $true
$rcPool.Config.recent = 2
Update-ChatOverlayRecent $rcPool @($idRLive)
$poolA = (& $rcIds $rcPool.Recent) -eq "$idR1,$idR2" -and (& $rcIds $rcPool.RecentMore) -eq "$idR3,$idR4"
$readsPool = $script:ChatOverlayRecentReads
$listsPool = $script:ChatOverlayRecentLists
$rcPool.Config.recent = 3
Update-ChatOverlayRecent $rcPool @($idRLive)
$poolB = (& $rcIds $rcPool.Recent) -eq "$idR1,$idR2,$idR3" -and (& $rcIds $rcPool.RecentMore) -eq $idR4
$rcPool.Config.recent = 0
Update-ChatOverlayRecent $rcPool @($idRLive)
$poolC = -not @($rcPool.Recent).Count -and (& $rcIds $rcPool.RecentMore) -eq "$idR1,$idR2,$idR3,$idR4" -and
    $script:ChatOverlayRecentReads -eq $readsPool -and $script:ChatOverlayRecentLists -eq $listsPool
$rcPool0 = New-ChatOverlayContext $rcHome
$rcPool0.RecentPool = $true
$rcPool0.Config.recent = 0
Update-ChatOverlayRecent $rcPool0 @($idRLive)
$poolD = -not @($rcPool0.Recent).Count -and (& $rcIds $rcPool0.RecentMore) -eq "$idR1,$idR2,$idR3,$idR4" -and $rcPool0.RecentSig -like '20|*'
Check 'recent: with the pool, 20 built - overlay.recent of them Recent, the rest RecentMore - split again as the count changes with nothing read; 0 too' (
    $poolA -and $poolB -and $poolC -and $poolD) "$poolA $poolB $poolC $poolD / $(& $rcIds $rcPool.Recent) | $(& $rcIds $rcPool.RecentMore) / $($rcPool0.RecentSig)"
Check 'recent: without the pool, no more past overlay.recent' (-not @($rcCap.RecentMore).Count -and -not @($rcOff.RecentMore).Count -and @($rcCap.Recent).Count -eq 2) ''
# a slice spent before any transcript is read - by the listing, say: each
# build still reads one, and the next pass goes on at once from the same
# listing, until the list is whole
$script:ChatOverlaySliceMs = -1
$rcCut = New-ChatOverlayContext $rcHome
$readsCut = $script:ChatOverlayRecentReads
$listsCut = $script:ChatOverlayRecentLists
Update-ChatOverlayRecent $rcCut @($idRLive)
$cutShort = (@($rcCut.Recent | ForEach-Object { $_.sessionId }) -join ',') -eq $idR1 -and $rcCut.RecentAt -eq [datetime]::MinValue -and
    $script:ChatOverlayRecentReads - $readsCut -eq 1
$cutPasses = 1
while ($rcCut.RecentAt -eq [datetime]::MinValue -and $cutPasses -lt 20) { Update-ChatOverlayRecent $rcCut @($idRLive); $cutPasses++ }
$script:ChatOverlaySliceMs = 60000
$cutOn = (@($rcCut.Recent | ForEach-Object { $_.sessionId }) -join ',') -eq "$idR1,$idR2,$idR3,$idR4" -and $script:ChatOverlayRecentLists - $listsCut -eq 1 -and
    $cutPasses -eq $script:ChatOverlayRecentReads - $readsCut
Check 'recent: a build past its slice stops with one transcript read, and each pass goes on from the same listing' ($cutShort -and $cutOn) (
    "$cutShort $cutOn passes $cutPasses reads $($script:ChatOverlayRecentReads - $readsCut) lists $($script:ChatOverlayRecentLists - $listsCut) / " + (@($rcCut.Recent | ForEach-Object { $_.sessionId }) -join ','))
# a chat's folder deleted after it was read: out at the first build once
# what was known of it is old, and back once the folder is made again -
# neither reading the transcript again. Within that time a folder is asked
# no more: every build had asked every one, on the panel's thread.
$rcLater = Join-Path $sb 'projLater'
$null = New-Item -ItemType Directory -Path $rcLater -Force
$idRL = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b12'
$pRL = New-RecentChat $idRL @((RcUser 'its folder goes later' '' (',"cwd":' + (ConvertTo-Json $rcLater))), (OvReply)) 0.8
$script:FolderAsks = [System.Collections.Generic.List[string]]::new()
$script:ChatOverlayFolderSeam = { param($p) $script:FolderAsks.Add($p); Test-Path -LiteralPath $p -PathType Container }
$fT0 = Get-Date
$ttl = $script:ChatOverlayFolderTtlSeconds
$rcF = New-ChatOverlayContext $rcHome
Update-ChatOverlayRecent $rcF @($idRLive) $fT0
$fIn = @($rcF.Recent)[0].sessionId -eq $idRL
$asks0 = $script:FolderAsks.Count
$readsF = $script:ChatOverlayRecentReads
Remove-Item -LiteralPath $rcLater -Recurse -Force
$rcF.RecentAt = [datetime]::MinValue
Update-ChatOverlayRecent $rcF @($idRLive) $fT0.AddSeconds(30)
$fHeld = @($rcF.Recent)[0].sessionId -eq $idRL -and $script:FolderAsks.Count -eq $asks0
$rcF.RecentAt = [datetime]::MinValue
Update-ChatOverlayRecent $rcF @($idRLive) $fT0.AddSeconds($ttl + 1)
$fOut = -not @($rcF.Recent | Where-Object { $_.sessionId -eq $idRL }).Count -and @($rcF.Recent).Count -eq 4 -and $script:FolderAsks.Count -gt $asks0
$null = New-Item -ItemType Directory -Path $rcLater -Force
$rcF.RecentAt = [datetime]::MinValue
Update-ChatOverlayRecent $rcF @($idRLive) $fT0.AddSeconds(2 * $ttl + 2)
$fBack = @($rcF.Recent)[0].sessionId -eq $idRL -and $script:ChatOverlayRecentReads -eq $readsF
Check 'recent: a folder asked once in a few minutes; one deleted since goes once that is up, and comes back with the folder' ($fIn -and $fHeld -and $fOut -and $fBack) "$fIn $fHeld $fOut $fBack asks $asks0/$($script:FolderAsks.Count)"
Remove-Item -LiteralPath $pRL, $rcLater -Recurse -Force
# a folder on another machine - a UNC path, a mapped network drive - is
# never asked on the panel's thread: taken as there, Show-ChatFresh says if
# it is not. Nor is a folder asked past the slice, where a read would stop.
$idRU = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b13'
$idRQ = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b14'
$pRU = New-RecentChat $idRU @((RcUser 'on a share' '' (',"cwd":' + (ConvertTo-Json '\\nas\share\projU'))), (OvReply)) 0.7
$pRQ = New-RecentChat $idRQ @((RcUser 'on a mapped drive' '' (',"cwd":' + (ConvertTo-Json 'Q:\projQ'))), (OvReply)) 0.75
$script:ChatOverlayNetDriveSeam = { param($l) $l -eq 'Q' }
$script:FolderAsks.Clear()
$rcU = New-ChatOverlayContext $rcHome
Update-ChatOverlayRecent $rcU @($idRLive)
$uIds = @($rcU.Recent | ForEach-Object { $_.sessionId })
$netOk = $uIds[0] -eq $idRU -and $uIds[1] -eq $idRQ -and -not @($script:FolderAsks | Where-Object { $_ -like '\\*' -or $_ -like 'Q:*' }).Count -and
    (Test-ChatOverlayNetworkPath '//nas/share') -and -not (Test-ChatOverlayNetworkPath 'C:\x') -and -not (Test-ChatOverlayNetworkPath '/Users/x')
# the slice spent: each build asks one folder or reads one transcript, and
# the next goes on - the folders' asks counted as reads are
$script:ChatOverlaySliceMs = -1
$rcS = New-ChatOverlayContext $rcHome
foreach ($f in @($rcU.RecentCache.Keys)) { $rcS.RecentCache[$f] = $rcU.RecentCache[$f] }
Update-ChatOverlayRecent $rcS @($idRLive)
$sliceAsk = $rcS.Folders -and $rcS.Folders.Count -eq 1 -and @($rcS.Recent).Count -eq 1 -and $rcS.RecentAt -eq [datetime]::MinValue
$sPasses = 1
while ($rcS.RecentAt -eq [datetime]::MinValue -and $sPasses -lt 20) { Update-ChatOverlayRecent $rcS @($idRLive); $sPasses++ }
$sliceAsk = $sliceAsk -and @($rcS.Recent).Count -eq 5 -and $sPasses -eq 4
$script:ChatOverlaySliceMs = 60000
Remove-Item -LiteralPath $pRU, $pRQ -Force
$script:ChatOverlayNetDriveSeam = $null
$script:ChatOverlayFolderSeam = $null
Check 'recent: a folder on a share or a mapped network drive never asked, and taken as there; folder asks counted against the slice' ($netOk -and $sliceAsk) "$netOk $sliceAsk / $($uIds -join ',') / $($script:FolderAsks -join ',')"
# a build's time in the log only a quarter second past its slice, not past
# 250 ms: one that spends its slice is past it as it stops, so every start
# had a line. A folder that held one there still has it said, and a whole
# build - cyberdeck -Print's, the phone board's - has no slice: 250 ms.
# The first folder asked holds each build; the slice is 400 ms, so the one
# that spent it has 200 ms to spare on a busy PC before it is logged.
$tkLog = Join-Path $script:ChatqLogDir 'overlay.log'
$tkLines = { @(if (Test-Path -LiteralPath $tkLog) { [System.IO.File]::ReadAllLines($tkLog, $utf8) | Where-Object { $_ -like '*the recent list: reading the transcripts and asking after their folders took over*' } }).Count }
$tkRun = {
    param([int]$HoldMs, [bool]$Whole)
    foreach ($k in @($script:ChatOverlayLogSeen.Keys)) { if ($k -like 'the recent list: reading*') { $script:ChatOverlayLogSeen.Remove($k) } }
    $script:TkAsks = 0
    $script:TkHold = $HoldMs
    $n0 = & $tkLines
    $c = New-ChatOverlayContext $rcHome
    $c.RecentWhole = $Whole
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    Update-ChatOverlayRecent $c @($idRLive)
    [pscustomobject]@{ Ms = $sw.ElapsedMilliseconds; Lines = (& $tkLines) - $n0; Cut = $c.RecentAt -eq [datetime]::MinValue }
}
$script:ChatOverlayFolderSeam = { param($p) if (-not $script:TkAsks++) { Start-Sleep -Milliseconds $script:TkHold }; Test-Path -LiteralPath $p -PathType Container }
$script:ChatOverlaySliceMs = 400
$tkSpent = & $tkRun 450 $false   # past its slice as it stops, not 250 ms past it
$tkHeld = & $tkRun 900 $false    # held 500 ms past it
$tkWhole = & $tkRun 300 $true
$script:ChatOverlaySliceMs = 60000
$script:ChatOverlayFolderSeam = $null
Check 'recent: a build''s time logged only a quarter second past its slice - one that spent its slice is not, past 250 ms; one a folder held there is - and a whole build''s past 250 ms' (
    $tkSpent.Cut -and $tkSpent.Ms -gt 250 -and $tkSpent.Lines -eq 0 -and $tkHeld.Cut -and $tkHeld.Lines -eq 1 -and -not $tkWhole.Cut -and $tkWhole.Lines -eq 1) (
    @($tkSpent, $tkHeld, $tkWhole | ForEach-Object { "cut $($_.Cut) $($_.Ms) ms lines $($_.Lines)" }) -join ' / ')
# in the snapshot, beside the rows: a chat just closed at its head, and no open one
$idRS = '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b11'
$slugO = Join-Path (Join-Path $claudeHome 'projects') (Get-Slug $projO)
$cwdO = ',"cwd":' + (ConvertTo-Json $projO)
$null = New-RecentChat $idRS @((RcUser 'closed ask' '' $cwdO), (OvReply), (OvTitle 'Closed a moment ago')) 0 $slugO
$ctx.RecentAt = [datetime]::MinValue
$ctx.RecentListAt = [datetime]::MinValue
$snapR = Invoke-ChatOverlayCycle $ctx -Peek
$openIds = @($snapR.rows | ForEach-Object { [string]$_.sessionId })
Check 'the snapshot carries recent beside rows, not in them - its head the chat just closed, none that is open - and the view key has it' (
    @($snapR.recent)[0].sessionId -eq $idRS -and @($snapR.recent)[0].stateText -eq 'now' -and -not @($snapR.rows | Where-Object { $_.kind -eq 'recent' }).Count -and
    -not @($snapR.recent | Where-Object { $openIds -contains $_.sessionId }).Count -and $ctx.ViewSig -like "*`"recent`":*$idRS*") (@($snapR.recent | ForEach-Object { "$($_.sessionId) $($_.stateText)" }) -join ' | ')
$prR = (@(Write-ChatOverlayPrint 6>&1 | ForEach-Object { "$_" }) -join '')
Check '-Print lists them under the rows, as Recent' ($prR -like '*Recent*- projO  Closed a moment ago*') $prR
# -Print is one pass with nothing drawn meanwhile: its Recent build keeps to
# no slice, so the whole count is listed where a panel's pass stops at one
$pS2 = New-RecentChat '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b15' @((RcUser 'closed two' '' $cwdO), (OvReply), (OvTitle 'Closed second')) 0 $slugO
$pS3 = New-RecentChat '0b0b0b0b-0b0b-40b0-80b0-0b0b0b0b0b16' @((RcUser 'closed three' '' $cwdO), (OvReply), (OvTitle 'Closed third')) 0 $slugO
$script:ChatOverlaySliceMs = -1
$prW = (@(Write-ChatOverlayPrint 6>&1 | ForEach-Object { "$_" }) -join '')
$script:ChatOverlaySliceMs = 60000
Remove-Item -LiteralPath $pS2, $pS3 -Force
Check '-Print lists the whole Recent count, past the slice a panel''s pass keeps to' (
    $prW -like '*Closed second*' -and $prW -like '*Closed third*' -and $prW -like '*Closed a moment ago*') $prW
# the Windows panel's pass (RecentPool): recentMore beside recent in the
# snapshot, each aged as Recent's are
$ctx.RecentPool = $true
$recentWas = $ctx.Config.recent
$ctx.Config.recent = 1
$ctx.RecentAt = [datetime]::MinValue
$ctx.RecentListAt = [datetime]::MinValue
$snapP = Invoke-ChatOverlayCycle $ctx -Peek
Check 'the snapshot carries recentMore beside recent - the pool past overlay.recent, each aged as Recent''s are' (
    @($snapP.recent).Count -eq 1 -and @($snapP.recent)[0].sessionId -eq $idRS -and @($snapP.recentMore).Count -ge 1 -and @($snapP.recentMore).Count -le 19 -and
    -not @($snapP.recentMore | Where-Object { -not $_.stateText -or $_.sessionId -eq $idRS }).Count -and $ctx.ViewSig -like '*"recentMore":*') (
    @(@($snapP.recent) + @($snapP.recentMore) | ForEach-Object { "$($_.sessionId) $($_.stateText)" }) -join ' | ')
# a VS Code tab with no process (extension.js writeTabs): a row of the pass,
# its title from its transcript, and out of Recent at once
$null = New-Item -ItemType Directory -Path $script:ChatOverlayOpenTabsDir -Force
Write-OtFile $PID $otStart @([ordered]@{ sessionId = $idRS; cwd = $projO; label = 'tab label only' }) $script:ChatOverlayOpenTabsDir
$ctx.TabsAt = [datetime]::MinValue
$snapT = Invoke-ChatOverlayCycle $ctx -Peek
$tabRow = @($snapT.rows | Where-Object { $_.key -eq "s:$idRS" })[0]
Check 'a VS Code tab with no process: a row of the pass, titled from its transcript, with no pids - and out of Recent at once' (
    $tabRow -and $tabRow.tab -and $tabRow.status -eq 'idle' -and $tabRow.where -eq 'vscode' -and $tabRow.title -eq 'Closed a moment ago' -and @($tabRow.pids).Count -eq 0 -and
    $tabRow.project -eq 'projO' -and -not @(@($snapT.recent) + @($snapT.recentMore) | Where-Object { $_.sessionId -eq $idRS }).Count) (
    "$($tabRow | ConvertTo-Json -Compress -Depth 4) / $(@(@($snapT.recent) + @($snapT.recentMore) | ForEach-Object { $_.sessionId }) -join ',')")
# a Codex job's watch tab beside it: a row of the pass with no transcript
# looked for - no text kept, nothing marked missing - and idle in the job's words
$idCx = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0e01'
Write-OtFile $PID $otStart @([ordered]@{ sessionId = $idRS; cwd = $projO; label = 'tab label only' },
    [ordered]@{ sessionId = $idCx; cwd = $projO; label = 'codex tab'; provider = 'codex'; job = 'cxjob1'; state = 'failed'; title = 'Codex job title'; endedAt = ([DateTimeOffset]::UtcNow.AddMinutes(-4).ToUnixTimeMilliseconds()) }) $script:ChatOverlayOpenTabsDir
$ctx.TabsAt = [datetime]::MinValue
$snapCx = Invoke-ChatOverlayCycle $ctx -Peek
$cxRow = @($snapCx.rows | Where-Object { $_.key -eq "s:$idCx" })[0]
Check 'a Codex job''s watch tab in the pass: a row with its title and the job''s word, no transcript read for it - no text, no missing mark, and the Claude tab beside it unchanged' (
    $cxRow -and $cxRow.provider -eq 'codex' -and $cxRow.tab -and $cxRow.title -eq 'Codex job title' -and $cxRow.watchJob -eq 'cxjob1' -and $cxRow.ended -eq 'failed' -and
    $cxRow.stateText -match '^failed \d+m$' -and -not $ctx.Text.ContainsKey($idCx) -and -not $ctx.Missing.ContainsKey($idCx) -and
    @($snapCx.rows | Where-Object { $_.key -eq "s:$idRS" }).Count -eq 1) ($cxRow | ConvertTo-Json -Compress -Depth 4)
# the panel in a process of its own (Events set) is told the folders too,
# as ui.windows beside ui.tabs - a window with no tab at all among them
Write-OtFile $PID $otStart @() $script:ChatOverlayOpenTabsDir @($projO, 'C:\no\chat')
$ctx.Events = [System.Collections.Generic.List[object]]::new()
$ctx.TabsAt = [datetime]::MinValue
$snapW = Invoke-ChatOverlayCycle $ctx -Peek
$ctx.Events = $null
Check 'ui.windows: every folder an open window holds, tab or none - always a list' (
    $snapW.ui.windows -is [array] -and @($snapW.ui.windows).Count -eq 2 -and $snapW.ui.windows[0].window -eq 'projT' -and $snapW.ui.windows[0].cwd -eq $projO -and
    $snapW.ui.windows[1].cwd -eq 'C:\no\chat' -and $snapW.ui.tabs -is [array] -and @($snapW.ui.tabs).Count -eq 0) ($snapW.ui | ConvertTo-Json -Compress -Depth 4)
Remove-Item -LiteralPath (Join-Path $script:ChatOverlayOpenTabsDir "$PID.json") -Force
$ctx.TabsAt = [datetime]::MinValue
$ctx.RecentPool = $false
$ctx.Config.recent = $recentWas
$snapG = Invoke-ChatOverlayCycle $ctx -Peek
Check 'the tab closed: its row goes and the chat is back in Recent; the pool off, no recentMore' (
    -not @($snapG.rows | Where-Object { $_.sessionId -eq $idRS }).Count -and @($snapG.recent)[0].sessionId -eq $idRS -and -not @($snapG.recentMore).Count -and
    -not $ctx.Text.ContainsKey($idRS)) (@($snapG.recent | ForEach-Object { $_.sessionId }) -join ',')
# the macOS panel's collector: no Recent built - nothing there draws it -
# while -Print, from a context of its own, still has it (just above)
$cMac = New-ChatOverlayContext
$cMac.WantRecent = $false
$readsMac = $script:ChatOverlayRecentReads
$listsMac = $script:ChatOverlayRecentLists
$snapMac = Invoke-ChatOverlayCycle $cMac -Peek
$macHost = (Get-Command Start-ChatOverlayMacHost).Definition -match '\$ctx\.WantRecent = \$false'
Check 'the macOS collector builds no Recent: nothing listed or read, none in its snapshot' (
    $macHost -and -not @($snapMac.recent).Count -and $script:ChatOverlayRecentReads -eq $readsMac -and $script:ChatOverlayRecentLists -eq $listsMac) "$macHost $(@($snapMac.recent).Count)"
$script:ChatOverlaySliceMs = $sliceWas
# an open chat nothing has titled shows its first real prompt - read line by
# line, where every line had been read as one and none taken
$idUT = '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0a11'
$null = New-OverlayChat $idUT @((OvUser '<command-name>/clear</command-name>'), (OvUser 'untitled first ask'), (OvReply), (OvUser 'a later ask'), (OvReply))
$cxUT = New-ChatOverlayContext
Update-ChatOverlayText $cxUT ([pscustomobject]@{ SessionId = $idUT; Cwd = $projO })
Check 'an open chat nothing has titled shows its first real prompt, past a noisy one' ($cxUT.Text[$idUT].First -eq 'untitled first ask') "$($cxUT.Text[$idUT].First)"
# -Recent: kept, said, out of range refused, a running panel told
$rcSaid = @(cyberdeck -Recent 10 6>&1 | ForEach-Object { "$_" })
$rcSet = (Get-ChatOverlayConfig).recent
cyberdeck -Recent 21 *> $null
cyberdeck -Recent -1 *> $null
$rcKept = (Get-ChatOverlayConfig).recent
$rcOffSaid = @(cyberdeck -Recent 0 6>&1 | ForEach-Object { "$_" })
$cmdsR = Get-OvToldCommands { cyberdeck -Recent 5 }
Set-ChatOverlayConfig @{ recent = 50 }
$rcHeld = (Get-ChatOverlayConfig).recent
Set-ChatOverlayConfig @{ recent = 5 }
Check '-Recent: 5 unless set, kept and said, 0 is off; out of range refused, and held to 0 to 20 in config.json; a running panel told' (
    $rcSet -eq 10 -and ($rcSaid -join '|') -like '*recent chats: the newest 10 not open*' -and $rcKept -eq 10 -and ($rcOffSaid -join '|') -like '*recent chats: off*' -and
    $cmdsR -match ' reload\n' -and (Get-ChatOverlayConfig).recent -eq 5 -and $rcHeld -eq 20) "$rcSet $rcKept $rcHeld / $($rcSaid -join '|') / $($rcOffSaid -join '|')"

# unread: a chat that finished a turn since it was last opened
$uA = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c01'
$uB = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c02'
$uD = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c03'
$uE = { param($sid, $st) [pscustomobject]@{ SessionId = $sid; Pid = 1; Status = $st; Cwd = $projO; StatusUpdatedAt = 1 } }
$cu8 = New-ChatOverlayContext
Update-ChatOverlayUnread $cu8 @((& $uE $uA 'busy'), (& $uE $uB 'busy'), (& $uE $uD 'waiting'))
$u1 = @($cu8.Unread.Keys).Count
Update-ChatOverlayUnread $cu8 @((& $uE $uA 'idle'), (& $uE $uB 'idle'), (& $uE $uD 'idle'))
$u2 = (@($cu8.Unread.Keys | Sort-Object) -join ',')
$uT = @{}
foreach ($k in $uA, $uB, $uD) { $uT[$k] = @{ Path = 'x'; AiTitle = "t $k" } }
$uR = @(Get-ChatOverlayRows -Sessions @((& $uE $uA 'idle'), (& $uE $uB 'idle')) -Texts $uT -Unread $cu8.Unread)
$uRowsOk = @($uR | Where-Object { $_.unread }).Count -eq 2 -and -not @(Get-ChatOverlayRows -Sessions @((& $uE $uA 'idle')) -Texts $uT)[0].unread
Check 'unread: working or waiting to idle marks a chat, and its row carries it; idle all along does not' (
    $u1 -eq 0 -and $u2 -eq (@($uA, $uB, $uD | Sort-Object) -join ',') -and $uRowsOk) "$u1 / $u2 / $uRowsOk"
Check 'the tray for a run''s live view asked for (16), and a print-mode run no job is (15) as before' (
    (Get-ChatOverlayOpenBalloon 16) -eq 'A queued prompt is running in that chat - its live view opens in VS Code.' -and
    (Get-ChatOverlayOpenBalloon 15) -eq 'A queued prompt is running in that chat - open it once it finishes.') "$(Get-ChatOverlayOpenBalloon 16)"
# The open's end brings the chat's VS Code window to the front: picked from
# VS Code's windows by title - its folder's name, or for a window with other
# folders the name its tab file gives - and only ever one. Every window call
# below is a stand-in, a desktop of handles; none here is real.
$fw = { param($h, $t) [pscustomobject]@{ Handle = [int64]$h; Title = $t } }
$fwA = & $fw 11 'notes.md - projO - Visual Studio Code'
$fwP = & $fw 12 'a.ps1 - projP - Work - Visual Studio Code'
$fwW = & $fw 13 'x - team (Workspace) - Visual Studio Code'
$fwO = & $fw 14 'other - Visual Studio Code'
$fwA2 = & $fw 15 'b.md - projO - Visual Studio Code'
$projP = Join-Path $work 'projP'
$selH = { param($w) if ($w) { [string]$w.Handle } else { '-' } }
$sel = @(
    (& $selH (Select-ChatCodeWindow -Cwd $projO -Windows @($fwO, $fwA, $fwW)))
    (& $selH (Select-ChatCodeWindow -Cwd $projP -Windows @($fwP, $fwA) -Profiles @('Work')))
    (& $selH (Select-ChatCodeWindow -Cwd $projP -Windows @($fwP, $fwA)))
    (& $selH (Select-ChatCodeWindow -Cwd $projO -Windows @($fwA, $fwA2)))
    (& $selH (Select-ChatCodeWindow -Cwd $projO -Windows @($fwA, $fwW) -Name 'team'))
    (& $selH (Select-ChatCodeWindow -Cwd $projO -Windows @($fwA) -Name 'team'))
    (& $selH (Select-ChatCodeWindow -Cwd $projO -Windows @($fwO, $fwW)))
    (& $selH (Select-ChatCodeWindow -Cwd '' -Windows @($fwA)))) -join ','
Check 'to the front: the one VS Code window on the chat''s folder, a profile''s name taken off; by its tab''s window name for one with other folders; two on folders of one name, or none, is none' (
    $sel -eq '11,12,-,-,13,-,-,-') $sel
$planT = @(foreach ($c in 0, 10, 15, 16, 20, 21, 25, 26, 30, 40, 41, 42, 43, 50, 1, -1) {
        $pl = Get-ChatOverlayRaisePlan $c
        if ($pl) { "$c=$($pl.By)/$($pl.Seconds)/$($pl.Words)" } else { "$c=-" }
    }) -join ' '
Check 'to the front: only the ends that showed the chat ask for its window - 15, 20, 30, 50 and a crash never; 25 and 26 by their tab''s name; 40-43 only a window there now; in front, each says what it did' (
    $planT -eq '0=folder/5/0 10=folder/5/10 15=- 16=folder/5/16 20=- 21=folder/5/21 25=name/0/0 26=name/0/21 30=- 40=folder/0/0 41=folder/0/0 42=folder/0/21 43=folder/0/21 50=- 1=- -1=-') $planT
$cu8.Unread.Remove($uA)
Update-ChatOverlayUnread $cu8 @((& $uE $uA 'idle'), (& $uE $uB 'busy'), (& $uE $uD 'idle'))
$uBusy = -not $cu8.Unread.ContainsKey($uA) -and -not $cu8.Unread.ContainsKey($uB) -and $cu8.Unread.ContainsKey($uD)
Update-ChatOverlayUnread $cu8 @((& $uE $uA 'idle'), (& $uE $uB 'busy'))
$uGone = @($cu8.Unread.Keys).Count -eq 0
Check 'unread: cleared by working again, and by its session going' ($uBusy -and $uGone) "$uBusy $uGone"
# not the chat in front as it finishes: its claude's chain of parents - the
# VS Code window's extension host, then the Code.exe that owns the window;
# a terminal's shell, then what draws it - against the window in front,
# walked in one process snapshot a pass, taken only as a chat goes idle and
# a chain is not known yet
$uV = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c04'
$uW = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c05'
$uX = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c06'
$uY = '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0c07'
$uF = { param($sid, $procId, $st) [pscustomobject]@{ SessionId = $sid; Pid = $procId; ProcStart = 1; Status = $st; Cwd = $projO; StatusUpdatedAt = 1 } }
# as Win32_Process has them: names with .exe, Explorer's in its own case
$tP = { param($id, $par, $name, $start = $null) [pscustomobject]@{ ProcessId = $id; ParentProcessId = $par; Name = $name; CreationDate = $start } }
$tAt = [datetime]'2026-01-01T10:00:00'
$script:ProcList = @(
    (& $tP 71 72 'claude.exe'), (& $tP 72 73 'Code.exe'), (& $tP 73 74 'Code.exe'), (& $tP 74 4 'pwsh.exe')
    (& $tP 81 82 'claude.exe'), (& $tP 82 83 'pwsh.exe'), (& $tP 83 84 'WindowsTerminal.exe'), (& $tP 84 4 'Explorer.EXE')
    # five hops up to what draws it: three was one short
    (& $tP 91 92 'claude.exe'), (& $tP 92 93 'node.exe'), (& $tP 93 94 'bash.exe'), (& $tP 94 95 'bash.exe'), (& $tP 95 96 'tmux.exe')
    (& $tP 96 97 'wsl.exe'), (& $tP 97 4 'WindowsTerminal.exe')
    # a parent younger than its child: its pid used again
    (& $tP 101 102 'claude.exe' $tAt), (& $tP 102 4 'pwsh.exe' $tAt.AddHours(1))
)
$script:TableAsks = [System.Collections.Generic.List[int]]::new()
$script:TableFail = $false
$script:TableSlowMs = 0
$script:ChatProcessTableSeam = {
    $script:TableAsks.Add(1)
    if ($script:TableSlowMs) { Start-Sleep -Milliseconds $script:TableSlowMs }
    if ($script:TableFail) { $null } else { $script:ProcList }
}
# no lookup one at a time any more: the old way's seam fails the test if asked
$script:ChatParentSeam = { param($e) $script:TableAsks.Add(100); $null }
$fg = 73
$script:ChatForegroundSeam = { $fg }
$all4 = { param($v, $w, $x, $y) @((& $uF $uV 71 $v), (& $uF $uW 81 $w), (& $uF $uX 91 $x), (& $uF $uY 101 $y)) }
$cf = New-ChatOverlayContext
Update-ChatOverlayUnread $cf (& $all4 'busy' 'busy' 'busy' 'busy')
$fAsk0 = $script:TableAsks.Count
Update-ChatOverlayUnread $cf (& $all4 'idle' 'idle' 'idle' 'idle')
$fVs = -not $cf.Unread.ContainsKey($uV) -and $cf.Unread.ContainsKey($uW) -and $cf.Unread.ContainsKey($uX) -and $cf.Unread.ContainsKey($uY)
$fChains = ($cf.Chains.Values | ForEach-Object { $_ -join '>' } | Sort-Object) -join ' '
# four chains wanted, one snapshot taken
$fAsk1 = $script:TableAsks.Count
# again, with the terminal in front: nothing looked up twice
$fg = 83
Update-ChatOverlayUnread $cf (& $all4 'waiting' 'busy' 'busy' 'busy')
Update-ChatOverlayUnread $cf (& $all4 'idle' 'idle' 'idle' 'idle')
$fTerm = $cf.Unread.ContainsKey($uV) -and -not $cf.Unread.ContainsKey($uW) -and $script:TableAsks.Count -eq $fAsk1
# the window five hops up in front
$fg = 96
Update-ChatOverlayUnread $cf (& $all4 'idle' 'idle' 'busy' 'idle')
Update-ChatOverlayUnread $cf (& $all4 'idle' 'idle' 'idle' 'idle')
$fFive = -not $cf.Unread.ContainsKey($uX) -and $script:TableAsks.Count -eq $fAsk1
# nothing known in front: marked, as before this was asked; a process gone
# takes its chain with it
$fg = 0
Update-ChatOverlayUnread $cf (& $all4 'busy' 'busy' 'busy' 'busy')
Update-ChatOverlayUnread $cf (& $all4 'idle' 'idle' 'idle' 'idle')
$fNone = @($cf.Unread.Keys).Count -eq 4 -and $script:TableAsks.Count -eq $fAsk1
Update-ChatOverlayUnread $cf @((& $uF $uV 71 'idle'))
$fPruned = @($cf.Chains.Keys).Count -eq 1
# a snapshot that failed: marked, the chain not kept, and asked again the
# next time - where a chain cut short by it had been kept for good
$fg = 73
$script:TableFail = $true
$cg = New-ChatOverlayContext
$gAsk = $script:TableAsks.Count
Update-ChatOverlayUnread $cg @((& $uF $uV 71 'busy'))
Update-ChatOverlayUnread $cg @((& $uF $uV 71 'idle'))
$gFail = $cg.Unread.ContainsKey($uV) -and @($cg.Chains.Keys).Count -eq 0
$script:TableFail = $false
Update-ChatOverlayUnread $cg @((& $uF $uV 71 'busy'))
Update-ChatOverlayUnread $cg @((& $uF $uV 71 'idle'))
$gFail = $gFail -and -not $cg.Unread.ContainsKey($uV) -and @($cg.Chains.Keys).Count -eq 1 -and $script:TableAsks.Count -eq $gAsk + 2
# a slow snapshot is logged, its time rounded down to a quarter second
$script:TableSlowMs = 300
$ch = New-ChatOverlayContext
Update-ChatOverlayUnread $ch @((& $uF $uV 71 'busy'))
Update-ChatOverlayUnread $ch @((& $uF $uV 71 'idle'))
$script:TableSlowMs = 0
$slowLog = [System.IO.File]::ReadAllText((Join-Path $script:ChatqLogDir 'overlay.log'), $utf8)
$slowM = [regex]::Match($slowLog, 'the unread check: listing the processes took over (\d+) ms')
$fSlow = $slowM.Success -and [int]$slowM.Groups[1].Value -ge 250 -and [int]$slowM.Groups[1].Value % 250 -eq 0
$script:ChatProcessTableSeam = $null
$script:ChatParentSeam = $script:SeamsAtStart.Parent
$script:ChatForegroundSeam = { 0 }
Check 'unread: not for a chat whose window is in front as it finishes - VS Code by its window''s Code.exe, a terminal by what draws it, five hops up' (
    $fAsk0 -eq 0 -and $fVs -and $fChains -eq '101 71>72>73 81>82>83 91>92>93>94>95>96' -and $fAsk1 -eq 1 -and $fTerm -and $fFive -and $fNone -and $fPruned) "$fAsk0 $fVs '$fChains' $fAsk1 $fTerm $fFive $fNone $fPruned"
Check 'unread: a chain not kept when its snapshot failed, and a slow snapshot logged in overlay.log' ($gFail -and $fSlow) "$gFail $fSlow '$($slowM.Value)'"
# cyberdeck -Console from a shell: the overlay's own pid (overlay.pid) let
# take the foreground first, none when the file is missing or no pid, and
# the verb sent only after the grant
$cgPidWas = $script:ChatOverlayPidPath
$cgSeamWas = $script:ChatForegroundGrantSeam
$script:ChatOverlayPidPath = Join-Path $script:ChatqData 'cg-overlay.pid'
$script:CgAsked = [System.Collections.Generic.List[int]]::new()
$script:ChatForegroundGrantSeam = { param($t) $script:CgAsked.Add($t); $true }
$cgNone = Grant-ChatOverlayHostFront
[System.IO.File]::WriteAllText($script:ChatOverlayPidPath, "not a pid`n")
$cgJunk = Grant-ChatOverlayHostFront
[System.IO.File]::WriteAllText($script:ChatOverlayPidPath, "4242`n")
$cgGot = Grant-ChatOverlayHostFront
$script:ChatForegroundGrantSeam = { param($t) $script:CgAsked.Add($t); $false }
$cgRefused = Grant-ChatOverlayHostFront
$cgSrc = (Get-Command cyberdeck).Definition
Remove-Item -LiteralPath $script:ChatOverlayPidPath -Force -EA SilentlyContinue
$script:ChatOverlayPidPath = $cgPidWas
$script:ChatForegroundGrantSeam = $cgSeamWas
Check 'cyberdeck -Console: the overlay''s pid let take the foreground before the verb is sent, none for no or a bad pid file' (
    $cgNone -eq 0 -and $cgJunk -eq 0 -and $cgGot -eq 4242 -and $cgRefused -eq 0 -and ($script:CgAsked -join ',') -eq '4242,4242' -and
    $cgSrc -match "Grant-ChatOverlayHostFront\);\s*Send-ChatOverlayCommand 'console'") "$cgNone $cgJunk $cgGot $cgRefused '$($script:CgAsked -join ',')'"
# and with no seam, as for real: Windows' own list, not the Win32_Process
# query it stands in for - this process in it with its name, parent and
# start, as Get-Process and that query have them
$ptReal = Get-ChatProcessTable
$ptMe = if ($ptReal) { $ptReal[$PID] } else { $null }
$ptGp = Get-Process -Id $PID
$ptCim = Get-CimInstance -ClassName Win32_Process -Filter "ProcessId = $PID"
# the list itself, so a table that came from the query instead fails here
$ptNat = if ('ChatProcTable' -as [type]) { @([ChatProcTable]::List()) } else { @() }
$ptNatMe = @($ptNat | Where-Object { $_ -and $_.ProcessId -eq $PID -and $_.ParentProcessId -eq [int]$ptCim.ParentProcessId })
Check 'the process table: Windows'' own list - this process in it by its name, parent and start, as Get-Process and Win32_Process have them' (
    $ptNat.Count -gt 10 -and $ptNatMe.Count -eq 1 -and $ptReal.Count -gt 10 -and $ptMe -and $ptMe.Name -eq $ptGp.ProcessName -and $ptMe.Parent -eq [int]$ptCim.ParentProcessId -and
    $ptMe.Start -is [datetime] -and [Math]::Abs(($ptMe.Start - $ptGp.StartTime).TotalSeconds) -lt 1) "$($ptNat.Count) $($ptNatMe.Count) $(if ($ptReal) { $ptReal.Count }) $($ptMe | ConvertTo-Json -Compress)"
# through a pass: counted
$ctx.LastStatus[$idO3] = 'busy'
$snapU = Invoke-ChatOverlayCycle $ctx -Peek
Check 'a pass counts the unread, its row marked' (
    $snapU.counts.unread -eq 1 -and @($snapU.rows | Where-Object { $_.sessionId -eq $idO3 -and $_.kind -eq 'session' })[0].unread) "$($snapU.counts.unread)"
$ctx.Unread.Clear()
# off Windows - the macOS panel's collector - no chat is marked: no chip
# there clears a dot, and no window in front spares one
$winWas = $script:ChatqIsWindows
$script:ChatqIsWindows = $false
try { $cOff = New-ChatOverlayContext } finally { $script:ChatqIsWindows = $winWas }
$cOff.LastStatus[$idO3] = 'busy'
$snapOff = Invoke-ChatOverlayCycle $cOff -Peek
Check 'unread: none off Windows - the pass skips it, nothing counted or marked' (
    -not $cOff.WantUnread -and $ctx.WantUnread -and [int]$snapOff.counts.unread -eq 0 -and -not @($snapOff.rows | Where-Object { $_.unread }).Count -and
    -not @($cOff.Unread.Keys).Count) "$($cOff.WantUnread) $($snapOff.counts.unread)"

# The compaction itself, on a heap like the one a start leaves: big buffers
# freed between ones still held, which a collection never moves. What was
# freed is given back, and the log says how much. In a process of its own,
# its heap the test's alone.
$heapTest = @"
$staLoad
`$log = Join-Path `$script:ChatqLogDir 'overlay.log'
`$said = { @(if (Test-Path -LiteralPath `$log) { [System.IO.File]::ReadAllLines(`$log) | Where-Object { `$_ -match '  the heap compacted in \d+ ms: private \d+ MB, then \d+, the heap \d+`$' } }).Count }
`$n0 = & `$said
`$held = [System.Collections.Generic.List[object]]::new()
`$gone = [System.Collections.Generic.List[object]]::new()
foreach (`$i in 1..64) { `$gone.Add([byte[]]::new(1MB)); `$held.Add([byte[]]::new(100KB)) }
`$gone.Clear()
try { throw 'kept in `$Error' } catch {}
`$errs = `$global:Error.Count
[System.GC]::Collect()
`$p = [System.Diagnostics.Process]::GetCurrentProcess()
`$was = `$p.PrivateMemorySize64
# what it gives back is the private MB after, alone: the figure
# Update-ChatOverlayRestartDue weighs
`$back = @(Invoke-ChatOverlayHeapCompact)
`$p.Refresh()
`$drop = [Math]::Round((`$was - `$p.PrivateMemorySize64) / 1MB)
`$n1 = & `$said
`$mine = `$back.Count -eq 1 -and `$back[0] -is [ValueType] -and [Math]::Abs([double]`$back[0] - `$p.PrivateMemorySize64 / 1MB) -lt 8
'{0}|{1}' -f (`$drop -ge 32 -and `$n1 -eq `$n0 + 1 -and `$held.Count -eq 64 -and `$errs -ge 1 -and `$global:Error.Count -eq 0 -and `$mine), "given back `$drop MB, logged `$n0 > `$n1, `$Error `$errs > `$(`$global:Error.Count), returned `$(`$back -join ',')"
"@
$heapOut = Invoke-Sta 'heap-test' $heapTest
Check 'the heap compacted: 64 MB of big buffers freed between ones held, given back, said in the log with the heap left, $Error emptied, the private MB after returned' ("$heapOut" -like 'True|*') "$heapOut"

# config.json's overlay.host, as Get-ChatOverlayConfig reads it
$shH = { param($v) (Get-ChatOverlayConfig ([pscustomobject]@{ overlay = [pscustomobject]@{ host = $v } })).host }
$shWin = $script:ChatqIsWindows
try {
    $script:ChatqIsWindows = $true
    $shW = @((Get-ChatOverlayConfig ([pscustomobject]@{ x = 1 })).host, (& $shH 'Shadow'), (& $shH 'PS'), (& $shH 'rust'), (& $shH 'RUST'), (& $shH 'wpf'), (& $shH $true))
    $script:ChatqIsWindows = $false
    $shM = @((Get-ChatOverlayConfig ([pscustomobject]@{ x = 1 })).host, (& $shH 'rust'), (& $shH 'wpf'))
}
finally { $script:ChatqIsWindows = $shWin }
Check 'config: overlay.host rust on Windows unless ps or shadow is chosen, any case; a word it does not know the default; ps off Windows' (
    ($shW -join ',') -eq 'rust,shadow,ps,rust,rust,rust,rust' -and ($shM -join ',') -eq 'ps,rust,ps') "$($shW -join ',') / $($shM -join ',')"
$script:ChatOverlayUsageSeam = $null
$script:ChatqAliveSeam = $null
Remove-Item -LiteralPath $sessDir -Recurse -Force -EA SilentlyContinue
