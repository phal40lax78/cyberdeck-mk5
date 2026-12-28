# tests/sections/phone-board.ps1: dot-sourced by tests/run-tests.ps1 in its
# turn, never on its own - it uses what the runner and the sections before it set.
#
# The PC -> phone channel and the phone's board (src/phone-down.ps1,
# src/phone-board.ps1): the wire format against
# Node's own crypto and zlib, the whole answer read from a transcript and a
# job's log, the down topic's POST and PUT through $script:ChatqDownSeam,
# the whole answer riding ahead of an alert's push, and the phone's acts -
# sealed as the page seals them, fed to Invoke-ChatqReplyPoll through the
# poll seam. A phone is paired here by writing its key; no Join, ntfy or
# down traffic leaves. Everything changed is put back at the end.

Section 'phone board'
$bdCfgWas = Read-TestFile $script:ChatqConfigPath
$bdWas = @{ Join = $script:ChatqJoinSeam; Poll = $script:ChatqReplyPollSeam; Down = $script:ChatqDownSeam; Spawn = $script:ChatqSpawn; Alive = $script:ChatqAliveSeam }
$bdJobsBefore = @(Get-ChatqJobs | ForEach-Object { [string]$_.id })
$script:BdOrder = [System.Collections.Generic.List[string]]::new()
$script:BdJoins = [System.Collections.Generic.List[string]]::new()
$script:ChatqJoinSeam = { param($u) $script:BdJoins.Add($u); $script:BdOrder.Add('join'); $null }
$script:BdDown = [System.Collections.Generic.List[object]]::new()
$script:BdDownFail = $null
$script:ChatqDownSeam = {
    param($m, $u, $h, $b)
    $script:BdOrder.Add('down')
    if ($script:BdDownFail) { $e = & $script:BdDownFail $m $u; if ($e) { return $e } }
    $script:BdDown.Add([pscustomobject]@{ Method = $m; Url = $u; Headers = $h; Body = $b })
    $null
}
$script:BdFeed = ''
$script:ChatqReplyPollSeam = { param($u) $script:BdFeed }
$script:BdSpawns = 0
$script:ChatqSpawn = { $script:BdSpawns++; $true }
$script:ChatqReplySeen = @{}; $script:ChatqReplyHandled = @{}; $script:ChatqReplyJunkLog = @{}
$script:ChatqBoardCache = $null
Remove-Item -LiteralPath $script:ChatqReplyPath -Force -EA SilentlyContinue

# --- the wire format, against Node's crypto and zlib ---------------------------------
# tests/fixtures/down-vector.json and compose-vector.json, made by
# tests/fixtures/make-down-vector.js; tests/board-page-check.js holds the page
# to the same two files
$dv = [System.IO.File]::ReadAllText((Join-Path (Join-Path $here 'fixtures') 'down-vector.json'), $utf8) | ConvertFrom-Json
$cv = [System.IO.File]::ReadAllText((Join-Path (Join-Path $here 'fixtures') 'compose-vector.json'), $utf8) | ConvertFrom-Json
$dvMaster = ConvertFrom-ChatqB64Url $dv.master
$dvMsg = Protect-ChatqDownMessage -Master $dvMaster -Did $dv.did -Payload $dv.payload -Iv (ConvertFrom-ChatqB64Url $dv.iv) -Deflated (ConvertFrom-ChatqB64Url $dv.deflated)
Check 'the down vector: the topic of D and the sealed message, byte for byte as Node made them' ((Get-ChatqDownTopic $dvMaster) -ceq $dv.downTopic -and $dvMsg -ceq $dv.message) "$(Get-ChatqDownTopic $dvMaster) | $dvMsg"
$dvOpen = Unprotect-ChatqDownMessage $dv.message $dvMaster $dv.did
Check 'the down vector opens: Node''s raw deflate inflated here, the JSON as written, Hangul intact' ($dvOpen.Ok -and $dvOpen.Json -ceq $dv.payload -and
    $dvOpen.Payload.parts[0].s -eq (U 'yes, commit it \uD55C\uAE00') -and $dvOpen.Payload.ref -eq 'abcdefghij') "$($dvOpen.Stage) $($dvOpen.Error)"
$hangulText = (U '\uD55C\uAE00 answer ') * 50
$rt = @(
    (Expand-ChatqBytes (Compress-ChatqBytes $utf8.GetBytes($hangulText))),
    (Expand-ChatqBytes (Compress-ChatqBytes ([byte[]]@()))),
    (Expand-ChatqBytes (Compress-ChatqBytes ([byte[]](New-Object byte[] 1048576))) -MaxBytes 2MB)
)
Check 'our own raw deflate round-trips: Hangul, nothing at all, 1 MB' ($utf8.GetString($rt[0]) -eq $hangulText -and @($rt[1]).Count -eq 0 -and $rt[2].Length -eq 1048576) "$(@($rt[1]).Count) / $($rt[2].Length)"
$bomb = Compress-ChatqBytes ([byte[]](New-Object byte[] (8MB)))
Check 'a deflate bomb stops at -MaxBytes: 8 MB of zeros from a few KB, refused at 4 MB' ($bomb.Length -lt 65536 -and $null -eq (Expand-ChatqBytes $bomb -MaxBytes 4MB) -and
    $null -eq (Expand-ChatqBytes ([byte[]](1, 2, 3, 4, 5)))) "$($bomb.Length) bytes"
# Our deflate opened by someone else's inflater: Node's zlib and, as the
# board page opens it (docs/reply.html inflateRaw), DecompressionStream
# 'deflate-raw'. The round trip above cannot tell .NET's stream from a dialect
# only .NET reads.
$ndNode = Get-Command node -CommandType Application -EA SilentlyContinue | Select-Object -First 1
if ($ndNode) {
    $ndRnd = New-Object byte[] 200000
    $ndSeed = [uint32]12345
    for ($i = 0; $i -lt $ndRnd.Length; $i++) { $ndSeed = [uint32](([uint64]$ndSeed * 1103515245 + 12345) % 2147483648); $ndRnd[$i] = [byte](($ndSeed -shr 16) -band 255) }
    $ndRep = [byte[]]::new(1048576); for ($i = 0; $i -lt $ndRep.Length; $i++) { $ndRep[$i] = [byte](65 + ($i % 7)) }
    $ndSets = [ordered]@{
        hangul = $utf8.GetBytes((U '\uD55C\uAE00 answer \uD83D\uDE00 ') * 50)
        empty  = [byte[]]@()
        repeat = $ndRep
        random = $ndRnd
    }
    $ndDir = Join-Path $sb 'inflate'
    $null = New-Item -ItemType Directory -Path $ndDir -Force
    $ndSha = [System.Security.Cryptography.SHA256]::Create()
    # Nothing at all comes out as zero bytes (no final block is written), which
    # no inflater takes as a stream; the board never seals an empty payload, so
    # that one is held to the round trip above and left out here.
    $ndList = foreach ($k in @($ndSets.Keys)) {
        $ndZ = [byte[]](Compress-ChatqBytes ([byte[]]$ndSets[$k]))
        if (-not $ndZ.Length) { $ndSets.Remove($k); continue }
        [System.IO.File]::WriteAllBytes((Join-Path $ndDir "$k.deflate"), $ndZ)
        "$k " + ([System.BitConverter]::ToString($ndSha.ComputeHash([byte[]]$ndSets[$k])) -replace '-', '').ToLowerInvariant()
    }
    $ndJs = @'
const fs = require('fs'), c = require('crypto'), dir = process.argv[2];
const sha = (b) => c.createHash('sha256').update(b).digest('hex');
(async () => {
  for (const line of process.argv.slice(3)) {
    const [k, want] = line.split(' '), raw = fs.readFileSync(dir + '/' + k + '.deflate');
    let a = 'bad', b = 'bad';
    try { a = sha(require('zlib').inflateRawSync(raw)) === want ? 'ok' : 'differs'; } catch (e) { a = 'throws'; }
    try {
      const ds = new DecompressionStream('deflate-raw'), w = ds.writable.getWriter();
      w.write(raw).catch(() => {}); w.close().catch(() => {});
      const rd = ds.readable.getReader(), ch = [];
      for (;;) { const r = await rd.read(); if (r.done) break; ch.push(Buffer.from(r.value)); }
      b = sha(Buffer.concat(ch)) === want ? 'ok' : 'differs';
    } catch (e) { b = 'throws'; }
    console.log(k + ' ' + a + ' ' + b);
  }
})();
'@
    $ndJsPath = Join-Path $ndDir 'inflate.js'
    [System.IO.File]::WriteAllText($ndJsPath, $ndJs, (New-Object System.Text.UTF8Encoding($false)))
    $ndOut = @(& $ndNode.Source $ndJsPath $ndDir @($ndList) 2>&1 | ForEach-Object { [string]$_ })
    Check 'our raw deflate opens in Node''s zlib and in DecompressionStream deflate-raw, byte for byte: Hangul and emoji, 1 MB repeated, 200 KB of noise' (($ndOut -join '|') -ceq (($ndSets.Keys | ForEach-Object { "$_ ok ok" }) -join '|')) ($ndOut -join ' | ')
}
else { Write-Host '  skip  our deflate in Node''s inflaters - no node here' -ForegroundColor Yellow }
$ownMsg = Protect-ChatqDownMessage -Master $dvMaster -Did 'klmnopqrst' -Payload '{"v":3,"kind":"ack","ref":"klmnopqrst","ok":true}'
Check 'our own seal opens with our own opener; for another did, or sealed under a phone key, it does not' ((Unprotect-ChatqDownMessage $ownMsg $dvMaster 'klmnopqrst').Ok -and
    (Unprotect-ChatqDownMessage $ownMsg $dvMaster 'abcdefghij').Error -eq 'for another request' -and
    (Unprotect-ChatqDownMessage ($ownMsg -replace '^chatq3d', 'chatq3c') $dvMaster).Stage -eq 'format') ''
$cvOpen = Unprotect-ChatqComposeMessage $cv.message $dvMaster
Check 'the compose vector opens: send, the handle, the id, the text with its Hangul, the nonce and time' ($cvOpen.Ok -and $cvOpen.Cid -eq 'klmnopqrst' -and $cvOpen.Payload.act -eq 'send' -and
    $cvOpen.Payload.h -eq 'k3m2qa' -and $cvOpen.Payload.id -eq '1a2b3c4d' -and $cvOpen.Payload.text -eq (U 'yes, commit it \uD55C\uAE00') -and [int64]$cvOpen.Payload.ts -eq 1790000000000) "$($cvOpen.Stage) $($cvOpen.Error)"
Check 'and our seal of its payload is Node''s message byte for byte' ((Protect-ChatqComposeMessage -Key $cv.master -Cid $cv.cid -Payload $cv.payload -Iv (ConvertFrom-ChatqB64Url $cv.iv)) -ceq $cv.message) ''
$cvParts = $cv.message.Split('.')
$cvFlip = @(foreach ($i in 2, 3, 4) { $p = $cvParts.Clone(); $p[$i] = $(if ($p[$i][3] -ceq 'A') { $p[$i].Substring(0, 3) + 'B' } else { $p[$i].Substring(0, 3) + 'A' }) + $p[$i].Substring(4); (Unprotect-ChatqComposeMessage ($p -join '.') $dvMaster).Stage })
$asAlert = Protect-ChatqReplyMessage -Key $cv.master -Aid 'klmnopqrst' -Payload $cv.payload -Iv (ConvertFrom-ChatqB64Url $cv.iv)
$c3Alert = 'chatq3c.' + ($asAlert.Split('.')[1..4] -join '.')
$c1Phone = 'chatq1.' + ($cv.message.Split('.')[1..4] -join '.')
Check 'a changed byte anywhere is the MAC; a chatq3c sealed under an alert''s key, or a chatq1 under a phone key, fails too' (($cvFlip -join ',') -eq 'mac,mac,mac' -and
    (Unprotect-ChatqComposeMessage $c3Alert $dvMaster).Stage -eq 'mac' -and (Unprotect-ChatqReplyMessage $c1Phone $dvMaster).Stage -eq 'mac') "$($cvFlip -join ',')"

# --- the whole answer: a transcript's last turn, a job's last run ----------------------
# by $sb: $work was taken for a screen rect in the overlay section
$bdProj = Join-Path (Join-Path $sb 'work') 'projBoard'
$null = New-Item -ItemType Directory -Path $bdProj -Force
$idBa = 'b0b0b0b0-b0b0-4b0b-8b0b-b0b0b0b0b0b0'
$idBb = 'b1b1b1b1-b1b1-4b1b-8b1b-b1b1b1b1b1b1'
$idBc = 'b2b2b2b2-b2b2-4b2b-8b2b-b2b2b2b2b2b2'
$idBr = 'b4b4b4b4-b4b4-4b4b-8b4b-b4b4b4b4b4b4'
$pBa = New-FakeChat $bdProj $idBa (U 'Parser \uD55C\uAE00 rewrite') 0.2 @('first question') -Mode 'bypassPermissions'
$pBb = New-FakeChat $bdProj $idBb 'Radar viewer' 0.3 @('look at the radar') -Mode 'default'
$pBc = New-FakeChat $bdProj $idBc 'Plugin unification' 0.4 @('unify the plugins') -CutOff -ResetsAt ([DateTimeOffset]::UtcNow.AddHours(2).ToUnixTimeSeconds())
$emoji = [char]::ConvertFromUtf32(0x1F600)
$now = (Get-Date).ToUniversalTime()
$bdRecord = {
    param([string]$Type, $Content, [switch]$Side, [switch]$Meta, [string]$Model = 'claude-opus-5')
    $o = [ordered]@{ parentUuid = $null; isSidechain = [bool]$Side; type = $Type; uuid = [guid]::NewGuid().ToString(); timestamp = $now.ToString('o'); cwd = $bdProj; sessionId = $idBa }
    if ($Meta) { $o['isMeta'] = $true }
    $o['message'] = if ($Type -eq 'user') { [ordered]@{ role = 'user'; content = $Content } } else { [ordered]@{ model = $Model; role = 'assistant'; content = $Content } }
    ($o | ConvertTo-Json -Compress -Depth 10)
}
$turnLines = @(
    (& $bdRecord 'user' 'second question')
    (& $bdRecord 'assistant' @([ordered]@{ type = 'text'; text = 'Looking.' }, [ordered]@{ type = 'tool_use'; id = 't1'; name = 'Bash'; input = [ordered]@{ command = "git status`nand more" } }))
    (& $bdRecord 'user' @([ordered]@{ type = 'tool_result'; tool_use_id = 't1'; content = 'clean' }))
    (& $bdRecord 'assistant' @([ordered]@{ type = 'text'; text = 'side work' }) -Side)
    (& $bdRecord 'assistant' @([ordered]@{ type = 'text'; text = "Done: all good $emoji" }))
    (& $bdRecord 'assistant' @([ordered]@{ type = 'text'; text = "You've hit your session limit" }) -Model '<synthetic>')
    (& $bdRecord 'user' 'Continue from where you left off.' -Meta)
)
[System.IO.File]::AppendAllText($pBa, ($turnLines -join "`n") + "`n", $utf8)
$tt = Get-ChatqTurnText $pBa
$ttShape = @($tt.Parts | ForEach-Object { "$($_.t):$($_.s)" }) -join ' | '
Check 'the last turn: back to the last real prompt - not a tool result, not Claude Code''s own - in order, a tool as one line, a side chat left out, the limit a note' (
    $ttShape -eq "text:Looking. | tool:Bash git status | text:Done: all good $emoji | note:You've hit your session limit" -and $tt.Cut -eq 0 -and $tt.At) $ttShape
$sel = Select-ChatqPartsTail @([ordered]@{ t = 'text'; s = 'old part' }, [ordered]@{ t = 'text'; s = "ab$($emoji)cd" }) 3
Check 'over -Max the front goes: whole parts first, then the first kept cut - never between an emoji''s halves' (@($sel.Parts).Count -eq 1 -and $sel.Parts[0].s -eq 'cd' -and $sel.Cut -eq 12) "$(@($sel.Parts | ForEach-Object { $_.s }) -join '|') cut $($sel.Cut)"
$ttCut = Get-ChatqTurnText $pBa -Max 40
Check 'Get-ChatqTurnText -Max: the end kept, Cut how much went' ($ttCut.Cut -gt 0 -and @($ttCut.Parts)[-1].t -eq 'note' -and ((@($ttCut.Parts | ForEach-Object { $_.s }) -join '').Length) -le 40) "cut $($ttCut.Cut)"
$bdJobLog = { param($j, [string[]]$Lines) New-ChatqDir $script:ChatqLogDir; [System.IO.File]::WriteAllText((Join-Path $script:ChatqLogDir "$($j.id).jsonl"), ($Lines -join "`n") + "`n", $utf8) }
$jl = [pscustomobject]@{ id = 'bdlogjob1'; provider = 'claude'; path = $pBa; sessionId = $idBa; endedAt = $now.ToString('o') }
& $bdJobLog $jl @(
    '{"type":"system","subtype":"init","session_id":"s","model":"m","permissionMode":"default"}'
    '{"type":"assistant","message":{"content":[{"type":"text","text":"run one"}]}}'
    '{"type":"result","subtype":"success","num_turns":1}'
    '{"type":"system","subtype":"init","session_id":"s","model":"m","permissionMode":"default"}'
    '{"type":"assistant","message":{"content":[{"type":"text","text":"run two"},{"type":"tool_use","name":"Read","input":{"file_path":"C:\\x.txt"}}]}}'
    '{"type":"result","subtype":"success","num_turns":1}'
)
$jc = [pscustomobject]@{ id = 'bdlogjob2'; provider = 'codex'; path = $null; sessionId = 'c0dec0de'; endedAt = $now.ToString('o') }
& $bdJobLog $jc @('{"type":"item.completed","item":{"type":"agent_message","text":"codex says"}}', '{"type":"item.completed","item":{"type":"command_execution","command":"ls -la"}}')
$jt = Get-ChatqJobTurnText $jl
$jtc = Get-ChatqJobTurnText $jc
Check 'a job''s last run from its own log: after its last init only; Codex''s lines as well' ((@($jt.Parts | ForEach-Object { "$($_.t):$($_.s)" }) -join '|') -eq 'text:run two|tool:Read C:\x.txt' -and
    (@($jtc.Parts | ForEach-Object { "$($_.t):$($_.s)" }) -join '|') -eq 'text:codex says|tool:ls -la') "$(@($jt.Parts | ForEach-Object { $_.s }) -join '|') / $(@($jtc.Parts | ForEach-Object { $_.s }) -join '|')"
Remove-Item -LiteralPath (Join-Path $script:ChatqLogDir 'bdlogjob1.jsonl'), (Join-Path $script:ChatqLogDir 'bdlogjob2.jsonl') -Force -EA SilentlyContinue
# a long run: its start 9 MB of tool output back, a reply longer than the
# reader's 40 KB piece, a line over 1 MB, one ended \r\n
$jb = [pscustomobject]@{ id = 'bdlogjob3'; provider = 'claude'; path = $null; sessionId = 'b16b16'; endedAt = $now.ToString('o') }
$bdOut = 'x' * 900000
$bdWide = 'w' * 50000
& $bdJobLog $jb @(
    '{"type":"system","subtype":"init","session_id":"s","model":"m","permissionMode":"default"}'
    '{"type":"assistant","message":{"content":[{"type":"text","text":"begun"}]}}'
    foreach ($i in 1..10) { '{"type":"user","message":{"content":[{"type":"tool_result","content":"' + $bdOut + '"}]}}' }
    '{"type":"assistant","message":{"content":[{"type":"text","text":"' + ('y' * 1100000) + '"}]}}'
    '{"type":"assistant","message":{"content":[{"type":"text","text":"' + $bdWide + '"}]}}' + "`r"
    '{"type":"assistant","message":{"content":[{"type":"text","text":"ended"}]}}'
)
$jbt = Get-ChatqJobTurnText $jb -Max 100000
$jbLen = (Get-Item -LiteralPath (Join-Path $script:ChatqLogDir 'bdlogjob3.jsonl')).Length
Check 'a long run''s last turn from its start, past its log''s last 8 MB: the tool output and a line over 1 MB passed over, a reply longer than a piece kept whole' (
    $jbLen -gt 9MB -and (@($jbt.Parts | ForEach-Object { $_.s }) -join '|') -eq "begun|$bdWide|ended" -and $jbt.Cut -eq 0) "$([math]::Round($jbLen / 1MB, 1)) MB: $(@($jbt.Parts | ForEach-Object { if ($_.s.Length -gt 20) { "$($_.s.Length) chars" } else { $_.s } }) -join '|')"
Remove-Item -LiteralPath (Join-Path $script:ChatqLogDir 'bdlogjob3.jsonl') -Force -EA SilentlyContinue

# --- a phone, paired by its key ------------------------------------------------------
$bdD = New-ChatqRandomBytes 32
$bdKey = ConvertTo-ChatqB64Url $bdD
$cfg = Get-ChatqConfig
# under a cap of acceptEdits, so the board's caps show: there is none by
# default (keep, tests/sections/phone.ps1)
Set-ChatqProp $cfg 'reply' ([pscustomobject]@{ on = $true; topic = [pscustomobject](Protect-ChatqSecret 'chatq-boardtopicboardtopicboar'); key = [pscustomobject](Protect-ChatqSecret $bdKey); phone = 'Board phone'; pairedAt = (Get-ChatqStamp)
        maxMode = 'acceptEdits' })
foreach ($k in 'ntfy') { if ($cfg.PSObject.Properties[$k]) { $cfg.PSObject.Properties.Remove($k) } }
Save-ChatqJson $script:ChatqConfigPath $cfg
$null = Set-ChatqNotifyConfig @{ ApiKey = '0123456789abcdef0123456789abcdef'; Device = 'group.phone' }
$bdRc = Get-ChatqReplyConfig
$bdTopic = Get-ChatqDownTopic $bdD
Check 'paired: whole answers on, the board on, a new chat in default, listening while an alert is out, 150 a day - and the down topic of the phone''s key' ($bdRc.Links -and $bdRc.Full -and
    $bdRc.Compose -and $bdRc.NewMode -eq 'default' -and $bdRc.Listen -eq 'alerts' -and $bdRc.DownPerDay -eq 150 -and $bdRc.FullMax -eq 30000 -and $bdRc.DownTopic -ceq $bdTopic -and
    $bdTopic -cmatch '^chatq-[a-z2-7]{24}$') "$($bdRc.DownTopic)"

# --- the down topic: inline, an attachment, and cut to fit --------------------------------
$script:BdDown.Clear()
$r1 = Send-ChatqDown $bdRc 'abcdefghij' ([ordered]@{ v = 3; kind = 'ack'; ref = 'abcdefghij'; ok = $true; say = 'fine' })
$d1 = $script:BdDown[0]
Check 'a short one: a POST to the down topic, text/plain, titled with its did, kept from Google, priority 1' ($r1.Ok -and -not $r1.Attached -and $d1.Method -eq 'POST' -and
    $d1.Url -eq "https://ntfy.sh/$bdTopic" -and $d1.Headers['X-Title'] -eq 'abcdefghij' -and $d1.Headers['X-Firebase'] -eq 'no' -and $d1.Headers['X-Priority'] -eq '1' -and
    (Unprotect-ChatqDownMessage $d1.Body $bdD 'abcdefghij').Payload.say -eq 'fine') "$($d1.Method) $($d1.Url)"
$bigText = [Convert]::ToBase64String((New-ChatqRandomBytes 20000))
$bigBody = { [ordered]@{ v = 3; kind = 'reply'; ref = 'bcdefghijk'; ts = 1; event = 'done'; title = 't'; at = $null; cut = 0; parts = @([ordered]@{ t = 'text'; s = 'the start' }, [ordered]@{ t = 'text'; s = $bigText }, [ordered]@{ t = 'text'; s = 'the conclusion' }) } }
$script:BdDown.Clear()
$r2 = Send-ChatqDown $bdRc 'bcdefghijk' (& $bigBody)
$d2 = $script:BdDown[0]
Check 'a long one: one PUT, an attachment named <did>.txt, the whole of it' ($r2.Ok -and $r2.Attached -and $d2.Method -eq 'PUT' -and $d2.Headers['X-Filename'] -eq 'bcdefghijk.txt' -and
    $d2.Headers['X-Title'] -eq 'bcdefghijk' -and (Unprotect-ChatqDownMessage $d2.Body $bdD 'bcdefghijk').Payload.parts[1].s -eq $bigText) "$($d2.Method) $($d2.Body.Length)"
$script:BdDownFail = { param($m) if ($m -eq 'PUT') { 'HTTP 413 Payload Too Large' } }
$script:BdDown.Clear()
$b3 = & $bigBody
$b3['ref'] = 'cdefghijkl'
$r3 = Send-ChatqDown $bdRc 'cdefghijkl' $b3
$script:BdDownFail = $null
$d3 = @($script:BdDown)[0]
$u3 = if ($d3) { Unprotect-ChatqDownMessage $d3.Body $bdD 'cdefghijkl' } else { $null }
$o3 = if ($u3) { $u3.Payload } else { $null }
Check 'a server that refuses the attachment: cut from the front until it fits inline, and cut says how much' ($r3.Ok -and $d3.Method -eq 'POST' -and $d3.Body.Length -le 3900 -and
    [int]$o3.cut -gt 0 -and @($o3.parts)[-1].s -eq 'the conclusion') "$($d3.Method) $($d3.Body.Length) cut $($o3.cut) $($u3.Stage) $($u3.Error) $($r3 | ConvertTo-Json -Compress)"
$script:BdDownFail = { param($m) if ($m -eq 'PUT') { 'HTTP 400 attachments not allowed' } }
$script:BdDown.Clear()
$rows60 = @(1..60 | ForEach-Object { [ordered]@{ h = 'abcdef'; t = [Convert]::ToBase64String((New-ChatqRandomBytes 60)); f = 'x' } })
$r4 = Send-ChatqDown $bdRc 'defghijklm' ([ordered]@{ v = 3; kind = 'board'; ref = 'defghijklm'; open = @(); recent = $rows60; more = 0 })
$script:BdDownFail = $null
$d4 = @($script:BdDown)[0]
$o4 = if ($d4) { (Unprotect-ChatqDownMessage $d4.Body $bdD 'defghijklm').Payload } else { $null }
Check 'a board too long, and no attachment taken: its recent rows halved until it fits, "more" counting them' ($r4.Ok -and -not $r4.Attached -and $d4.Body.Length -le 3900 -and
    [int]$o4.more -gt 0 -and @($o4.recent).Count + [int]$o4.more -eq 60) "attached $($r4.Attached) more $($o4.more) $($r4.Error)"

# --- the whole answer with an alert --------------------------------------------------
$env:CHATQ_WATCHER = '1'
$rowA = Get-ChatqRowById -Id $idBa -Provider claude
$jobA = (New-ChatqJob -Row $rowA -Prompt 'do it' -Kind prompt).Job
Complete-ChatqJob $jobA 'done' ([pscustomobject]@{ kind = 'done'; reason = 'finished' }) 'finished'
$bdLastJoin = { Get-JoinPush $script:BdJoins[$script:BdJoins.Count - 1] }
$script:BdOrder.Clear(); $script:BdDown.Clear()
$t0 = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$sentA = Send-ChatqAlert 'done' 'finished' 1 -Job $jobA
$jA = & $bdLastJoin
$dA = $script:BdDown[0]
$oA = if ($dA) { (Unprotect-ChatqDownMessage $dA.Body $bdD $jA.F['a']).Payload } else { $null }
Check 'a done alert: the whole answer to the down topic first, then the push, whose link says f=1 and o= its time' ($sentA -and ($script:BdOrder -join ',') -eq 'down,join' -and
    $jA.F['f'] -eq '1' -and [int64]$jA.F['o'] -ge $t0 -and $oA.kind -eq 'reply' -and $oA.event -eq 'done' -and $oA.ref -eq $jA.F['a'] -and $dA.Headers['X-Title'] -eq $jA.F['a'] -and
    (@($oA.parts | ForEach-Object { $_.s }) -join '|') -like '*Done: all good*') "$($script:BdOrder -join ',') / $($jA.Q['url'])"
$script:BdDownFail = { param($m) 'offline' }
$script:BdOrder.Clear()
$sentB = Send-ChatqAlert 'failed' 'broke' 2 -Job $jobA
$script:BdDownFail = $null
$jB = & $bdLastJoin
Check 'the down topic failing: no f=1, and the push goes all the same' ($sentB -and ($script:BdOrder -join ',') -eq 'down,join' -and -not $jB.F.ContainsKey('f') -and -not $jB.F.ContainsKey('o')) "$($jB.Q['url'])"
$script:BdDown.Clear()
$sentC = Send-ChatqAlert 'started' 'going' 0 -Job $jobA
Check 'a started alert: no whole answer' ($sentC -and $script:BdDown.Count -eq 0 -and -not (& $bdLastJoin).F.ContainsKey('f')) ''
chatnotify -FullText off *> $null
$script:BdDown.Clear()
$sentD = Send-ChatqAlert 'done' 'finished' 1 -Job $jobA
chatnotify -FullText on *> $null
Check 'chatnotify -FullText off: no whole answer goes; on again' ($sentD -and $script:BdDown.Count -eq 0 -and (Get-ChatqReplyConfig).Full -and (Get-ChatqConfig).reply.full -eq $true) ''
$cfg = Get-ChatqConfig; Set-ChatqProp $cfg.reply 'downPerDay' 1; Save-ChatqJson $script:ChatqConfigPath $cfg
$null = Use-ChatqReplyState { param($st) $st.down = @{ day = (Get-Date).ToString('yyyy-MM-dd', [System.Globalization.CultureInfo]::InvariantCulture); full = 0; other = 0 } }
$script:BdDown.Clear()
$null = Send-ChatqAlert 'done' 'one' 1 -Job $jobA
$null = Send-ChatqAlert 'done' 'two' 1 -Job $jobA
$afterTwo = $script:BdDown.Count
$null = Use-ChatqReplyState { param($st) $st.down.day = '2000-01-01' }
$null = Send-ChatqAlert 'done' 'three' 1 -Job $jobA
Check 'reply.downPerDay reached: no more whole answers today - and a new day counts afresh' ($afterTwo -eq 1 -and $script:BdDown.Count -eq 2 -and
    (Get-ChatqReplyState).down.full -eq 1 -and (Get-ChatqReplyState).down.day -ne '2000-01-01') "$afterTwo then $($script:BdDown.Count)"
$cfg = Get-ChatqConfig; $cfg.reply.PSObject.Properties.Remove('downPerDay'); Save-ChatqJson $script:ChatqConfigPath $cfg
$bdRc = Get-ChatqReplyConfig

# --- the phone's messages ------------------------------------------------------------------
$script:BdSeq = 0
$bdSeal = {
    # what the page sends: {"v":3,"act":...,fields...,"nonce","ts"} sealed as chatq3c
    param([string]$Act, [System.Collections.IDictionary]$Fields, [int64]$Ts = 0, [string]$Nonce)
    $o = [ordered]@{ v = 3; act = $Act }
    if ($Fields) { foreach ($k in $Fields.Keys) { $o[$k] = $Fields[$k] } }
    $o['nonce'] = if ($Nonce) { $Nonce } else { ConvertTo-ChatqB64Url (New-ChatqRandomBytes 16) }
    $o['ts'] = if ($Ts) { $Ts } else { [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }
    $cid = New-ChatqRandomName 10
    [pscustomobject]@{ Cid = $cid; Message = (Protect-ChatqComposeMessage -Key $bdKey -Cid $cid -Payload ($o | ConvertTo-Json -Compress)) }
}
$bdSend = {
    # one message through a poll; the down message answering it, opened
    param($Sealed)
    $script:BdSeq++
    $script:BdFeed = ([ordered]@{ id = "bdmsg$($script:BdSeq)"; time = 1; event = 'message'; topic = 't'; message = $Sealed.Message } | ConvertTo-Json -Compress)
    $script:BdDown.Clear()
    $n = Invoke-ChatqReplyPoll -Force
    $ans = @($script:BdDown | Where-Object { $_.Headers['X-Title'] -eq $Sealed.Cid })[0]
    $o = if ($ans) { Unprotect-ChatqDownMessage $ans.Body $bdD $Sealed.Cid } else { $null }
    [pscustomobject]@{ N = $n; Payload = $(if ($o -and $o.Ok) { $o.Payload } else { $null }); Downs = $script:BdDown.Count }
}
$bdQuiet = { $null = Use-ChatqReplyState { param($st) $st.composeRefusedAt = $null } }

# the overlay's snapshot, fresh: one chat waiting, one working, one cut off,
# a job of its own, the Recent list and usage
$bdGone = Join-Path (Join-Path $sb 'work') 'projGone'
$null = New-Item -ItemType Directory -Path $bdGone -Force
$bdEmptyWin = Join-Path (Join-Path $sb 'work') 'projEmpty'
$nowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
$snap = [ordered]@{
    schema = 1; version = 'x'; pid = 1; at = $nowMs
    header = [ordered]@{ usage = @([ordered]@{ provider = 'Claude'; source = 'live'; at = $nowMs; stale = $false; status = '14:02'
                windows = @([ordered]@{ label = '5h'; percent = 37; resetsAt = $nowMs + 7200000; severity = 'normal'; limited = $false }, [ordered]@{ label = 'week'; percent = 18; resetsAt = $null; severity = 'normal'; limited = $false }) }) }
    counts = @{}; config = @{}; commands = @()
    rows = @(
        [ordered]@{ key = "s:$idBb"; kind = 'session'; provider = 'claude'; status = 'waiting'; chat = 'waiting'; rank = 0; project = 'projBoard'; title = 'Radar viewer'; prompt = 'look at the radar'; detail = 'permission (Bash)'; since = $nowMs - 180000; sessionId = $idBb; cwd = $bdProj; job = $null; where = 'vscode'; unread = $false; mode = 'default' }
        [ordered]@{ key = "s:$idBa"; kind = 'session'; provider = 'claude'; status = 'busy'; chat = 'busy'; rank = 1; project = 'projBoard'; title = (U 'Parser \uD55C\uAE00 rewrite'); prompt = "fix the tokenizer`nsecond line"; detail = $null; since = $nowMs - 720000; sessionId = $idBa; cwd = $bdProj; job = $null; where = 'terminal'; unread = $true; mode = 'bypassPermissions' }
        [ordered]@{ key = "c:$idBc"; kind = 'cutoff'; provider = 'claude'; status = 'cutoff'; chat = 'cutoff'; rank = 0.5; project = 'projBoard'; title = 'Plugin unification'; prompt = $null; detail = 'cut off - resets 13:00'; since = $nowMs - 3600000; sessionId = $idBc; cwd = $bdProj; path = $pBc; job = $null; where = ''; unread = $false
            auto = [ordered]@{ state = 'ready'; words = 'cut off - resets 13:00'; long = "cut off - resets 13:00 $script:ChatqDot auto-continue queues it"; why = 'x'; seq = $null; jobId = $null } }
    )
    recent = @([ordered]@{ key = 'recent:x'; kind = 'recent'; provider = 'claude'; status = 'recent'; project = 'projGone'; title = 'Old chat'; sessionId = 'ffffffff-0000-4000-8000-000000000000'; cwd = $bdGone; since = $nowMs - 7200000 }
        [ordered]@{ key = "recent:$idBr"; kind = 'recent'; provider = 'claude'; status = 'recent'; project = 'projBoard'; title = 'Recent plan chat'; sessionId = $idBr; cwd = $bdProj; since = $nowMs - 5400000 })
    # VS Code windows by folder: one on a chat's own folder (written in
    # capitals with a trailing slash, the same folder), one on a folder with
    # no chat, once with a backslash and once as the other window's twin
    ui = [ordered]@{ windows = @(
            [ordered]@{ window = 'projBoard'; cwd = ($bdProj.ToUpperInvariant() + '\') }
            [ordered]@{ window = 'projEmpty'; cwd = $bdEmptyWin }
            [ordered]@{ window = 'projEmpty2'; cwd = ($bdEmptyWin.Replace('\', '/') + '/') }) }
}
# a Recent row carries no path: its transcript is found by its folder's slug
# under the Claude home, as Add-ChatqBoardModes builds it
$pBr = New-FakeChat $bdProj $idBr 'Recent plan chat' 1.5 @('plan it') -Mode 'plan'
Save-ChatqText $script:ChatOverlayPath ($snap | ConvertTo-Json -Depth 8 -Compress)

$b1 = & $bdSend (& $bdSeal 'board' $null)
$bp = $b1.Payload
$openT = @($bp.open | ForEach-Object { "$($_.state):$($_.t)" }) -join '|'
Check 'board: the answer on the down topic under the request''s id - the overlay''s rows, its usage, where each chat runs, the new-turn dot' ($b1.N -eq 1 -and $bp.kind -eq 'board' -and
    $bp.from -eq 'overlay' -and $openT -eq "waiting:Radar viewer|busy:$(U 'Parser \uD55C\uAE00 rewrite')" -and @($bp.cut).Count -eq 1 -and $bp.cut[0].d -eq 'cut off - resets 13:00' -and
    $bp.usage[0].p -eq 'Claude' -and $bp.usage[0].parts[0].pct -eq 37 -and $bp.open[1].where -eq 'terminal' -and $bp.open[1].new -eq $true -and $bp.open[0].what -eq 'permission (Bash)' -and
    $bp.open[1].prompt -eq 'fix the tokenizer' -and @($bp.recent).Count -eq 2 -and $bp.host -and $bp.cap -eq 'acceptEdits' -and $bp.newMode -eq 'default' -and $bp.listen -eq 'alerts') "$openT / $($bp | ConvertTo-Json -Compress -Depth 6)"
# the page groups the open and cut-off chats by project: every such row says
# g, its folder's key (\ as /, no trailing slash, lower case); a window on a
# folder no row is in comes as windows { n, g }, once however it was written
$bdG = $bdProj.Replace('\', '/').TrimEnd('/').ToLowerInvariant()
$bdGe = $bdEmptyWin.Replace('\', '/').TrimEnd('/').ToLowerInvariant()
Check 'board: every open and cut-off row says g, its folder''s key; a window on a folder no chat is in comes once as windows { n, g }, one on a chat''s folder (however written) not at all' (
    @(@($bp.open) + @($bp.cut) | Where-Object { $_.g -ceq $bdG }).Count -eq 3 -and @($bp.windows).Count -eq 1 -and $bp.windows[0].n -ceq 'projEmpty' -and $bp.windows[0].g -ceq $bdGe -and
    @($bp.open[0].PSObject.Properties.Name) -contains 'g') "$($bp.open[0].g) / $($bp.windows | ConvertTo-Json -Compress)"
# the folder itself by that key, for the page's Open in VS Code on a project
# and a chat: the path in its own case, / for \, no trailing slash - a
# chat's folder as its row has it, not as a window on it was written
Check 'board: dirs says each key''s folder in its own case, / for \ and no trailing slash - a chat''s as its row has it, a chatless window''s too - once per key' (
    @($bp.dirs.PSObject.Properties).Count -eq 2 -and $bp.dirs.$bdG -ceq $bdProj.Replace('\', '/').TrimEnd('/') -and $bp.dirs.$bdGe -ceq $bdEmptyWin.Replace('\', '/').TrimEnd('/')) "$($bp.dirs | ConvertTo-Json -Compress)"
# each chat's own mode, as the list says it: an open chat's from the
# overlay's row, a cut-off's from its transcript (auto, so capped), a
# Recent one's from the transcript its folder's slug names, none for a chat
# with no transcript - the page then says the cap; a cut-off's auto-continue
# words in full beside the row's short ones
$bpOld = @($bp.recent | Where-Object { $_.t -eq 'Old chat' })[0]
$bpRec = @($bp.recent | Where-Object { $_.t -eq 'Recent plan chat' })[0]
Check 'board: a chat''s own mode once capped - an open one''s from the overlay, a cut-off''s and a Recent one''s from its transcript, none unread; a cut-off''s auto-continue words in full' (
    $bp.open[0].m -eq 'default' -and $bp.open[0].mc -eq $false -and $bp.open[0].known -and $bp.open[1].m -eq 'acceptEdits' -and $bp.open[1].mc -eq $true -and
    $bp.cut[0].m -eq 'acceptEdits' -and $bp.cut[0].mc -eq $true -and $bp.cut[0].known -and $bpOld -and -not $bpOld.known -and
    $bpRec.m -eq 'plan' -and $bpRec.mc -eq $false -and $bpRec.known -and
    $bp.cut[0].al -eq "cut off - resets 13:00 $script:ChatqDot auto-continue queues it" -and $bp.cut[0].d -eq 'cut off - resets 13:00') (
    (@($bp.open) + @($bp.cut) + @($bp.recent) | ForEach-Object { "$($_.t)=$($_.m)/$($_.mc)/$($_.known)" }) -join ' | ')
Remove-Item -LiteralPath $pBr -Force -EA SilentlyContinue
# as many as the board shows, 10 cut off and 15 Recent, and none whose row
# has its mode already - an open chat's, the overlay's: an 11th cut-off with
# a transcript is not read, the 10th is, and a cut-off that has one keeps it
$cmProj = Join-Path (Join-Path $sb 'work') 'projModeCap'
$null = New-Item -ItemType Directory -Path $cmProj -Force
$cm10 = 'c0c0c0c0-c0c0-4c0c-8c0c-c0c0c0c0c0c0'
$cm11 = 'c1c1c1c1-c1c1-4c1c-8c1c-c1c1c1c1c1c1'
$cmOwn = 'c2c2c2c2-c2c2-4c2c-8c2c-c2c2c2c2c2c2'
$cmReset = [DateTimeOffset]::UtcNow.AddHours(2).ToUnixTimeSeconds()
$pCm = @(foreach ($i in @($cmOwn, $cm10, $cm11)) { New-FakeChat $cmProj $i "Cap $i" 1 @('x') -Mode 'plan' -CutOff -ResetsAt $cmReset })
$cmRow = { param($id, $cwd) [pscustomobject]@{ kind = 'cutoff'; status = 'cutoff'; sessionId = $id; cwd = $cwd } }
$cmFirst = [pscustomobject]@{ kind = 'cutoff'; status = 'cutoff'; sessionId = $cmOwn; cwd = $cmProj; mode = 'default' }
$cmEmpty = @(2..9 | ForEach-Object { & $cmRow "e0e0e0e0-0000-4000-8000-0000000000$('{0:d2}' -f $_)" '' })
$cmSnap = [pscustomobject]@{ rows = @(@($cmFirst) + $cmEmpty + @((& $cmRow $cm10 $cmProj), (& $cmRow $cm11 $cmProj))); recent = @() }
Add-ChatqBoardModes $cmSnap
$cmM = @($cmSnap.rows | ForEach-Object { [string](Get-ChatField $_ 'mode') })
Check 'board modes: the 10th cut-off is read and an 11th is not, a row with its mode already keeps it' (
    $cmM[0] -eq 'default' -and $cmM[9] -eq 'plan' -and $cmM[10] -eq '') ($cmM -join ',')
Remove-Item -LiteralPath $pCm -Force -EA SilentlyContinue
$st = Get-ChatqReplyState
$hA = $bp.open[1].h
Check 'its handles: six letters each, in replies.json picks - the chat, its folder, its config dir - and nothing of a session id or path on the wire' ($hA -cmatch '^[a-z2-7]{6}$' -and
    $st.picks[$hA].kind -eq 'chat' -and $st.picks[$hA].sessionId -eq $idBa -and $st.picks[$hA].home -eq $claudeHome -and
    ($bp | ConvertTo-Json -Compress -Depth 6) -notlike "*$idBa*" -and ($bp | ConvertTo-Json -Compress -Depth 6) -notlike "*projBoard\\*" -and @($bp.folders).Count -ge 2) "$hA / $(@($st.picks.Keys).Count) picks"
Check 'the act recorded for the hour, the next 2 minutes polled faster, the answer counted against the day' (@($st.compose | Where-Object { $_.act -eq 'board' }).Count -eq 1 -and
    (ConvertTo-ChatqDate $st.hotUntil) -gt (Get-Date).AddSeconds(90) -and (Get-ChatqReplyPollSeconds) -eq 6 -and (Get-ChatqReplyPollSeconds -InRun) -eq 10 -and [int]$st.down.other -ge 1) ''
# the phone's 429s (rl, after ts on the page's payload - docs/reply.html
# postPatient): a line in replies.log each report, a toast once a day, none
# for a message without rl. After the check above, which counts one board act
$script:ChatqPhoneLimitedAt = $null
$bdT0 = $script:Toasts.Count
$bdRl = { @(Get-Content -LiteralPath (Join-Path $script:ChatqLogDir 'replies.log') -EA SilentlyContinue | Where-Object { $_ -match 'rate limited by ntfy\.sh' }) }
$rl0 = (& $bdRl).Count
$null = & $bdSend (& $bdSeal 'board' $null)
$rlNone = (& $bdRl).Count
$null = & $bdSend (& $bdSeal 'board' ([ordered]@{ rl = 3 }))
$null = & $bdSend (& $bdSeal 'board' ([ordered]@{ rl = 2 }))
$rlLines = @(& $bdRl)
$bdToasts = @($script:Toasts | Select-Object -Skip $bdT0 | Where-Object { $_ -like 'Phone replies rate limited|*' })
Check 'the phone''s 429 count (rl): a replies.log line each report, one toast a day, nothing without it' ($rlNone -eq $rl0 -and $rlLines.Count -eq $rl0 + 2 -and
    $rlLines[-2] -match 'limited by ntfy\.sh 3 time' -and $rlLines[-1] -match 'limited by ntfy\.sh 2 time' -and $bdToasts.Count -eq 1 -and $bdToasts[0] -match '3 time') "$($rlLines -join ' / ') / $($bdToasts -join ' / ')"
# a job the watcher holds back says why, in the panel's words, before the
# ETA; a chat a queued prompt runs in keeps its where, run, for the page
$pbNow = Get-Date
$pbJob = { param($id, $seq, $why) [pscustomobject]@{ id = $id; seq = $seq; state = 'queued'; kind = 'prompt'; provider = 'claude'; title = "held $seq"; cwd = $bdProj; sessionId = $idBa
        deferWhy = $why; deferSince = $pbNow.AddMinutes(-8).ToUniversalTime().ToString('o'); deferUntil = $pbNow.AddMinutes(2).ToUniversalTime().ToString('o') } }
$pbSnap = [pscustomobject]@{ header = [pscustomobject]@{ usage = @() }; recent = @(); rows = @(
        [pscustomobject]@{ key = "s:$idBa"; kind = 'session'; provider = 'claude'; status = 'busy'; chat = 'busy'; rank = 1; project = 'projBoard'; title = 'Run'; prompt = 'x'; since = $nowMs; sessionId = $idBa; cwd = $bdProj; job = $null; where = 'run'; unread = $false }) }
$pbB = (ConvertTo-ChatqPhoneBoard -Snap $pbSnap -Jobs @((& $pbJob 'pb1' 41 'in-use'), (& $pbJob 'pb2' 42 'background'), (& $pbJob 'pb3' 43 $null)) `
        -Eta @{ pb1 = '14:15 (chat busy)'; pb2 = '14:15 (chat busy)'; pb3 = '14:20' } -Now $pbNow).Body
$pbE = @($pbB.queue | ForEach-Object { "$($_.n)=$($_.e)" }) -join ','
$pbWant = "41=waits for you to leave its tab,42=waits for a background command (since $(Format-ChatOverlayWhen $pbNow.AddMinutes(-8) $pbNow)),43=14:20"
Check 'board: a job the watcher holds back says why, as the panel does - its tab, or a background command since when; others their ETA; where run passed on' (
    $pbE -eq $pbWant -and @($pbB.open).Count -eq 1 -and $pbB.open[0].where -eq 'run' -and @($pbB.open[0].jobs).Count -eq 3 -and $pbB.open[0].jobs[0].e -eq 'waits for you to leave its tab') "$pbE / $($pbB.open[0].where)"
# a chat the overlay says has gone quiet goes with since when; one that waits,
# or says nothing of it, without the field
$pbQuiet = { param($chat, $q) [pscustomobject]@{ key = "s:$idBa"; kind = 'session'; provider = 'claude'; status = $chat; chat = $chat; project = 'projBoard'; title = 'Quiet'; prompt = 'x'; since = $nowMs; sessionId = $idBa; cwd = $bdProj; quiet = $q } }
$pbQ = { param($chat, $q) @((ConvertTo-ChatqPhoneBoard -Snap ([pscustomobject]@{ header = $pbSnap.header; recent = @(); rows = @((& $pbQuiet $chat $q)) }) -Jobs @() -Now $pbNow).Body.open)[0] }
$pbQb = [pscustomobject]@{ since = [long]$nowMs; call = 'Bash cargo test'; at = [long]$nowMs }
$pbQ1 = & $pbQ 'busy' $pbQb
$pbQ2 = & $pbQ 'busy' $null
$pbQ3 = & $pbQ 'waiting' $pbQb
# a queued run in an idle chat: the row's status says running
$pbQr = & $pbQuiet 'idle' $pbQb
$pbQr.status = 'running'
$pbQ4 = @((ConvertTo-ChatqPhoneBoard -Snap ([pscustomobject]@{ header = $pbSnap.header; recent = @(); rows = @($pbQr) }) -Jobs @() -Now $pbNow).Body.open)[0]
Check 'board: a quiet chat says since when, any other row has no field' (
    $pbQ1.quiet -and $pbQ1.quiet -eq $pbQ1.age -and $pbQ4.quiet -eq $pbQ1.age -and -not $pbQ2.Contains('quiet') -and -not $pbQ3.Contains('quiet')) "$($pbQ1.quiet) / $($pbQ1.age) / $($pbQ4.quiet)"
# a chat just opened has no prompt yet, and still has its row
$pbNew = & $pbQuiet 'idle' $null
$pbNew.prompt = $null
$pbN = @((ConvertTo-ChatqPhoneBoard -Snap ([pscustomobject]@{ header = $pbSnap.header; recent = @(); rows = @($pbNew) }) -Jobs @() -Now $pbNow).Body.open)
Check 'board: a chat with no prompt yet has its row, the prompt empty' ($pbN.Count -eq 1 -and $pbN[0].prompt -ceq '' -and (Get-ChatqBoardLine "  `n " 40) -ceq '') "$($pbN.Count)"
# a run with a row of its own: its quiet goes into its queue entry
$pbRunJob = [pscustomobject]@{ id = 'pbr1'; seq = 61; state = 'running'; kind = 'prompt'; provider = 'claude'; title = 'run'; cwd = $bdProj; sessionId = $idBa }
$pbRunRow = [pscustomobject]@{ key = 'j:pbr1'; kind = 'job'; provider = 'claude'; status = 'running'; chat = 'running'; project = 'projBoard'; title = 'run'; since = $nowMs; sessionId = $idBa; cwd = $bdProj; quiet = $pbQb }
$pbR1 = (ConvertTo-ChatqPhoneBoard -Snap ([pscustomobject]@{ header = $pbSnap.header; recent = @(); rows = @($pbRunRow) }) -Jobs @($pbRunJob) -Now $pbNow).Body
$pbRunRow.quiet = $null
$pbR2 = @((ConvertTo-ChatqPhoneBoard -Snap ([pscustomobject]@{ header = $pbSnap.header; recent = @(); rows = @($pbRunRow) }) -Jobs @($pbRunJob) -Now $pbNow).Body.queue)[0]
Check 'board: a quiet run says since when on its queue row, and is no open chat; one that is not quiet has no field' (
    @($pbR1.open).Count -eq 0 -and @($pbR1.queue)[0].quiet -eq $pbQ1.age -and -not $pbR2.Contains('quiet')) "$(@($pbR1.queue)[0].quiet) / $($pbQ1.age)"
# each queue row says what its job runs in (m), for a chat view the board
# has no row of its chat for: a Codex job its sandbox - its own pick, else
# its chat's made a word codex takes - a Claude one its mode
$pbCx = { param($id, $seq, $mode, $sb) [pscustomobject]@{ id = $id; seq = $seq; state = 'queued'; kind = 'prompt'; provider = 'codex'; title = "codex $seq"; cwd = $bdProj; sessionId = '01900000-0000-7000-8000-0000000000ff'; mode = $mode; sandbox = $sb } }
$pbM = (ConvertTo-ChatqPhoneBoard -Snap $pbSnap -Jobs @((& $pbCx 'pc1' 51 'read-only' 'danger-full-access'), (& $pbCx 'pc2' 52 $null 'managed'), (& $pbJob 'pb4' 53 $null)) -Now $pbNow).Body
$pbMs = @($pbM.queue | ForEach-Object { "$($_.n)=$($_.m)" }) -join ','
Check 'board queue rows carry m: a Codex job''s own sandbox, else its chat''s as a word codex takes; a Claude job''s mode' ($pbMs -eq '51=read-only,52=workspace-write,53=default') $pbMs
# under a cap, m is what a Retry from the phone would run in - brought down
# as Invoke-ChatqJobAct brings it, mc when it was - never a sandbox or mode
# the phone's own action will not use
$pbBy = & $pbJob 'pb5' 55 $null
$pbBy | Add-Member -NotePropertyName mode -NotePropertyValue 'bypassPermissions'
$pbMc = (ConvertTo-ChatqPhoneBoard -Snap $pbSnap -Jobs @((& $pbCx 'pc3' 54 'danger-full-access' 'workspace-write'), $pbBy, (& $pbCx 'pc4' 56 'read-only' 'danger-full-access')) -Now $pbNow -Cap 'acceptEdits').Body
$pbMcs = @($pbMc.queue | ForEach-Object { "$($_.n)=$($_.m)/$($_.mc)" }) -join ','
Check 'board queue rows under a cap: a Codex job above it says workspace-write, a Claude one the cap, each marked as the phone''s limit; one within it as it is' (
    $pbMcs -eq '54=workspace-write/True,55=acceptEdits/True,56=read-only/False') $pbMcs
# an Antigravity job takes the Claude branch of the queue loop: its mode is
# brought down to the cap (default) and marked, and its provider says p
$pbAgJ = & $pbJob 'pb6' 57 $null
$pbAgJ.provider = 'antigravity'
$pbAgJ | Add-Member -NotePropertyName mode -NotePropertyValue 'acceptEdits'
$pbAgQ = @((ConvertTo-ChatqPhoneBoard -Snap $pbSnap -Jobs @($pbAgJ) -Now $pbNow -Cap 'default').Body.queue)[0]
Check 'board queue row of a queued antigravity job: acceptEdits under the default cap says default, marked, provider antigravity' (
    $pbAgQ.n -eq 57 -and $pbAgQ.m -eq 'default' -and $pbAgQ.mc -eq $true -and $pbAgQ.p -eq 'antigravity') "$($pbAgQ.n)/$($pbAgQ.m)/$($pbAgQ.mc)/$($pbAgQ.p)"
# a Codex job's chat the overlay lists by its watch tab (a session row, provider
# codex) is no chat of the board: the Claude row beside it stays
$pbTabRow = [pscustomobject]@{ key = 's:01900000-0000-7000-8000-0000000000fe'; kind = 'session'; provider = 'codex'; status = 'idle'; chat = 'idle'; rank = 3; project = 'projBoard'; title = 'Codex tab'
    prompt = $null; since = $nowMs; sessionId = '01900000-0000-7000-8000-0000000000fe'; cwd = $bdProj; job = $null; where = 'vscode'; unread = $false; tab = $true; watchJob = 'cx1'; ended = 'done' }
$pbSnapCx = [pscustomobject]@{ header = $pbSnap.header; recent = @(); rows = @($pbTabRow) + @($pbSnap.rows) }
$pbCxB = (ConvertTo-ChatqPhoneBoard -Snap $pbSnapCx -Jobs @() -Now $pbNow).Body
Check 'board: a codex session row (a job''s watch tab) is left off the open chats, a Claude row beside it stays' (
    @($pbCxB.open).Count -eq 1 -and $pbCxB.open[0].id8 -eq $idBa.Substring(0, 8)) "$(@($pbCxB.open).Count)"
# the same for an Antigravity job's watch tab (R2's rows)
$pbAgRow = $pbTabRow.PSObject.Copy()
$pbAgRow.provider = 'antigravity'; $pbAgRow.key = 's:01900000-0000-7000-8000-0000000000fd'; $pbAgRow.sessionId = '01900000-0000-7000-8000-0000000000fd'; $pbAgRow.title = 'Agy tab'
$pbSnapAg = [pscustomobject]@{ header = $pbSnap.header; recent = @(); rows = @($pbAgRow) + @($pbSnap.rows) }
$pbAgB = (ConvertTo-ChatqPhoneBoard -Snap $pbSnapAg -Jobs @() -Now $pbNow).Body
Check 'board: an antigravity session row (a job''s watch tab) is left off the open chats, a Claude row beside it stays' (
    @($pbAgB.open).Count -eq 1 -and $pbAgB.open[0].id8 -eq $idBa.Substring(0, 8)) "$(@($pbAgB.open).Count)"

# a VS Code task's row is no chat: not on the board, nor its folder offered
$pbTask = [pscustomobject]@{ key = 't:7:1'; kind = 'task'; status = 'running'; rank = 1; project = 'projOther'; title = 'Package'; cwd = (Join-Path $sb 'work'); detail = $null }
$pbTkB = (ConvertTo-ChatqPhoneBoard -Snap ([pscustomobject]@{ header = $pbSnap.header; recent = @(); rows = @($pbSnap.rows) + @($pbTask) }) -Jobs @() -Now $pbNow).Body
Check 'board: a VS Code task is not on it, nor its folder offered for a new chat' (
    @($pbTkB.open).Count -eq 1 -and @($pbTkB.cut).Count -eq 0 -and @($pbTkB.folders).Count -eq 1) ($pbTkB.folders | ConvertTo-Json -Compress)

# asked again within 10 s: the same board, not built again
$bdBuildFn = ${function:Get-ChatqPhoneBoard}
$script:BdBuilds = 0
${function:Get-ChatqPhoneBoard} = { param([datetime]$Now = (Get-Date), [switch]$Scan, $Kept) $script:BdBuilds++; & $script:BdBuildFnRef -Now $Now -Scan:$Scan -Kept $Kept }
$script:BdBuildFnRef = $bdBuildFn
try { $b2 = & $bdSend (& $bdSeal 'board' $null) } finally { ${function:Get-ChatqPhoneBoard} = $bdBuildFn }
Check 'a board asked within 10 s is the last one again - not built, the same handles, its own ref' ($script:BdBuilds -eq 0 -and $b2.Payload.kind -eq 'board' -and $b2.Payload.open[1].h -eq $hA -and
    $b2.Payload.ref -ne $bp.ref) "builds $($script:BdBuilds)"
$script:ChatqBoardCache = $null
$b3 = & $bdSend (& $bdSeal 'board' $null)
Check 'built again later, a chat keeps its handle' ($b3.Payload.open[1].h -eq $hA -and @((Get-ChatqReplyState).picks.Keys).Count -eq @($st.picks.Keys).Count) ''

# --- send, new, and the refusals ------------------------------------------------------
$j0 = @(Get-ChatqJobs).Count
$n0 = $script:BdJoins.Count
$s1 = & $bdSend (& $bdSeal 'send' ([ordered]@{ h = $hA; id = $idBa.Substring(0, 8); text = 'see [the file](C:\secret.txt) now' }))
$jS = @(Get-ChatqJobs | Where-Object { $_.rule -eq 'phone' -and $_.sessionId -eq $idBa })[-1]
Check 'send: a job for that chat, rule phone, bypassPermissions brought down to acceptEdits, its link left as text, in the chat''s config dir' ($jS -and @(Get-ChatqJobs).Count -eq $j0 + 1 -and
    $jS.mode -eq 'acceptEdits' -and (Read-ChatqPrompt $jS) -like '*]\(C:\secret.txt)*' -and $jS.home -eq $claudeHome -and $jS.kind -eq 'prompt') "$($jS.mode) / $(Read-ChatqPrompt $jS)"
Check 'and the ack says so on the down topic, and the reply push goes too, with no link: it only confirms what the open page sent' ($s1.Payload.kind -eq 'ack' -and $s1.Payload.ok -and $s1.Payload.act -eq 'send' -and
    $s1.Payload.seq -eq $jS.seq -and $s1.Payload.say -like "queued #$($jS.seq) for * - runs in acceptEdits, the phone's limit" -and $script:BdJoins.Count -eq $n0 + 1 -and
    (& $bdLastJoin).Q['text'] -like "queued #$($jS.seq) for *" -and -not (& $bdLastJoin).Q.ContainsKey('url')) "$($s1.Payload.say) / $((& $bdLastJoin).Url)"
Check 'a send that queued: the board kept for 10 s is dropped, so the page''s next ask shows the job' ($b3.Payload.kind -eq 'board' -and $null -eq $script:ChatqBoardCache) ''
$j0 = @(Get-ChatqJobs).Count
$n0 = $script:BdJoins.Count
$r = & $bdSend (& $bdSeal 'send' ([ordered]@{ h = $hA; id = 'zzzzzzzz'; text = 'x' }))
Check 'send with an id that is not the handle''s chat: refused - the list is out of date - nothing queued' (-not $r.Payload.ok -and $r.Payload.say -eq 'that list is out of date - refresh it' -and @(Get-ChatqJobs).Count -eq $j0) "$($r.Payload.say)"
Check 'and a refused change is pushed as well, with no link: a page closed since would never show the ack' ($script:BdJoins.Count -eq $n0 + 1 -and
    (& $bdLastJoin).Q['text'] -like '*that list is out of date*' -and -not (& $bdLastJoin).Q.ContainsKey('url')) "$($script:BdJoins.Count - $n0) pushes / $((& $bdLastJoin).Url)"
& $bdQuiet
$null = Use-ChatqReplyState { param($st) $st.picks[$hA].expires = (Get-Date).AddMinutes(-1).ToUniversalTime().ToString('o') }
$r = & $bdSend (& $bdSeal 'send' ([ordered]@{ h = $hA; id = $idBa.Substring(0, 8); text = 'x' }))
Check 'a handle past its expiry: refused the same way' (-not $r.Payload.ok -and $r.Payload.say -eq 'that list is out of date - refresh it' -and @(Get-ChatqJobs).Count -eq $j0) "$($r.Payload.say)"
& $bdQuiet
$script:ChatqBoardCache = $null
$b4 = (& $bdSend (& $bdSeal 'board' $null)).Payload
$hA = $b4.open[1].h
$r = & $bdSend (& $bdSeal 'skip' ([ordered]@{ h = $hA; n = 1 }))
Check 'a job act on a chat''s handle: refused - a handle is bound to its kind' (-not $r.Payload.ok -and $r.Payload.say -like '*out of date*') "$($r.Payload.say)"
& $bdQuiet
$old = & $bdSeal 'send' ([ordered]@{ h = $hA; id = $idBa.Substring(0, 8); text = 'late' }) ([DateTimeOffset]::UtcNow.AddMinutes(-61).ToUnixTimeMilliseconds())
$r = & $bdSend $old
Check 'a send 61 minutes old: refused - too long ago, or the phone''s clock is off' (-not $r.Payload.ok -and $r.Payload.say -like 'that was sent too long ago*' -and @(Get-ChatqJobs).Count -eq $j0) "$($r.Payload.say)"
$again = & $bdSeal 'send' ([ordered]@{ h = $hA; id = $idBa.Substring(0, 8); text = 'once only' })
$r1 = & $bdSend $again
$jn = @(Get-ChatqJobs).Count
$script:ChatqReplySeen = @{}
$r2 = & $bdSend $again
Check 'the same message twice - from the file, not this process''s memory: the second is dropped in silence' ($r1.Payload.ok -and $r2.Downs -eq 0 -and @(Get-ChatqJobs).Count -eq $jn) "downs $($r2.Downs)"
& $bdQuiet
$r = & $bdSend (& $bdSeal 'bogus' ([ordered]@{ h = $hA }))
Check 'an act this PC does not know: refused, and said' (-not $r.Payload.ok -and $r.Payload.say -like '*does not know*') "$($r.Payload.say)"
$r = & $bdSend (& $bdSeal 'bogus2' $null)
Check 'refusals are said once a minute at most' ($r.Downs -eq 0) "downs $($r.Downs)"
& $bdQuiet
$null = Use-ChatqReplyState { param($st) $st.compose = @(1..20 | ForEach-Object { @{ at = (Get-ChatqStamp); act = 'send' } }) }
$r = & $bdSend (& $bdSeal 'send' ([ordered]@{ h = $hA; id = $idBa.Substring(0, 8); text = 'one too many' }))
Check 'the 21st change in an hour: refused - too many from the phone this hour' (-not $r.Payload.ok -and $r.Payload.say -eq 'too many from the phone this hour - nothing done' -and @(Get-ChatqJobs).Count -eq $jn) "$($r.Payload.say)"
$null = Use-ChatqReplyState { param($st) $st.compose = @(); $st.composeRefusedAt = $null }
chatnotify -Compose off *> $null
$n0 = $script:BdJoins.Count
$r = & $bdSend (& $bdSeal 'board' $null)
chatnotify -Compose on *> $null
& $bdQuiet
Check 'chatnotify -Compose off: the board is refused, and says how to turn it on' (-not $r.Payload.ok -and $r.Payload.say -eq 'the PC does not take chats from the phone - chatnotify -Compose on') "$($r.Payload.say)"
Check 'a look refused is said in the ack alone, never pushed: the page that asked waits for it' ($script:BdJoins.Count -eq $n0) "$($script:BdJoins.Count - $n0) pushes"
# a save that fails: nothing done, and the message comes back next poll
$held = [System.IO.File]::Open($script:ChatqReplyLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
$later = & $bdSeal 'send' ([ordered]@{ h = $hA; id = $idBa.Substring(0, 8); text = 'after the lock' })
try { $r = & $bdSend $later } finally { $held.Dispose() }
$jl1 = @(Get-ChatqJobs).Count
$script:BdSeq--
$r2 = & $bdSend $later
Check 'replies.json cannot be saved: unsaved, nothing queued, no answer - done on the next poll' ($r.N -eq 0 -and $r.Downs -eq 0 -and $jl1 -eq $jn -and $r2.Payload.ok -and @(Get-ChatqJobs).Count -eq $jn + 1) "$($r.N)/$($r.Downs) then $($r2.Payload.say)"

# new: in a folder the board offered
$fGone = @($b4.folders | Where-Object { $_.n -eq 'projGone' })[0]
$fBoard = @($b4.folders | Where-Object { $_.n -eq 'projBoard' })[0]
$jn = @(Get-ChatqJobs).Count
$r = & $bdSend (& $bdSeal 'new' ([ordered]@{ h = $fBoard.h; name = "Docs$([char]0x202E)pass"; text = 'write the docs' }))
$jNew = @(Get-ChatqJobs | Where-Object { $_.kind -eq 'new' -and $_.rule -eq 'phone' })[-1]
Check 'new: a new chat queued in that folder, named - a bidi override taken out - in default, the default config dir' ($r.Payload.ok -and $jNew -and (Split-Path $jNew.cwd -Leaf) -eq 'projBoard' -and
    $jNew.title -eq 'Docs pass' -and ($jNew.mode -eq 'default' -or -not $jNew.mode) -and -not $jNew.home) "$($r.Payload.say) / $($jNew.cwd) $($jNew.mode) $($jNew.title)"
Check 'and says where and how it runs' ($r.Payload.say -like 'new chat "Docs*pass" queued as #* in projBoard - runs in default') "$($r.Payload.say)"
$newPush = (& $bdLastJoin).Q['text']
Check 'its push says neither the title nor the folder: the phone sent them sealed, and a push is not - and carries no link' ($newPush -like 'new chat queued as #* - runs in default' -and
    $newPush -notlike '*Docs*' -and $newPush -notlike '*projBoard*' -and -not (& $bdLastJoin).Q.ContainsKey('url')) "$newPush"
# no name: a neutral title, not the text - every later alert about the job
# carries its title through the push service - until Claude titles the chat
$r = & $bdSend (& $bdSeal 'new' ([ordered]@{ h = $fBoard.h; name = ''; text = 'rotate the prod keys' }))
$jHeld = @(Get-ChatqJobs | Where-Object { $_.kind -eq 'new' -and $_.rule -eq 'phone' })[-1]
Check 'new with no name: "phone chat" and the time for a title, never the text, held for Claude''s own' ($r.Payload.ok -and
    $jHeld.title -match '^phone chat \d\d:\d\d$' -and $jHeld.titleHeld -eq $true -and $r.Payload.say -notlike '*prod keys*') "$($jHeld.title) $($jHeld.titleHeld) / $($r.Payload.say)"
# the run made the chat, with no title of Claude's yet: as its row has it,
# the prompt's first line is the chat's title
$pHeld = New-FakeChat $jHeld.cwd $jHeld.sessionId '' 0.01 @('rotate the prod keys')
Set-ChatqProp $jHeld 'path' $pHeld
$upH0 = Update-ChatqHeldTitle $jHeld
$rowH0 = Get-ChatqRowById $jHeld.sessionId -Path $pHeld
$jH2 = (New-ChatqJob -Row $rowH0 -Prompt 'and the staging ones' -Kind prompt).Job
Check 'until then: the job keeps it, and a later job into that chat takes it too, not the row''s first line' (-not $upH0 -and $jHeld.title -like 'phone chat *' -and
    $rowH0.Titled -eq 'first message' -and $jH2.title -eq $jHeld.title -and $jH2.titleHeld -eq $true) "$upH0 $($rowH0.Titled) $($jH2.title)"
# chatqrm -Finished or the console's Remove takes every job of the chat: its
# mark in data/held-titles.json keeps the title, for a job and a live alert
foreach ($x in $jHeld, $jH2) { $null = Remove-ChatqJob (Find-ChatqJob $x.id) 'test' }
$jH2b = (New-ChatqJob -Row $rowH0 -Prompt 'and the test ones' -Kind prompt).Job
$liveH = Get-ChatqHeldTitle ([pscustomobject]@{ Provider = 'claude'; Id = $jHeld.sessionId; Titled = $null })
Check 'with its jobs all removed, a later job and a live alert still go by the neutral title, not the prompt' (@(Get-ChatqJobs | Where-Object { $_.sessionId -eq $jHeld.sessionId -and $_.id -ne $jH2b.id }).Count -eq 0 -and
    $jH2b.title -eq $jHeld.title -and $jH2b.titleHeld -eq $true -and $liveH -eq $jHeld.title) "$($jH2b.title) $($jH2b.titleHeld) / $liveH"
[System.IO.File]::AppendAllText($pHeld, (([ordered]@{ type = 'ai-title'; aiTitle = 'Key rotation'; sessionId = $jHeld.sessionId } | ConvertTo-Json -Compress) + "`n"), $utf8)
$upH1 = Update-ChatqHeldTitle $jHeld
$rowH1 = Get-ChatqRowById $jHeld.sessionId -Path $pHeld
$jH3 = (New-ChatqJob -Row $rowH1 -Prompt 'and the dev ones' -Kind prompt).Job
Check 'once Claude titles the chat, the job takes that title and holds no more; a job made after takes the chat''s' ($upH1 -and $jHeld.title -eq 'Key rotation' -and
    $jHeld.titleHeld -eq $false -and $jH3.title -eq 'Key rotation' -and -not (Get-ChatField $jH3 'titleHeld')) "$upH1 $($jHeld.title) $($jH3.title)"
$null = Remove-ChatqJob (Find-ChatqJob $jH2b.id) 'test'
$liveH1 = Get-ChatqHeldTitle ([pscustomobject]@{ Provider = 'claude'; Id = $jHeld.sessionId; Titled = $null })
Check 'and its mark goes with it: nothing holds the neutral title once Claude''s is in' (-not $liveH1) "$liveH1"
$null = Remove-ChatqJob (Find-ChatqJob $jH3.id) 'test'
Remove-Item -LiteralPath $pHeld -Force
Remove-Item -LiteralPath $bdGone -Recurse -Force
$r = & $bdSend (& $bdSeal 'new' ([ordered]@{ h = $fGone.h; name = ''; text = 'here' }))
Check 'new in a folder deleted since: refused, nothing queued' (-not $r.Payload.ok -and $r.Payload.say -like 'that folder is gone*' -and @(Get-ChatqJobs).Count -eq $jn + 1) "$($r.Payload.say)"
$null = New-Item -ItemType Directory -Path $bdGone -Force

# --- the queue from the phone: now, skip, stop, retry, allow, continue, read ------------
$rowB = Get-ChatqRowById -Id $idBb -Provider claude
$jQ = (New-ChatqJob -Row $rowB -Prompt 'queued one' -Kind prompt).Job
$jN = (New-ChatqJob -Row $rowB -Prompt 'needs input' -Kind prompt).Job
Complete-ChatqJob $jN 'needs-input' ([pscustomobject]@{ kind = 'needs-input'; reason = 'asked' }) 'asked'
$jF = (New-ChatqJob -Row $rowB -Prompt 'failed one' -Kind prompt).Job
Complete-ChatqJob $jF 'failed' ([pscustomobject]@{ kind = 'failed'; reason = 'broke' }) 'broke'
$jR = (New-ChatqJob -Row $rowB -Prompt 'running one' -Kind prompt).Job
Set-ChatqJobState $jR 'running' 'test'
$script:ChatqBoardCache = $null
$b5 = (& $bdSend (& $bdSeal 'board' $null)).Payload
$qh = @{}
foreach ($q in @($b5.queue)) { $qh[[int]$q.n] = $q }
$chB = @($b5.open | Where-Object { $_.t -eq 'Radar viewer' })[0]
Check 'the board''s queue: each job with its handle, state and "sends"; the chat''s row carries its jobs' ($qh[[int]$jQ.seq].s -eq 'queued' -and $qh[[int]$jN.seq].e -eq 'needs you' -and
    $qh[[int]$jF.seq].s -eq 'failed' -and $qh[[int]$jR.seq].e -eq 'running now' -and $qh[[int]$jQ.seq].h -cmatch '^[a-z2-7]{6}$' -and @($chB.jobs).Count -eq 4) "$(@($b5.queue | ForEach-Object { "#$($_.n) $($_.s) $($_.e)" }) -join ' | ')"
$stQ = Get-ChatqReplyState
Check 'a job''s handle keeps the job as the board showed it' ($stQ.picks[$qh[[int]$jN.seq].h].mark -eq (Get-ChatqJobMark (Find-ChatqJob $jN.id -Exact)) -and
    $stQ.picks[$qh[[int]$jN.seq].h].mark -like '0|needs-input|*') "$($stQ.picks[$qh[[int]$jN.seq].h].mark)"
$jact = { param($act, $j, [int]$n = 0) & $bdSend (& $bdSeal $act ([ordered]@{ h = $qh[[int]$j.seq].h; n = $(if ($n) { $n } else { [int]$j.seq }) })) }
$r = & $jact 'now' $jQ
$wake = if (Test-Path -LiteralPath $script:ChatqWakePath) { (Get-Content -LiteralPath $script:ChatqWakePath -Raw).Trim() } else { '' }
Check 'Send now: the job to the front of its lane and the watcher told to stop waiting - as chatqrun -Now' ($r.Payload.ok -and (Find-ChatqJob $jQ.id).first -and $wake -eq 'now' -and
    $r.Payload.say -like "#$($jQ.seq) goes next*") "$($r.Payload.say) / wake '$wake'"
$r = & $jact 'skip' $jQ ([int]$jQ.seq + 100)
Check 'a job act whose number is not the handle''s job: refused' (-not $r.Payload.ok -and (Find-ChatqJob $jQ.id).state -eq 'queued') "$($r.Payload.say)"
& $bdQuiet
$r = & $jact 'skip' $jQ
Check 'Skip: skipped, and said' ($r.Payload.ok -and (Find-ChatqJob $jQ.id).state -eq 'skipped' -and $r.Payload.say -eq "#$($jQ.seq) skipped") "$($r.Payload.say)"
# a job queued for the same chat in the same second is that id with -2: a
# handle to the first, once it is gone, must never reach the second
$jSib = (New-ChatqJob -Row $rowB -Prompt 'the sibling' -Kind prompt).Job
$sibBase = [string]$jSib.id
Remove-Item -LiteralPath (Join-Path $script:ChatqQueueDir "$sibBase.json") -Force
$jSib.id = "$sibBase-2"
Save-ChatqJob $jSib
$sibGone = Invoke-ChatqJobAct 'skip' @{ jobId = $sibBase; seq = 9999 } 'acceptEdits'
$sibSeq = Invoke-ChatqJobAct 'skip' @{ jobId = $jSib.id; seq = [int]$jSib.seq + 1 } 'acceptEdits'
$fjs = @([pscustomobject]@{ id = '20260927-101500-ab12-2'; seq = 13 })
Check 'a stored id is only ever its own job: gone, its same-second sibling (-2) is not skipped in its place, nor on a number not the handle''s; a typed prefix still finds one' (
    -not $sibGone.Ok -and $sibGone.Say -eq '#9999 is gone - nothing to skip' -and -not $sibSeq.Ok -and (Find-ChatqJob $jSib.id -Exact).state -eq 'queued' -and
    $null -eq (Find-ChatqJob '20260927-101500-ab12' $fjs) -and $null -eq (Find-ChatqJob '20260927-101500-ab12' $fjs -Exact) -and
    (Find-ChatqJob '20260927-1015' $fjs).seq -eq 13 -and (Find-ChatqJob '20260927-101500-ab12-2' $fjs -Exact).seq -eq 13) "$($sibGone.Say) / $($sibSeq.Say)"
$r = & $jact 'allow' $jN
$jN2 = Find-ChatqJob $jN.id
Check 'Allow edits & continue: queued again in acceptEdits, a continue' ($r.Payload.ok -and $jN2.state -eq 'queued' -and $jN2.mode -eq 'acceptEdits' -and $r.Payload.say -like "#$($jN.seq) queued again in acceptEdits (continue)*") "$($r.Payload.say)"
$r = & $jact 'retry' $jF
Check 'Retry: the failed job queued again' ($r.Payload.ok -and (Find-ChatqJob $jF.id).state -eq 'queued') "$($r.Payload.say)"
$r = & $jact 'stop' $jR
Check 'Stop, no watcher alive: marked failed, and said' ($r.Payload.ok -and (Find-ChatqJob $jR.id).state -eq 'failed' -and $r.Payload.say -like "#$($jR.seq) marked failed*") "$($r.Payload.say)"
$hC = $b5.cut[0].h
$jn = @(Get-ChatqJobs).Count
$r = & $bdSend (& $bdSeal 'continue' ([ordered]@{ h = $hC }))
$jC = @(Get-ChatqJobs | Where-Object { $_.sessionId -eq $idBc -and $_.kind -eq 'continue' })[-1]
Check 'Continue at reset on a chat cut off: a continue queued for it, rule phone, capped, in its config dir' ($r.Payload.ok -and $jC -and @(Get-ChatqJobs).Count -eq $jn + 1 -and
    $jC.rule -eq 'phone' -and $jC.home -eq $claudeHome -and $r.Payload.say -like 'continue queued as #*' -and
    (& $bdLastJoin).Q['text'] -like 'continue queued as #*' -and -not (& $bdLastJoin).Q.ContainsKey('url')) "$($r.Payload.say) / $((& $bdLastJoin).Url)"
$r = & $bdSend (& $bdSeal 'continue' ([ordered]@{ h = $hC }))
Check 'and a second one while it waits: refused, nothing queued' (-not $r.Payload.ok -and $r.Payload.say -like "*#$($jC.seq) is queued*" -and @(Get-ChatqJobs).Count -eq $jn + 1) "$($r.Payload.say)"
# its cut-off marked as the reset ask's answers mark one: skipped later from
# the phone, auto-continue reads it declined, never a cut-off nobody touched
$cutC = @(Get-ChatqCutOffChats @() -Hours 24 | Where-Object { $_.Id -eq $idBc })[0]
$keyC = Get-ChatqCutKey $cutC
$mkC = if ($keyC) { Read-ChatqJson (Join-Path $script:ChatqAutoDir "$keyC.json") } else { $null }
$skC = Invoke-ChatqJobAct 'skip' @{ jobId = $jC.id; seq = [int]$jC.seq } 'acceptEdits'
$onCfg = [pscustomobject]@{ Mode = 'on'; On = $true; Since = (Get-Date).AddDays(-1); Chats = @{}; Streak = @{} }
$stMarked = Get-ChatqAutoState $cutC @(Get-ChatqJobs) @() $onCfg (Get-ChatqAutoMarkers) (Get-Date)
$stBare = Get-ChatqAutoState $cutC @(Get-ChatqJobs) @() $onCfg @{} (Get-Date)
Check 'Continue at reset marks its cut-off as the ask''s answers do; skipped from the phone, auto-continue reads it declined, the ask has it answered' (
    $mkC -and $mkC.answer -eq 'continue' -and $mkC.source -eq 'phone' -and @($mkC.seq) -contains [int]$jC.seq -and $mkC.sessionId -eq $idBc -and
    (Read-ChatqAskState)[$keyC] -and $skC.Ok -and $stMarked.State -eq 'declined' -and $stBare.State -eq 'ready') "$keyC / $($mkC | ConvertTo-Json -Compress) / $($skC.Say) / $($stMarked.State) $($stBare.State)"
# queued again, as the checks below found it: the scan leaves a chat with a job alone
Set-ChatqJobState (Find-ChatqJob $jC.id -Exact) 'queued' 'test: back for the scan below'
$full0 = [int](Get-ChatqReplyState).down.full
$n0 = $script:BdJoins.Count
$r = & $bdSend (& $bdSeal 'read' ([ordered]@{ h = $hA }))
Check 'Read the last answer, by the chat''s handle: the turn on the down topic, no push, counted as a whole answer' ($r.Payload.kind -eq 'reply' -and
    (@($r.Payload.parts | ForEach-Object { $_.s }) -join '|') -like '*Done: all good*' -and $script:BdJoins.Count -eq $n0 -and [int](Get-ChatqReplyState).down.full -eq $full0 + 1) "$($r.Payload | ConvertTo-Json -Compress -Depth 5)"
chatnotify -FullText off *> $null
$r = & $bdSend (& $bdSeal 'read' ([ordered]@{ h = $hA }))
chatnotify -FullText on *> $null
Check 'with whole answers off, Read the last answer by a handle is refused too, and says how to turn them on' ($r.Payload.kind -eq 'ack' -and -not $r.Payload.ok -and
    $r.Payload.say -like '*-FullText on*' -and $script:BdJoins.Count -eq $n0) "$($r.Payload.say)"
$r = & $bdSend (& $bdSeal 'status' $null)
Check 'Status: an ack with the queue''s status report' ($r.Payload.ok -and $r.Payload.act -eq 'status' -and $r.Payload.say -like 'chatq*') "$($r.Payload.say)"
$script:ChatqBoardCache = $null
# The list is the index's 30 newest, over a sandbox the whole run shares: a
# check that looks up $idBa in one stamps it first, so it is the newest
# however many chats were written since. A record with no turn and no mode
$bdNewest = { [System.IO.File]::AppendAllText($pBa, '{"type":"system","subtype":"test-stamp","timestamp":"' + (Get-Date).ToUniversalTime().ToString('o') + '"}' + "`n", $utf8) }
& $bdNewest
$lst = (& $bdSend (& $bdSeal 'list' $null)).Payload
# every chat listed has a handle, not only the one named
Check 'list (the chats and folders, not the overlay''s): chats with handles, their mode after the cap, folders chatq knows' ($lst.kind -eq 'list' -and @($lst.chats).Count -ge 3 -and
    @($lst.chats | Where-Object { $_.h -cnotmatch '^[a-z2-7]{6}$' }).Count -eq 0 -and @($lst.chats | Where-Object { $_.id -eq $idBa.Substring(0, 8) })[0].m -eq 'acceptEdits' -and
    @($lst.chats | Where-Object { $_.id -eq $idBa.Substring(0, 8) })[0].mc -eq $true -and @($lst.folders | Where-Object { $_.n -eq 'projBoard' }).Count -eq 1) (
    "$(@($lst.chats).Count) chats: " + (@($lst.chats | Select-Object -First 6 | ForEach-Object { "$($_.id) $($_.t) $($_.h) $($_.m) $($_.mc)" }) -join ' | ') + ' / ' + (@($lst.folders | ForEach-Object { $_.n }) -join ','))
# an Antigravity chat in the CLI's store is listed too, as p antigravity, in the mode a job for it
# runs in (agy's own, default)
$agLId = '01900000-0000-7000-8000-0000000000a1'
$agLDir = Join-Path $script:ChatAgyHome "brain\$agLId\.system_generated\logs"
$null = New-Item -ItemType Directory -Path $agLDir -Force
[System.IO.File]::WriteAllText((Join-Path $agLDir 'transcript.jsonl'), ('{"step_index":1,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"' + (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ') + '","content":"<USER_REQUEST>\nlisted agy question\n</USER_REQUEST>"}' + "`n"), $utf8)
$script:ChatqBoardCache = $null
$lstAg = (& $bdSend (& $bdSeal 'list' $null)).Payload
$lstAgRow = @($lstAg.chats | Where-Object { $_.id -eq $agLId.Substring(0, 8) })[0]
Check 'list: an Antigravity chat is listed with p antigravity, its mode the one a job for it runs in, a handle of its own' (
    $lstAgRow -and $lstAgRow.p -eq 'antigravity' -and $lstAgRow.m -eq 'default' -and $lstAgRow.h -cmatch '^[a-z2-7]{6}$' -and $lstAgRow.t -like '*listed agy question*') "$($lstAg.chats.Count) chats, row: $($lstAgRow | ConvertTo-Json -Compress)"
Remove-Item -LiteralPath (Join-Path $script:ChatAgyHome "brain\$agLId") -Recurse -Force -EA SilentlyContinue
$null = Sync-ChatIndex -Provider antigravity

# --- a chat or a job that went on at the PC since the board --------------------------------
$bdTyped = {
    # a prompt typed at the PC, as Claude Code writes one, now
    param([string]$Path, [string]$Id, [string]$Text)
    Start-Sleep -Milliseconds 30
    $u = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = $Text }
        uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); permissionMode = 'default'; cwd = $bdProj; sessionId = $Id }
    [System.IO.File]::AppendAllText($Path, ($u | ConvertTo-Json -Compress -Depth 6) + "`n", $utf8)
    Start-Sleep -Milliseconds 30
}
$null = Use-ChatqReplyState { param($st) $st.compose = @(); $st.composeRefusedAt = $null }
$idBm = '6f6f6f6f-6f6f-46f6-86f6-6f6f6f6f6f6f'
$pBm = New-FakeChat $bdProj $idBm 'Moved on' 2 @('begin') -Mode 'default'
$rowBm = Get-ChatqRowById -Id $idBm -Provider claude -Path $pBm
# the chat's handle, as a board or a list makes one
$bmChat = { (Register-ChatqPicks $bdRc @(@{ Key = "chat|$idBm"; Pick = @{ kind = 'chat'; sessionId = $idBm; provider = 'claude'; cwd = $bdProj; title = 'Moved on'; home = $claudeHome; path = $pBm } }))["chat|$idBm"] }
$hM = & $bmChat
& $bdTyped $pBm $idBm 'typed at the PC'
$jn = @(Get-ChatqJobs).Count
$r = & $bdSend (& $bdSeal 'send' ([ordered]@{ h = $hM; id = $idBm.Substring(0, 8); text = 'written for the old view' }))
Check 'send into a chat that took a prompt at the PC since the board: refused as out of date - the page asks again, the text kept - nothing queued' (
    -not $r.Payload.ok -and $r.Payload.say -eq 'that chat moved on at the PC - the list is out of date, refresh it' -and @(Get-ChatqJobs).Count -eq $jn) "$($r.Payload.say)"
& $bdQuiet
$r = & $bdSend (& $bdSeal 'continue' ([ordered]@{ h = $hM }))
Check 'Continue at reset the same: refused now, not queued and dropped later as already continued' (-not $r.Payload.ok -and
    $r.Payload.say -eq 'that chat moved on at the PC - the list is out of date, refresh it' -and @(Get-ChatqJobs).Count -eq $jn) "$($r.Payload.say)"
# the day's down messages used (-NoAck): no ack can go, so the push is all
# that says a send was refused - the page closed or the phone locked alike
$n0 = $script:BdJoins.Count
$null = Use-ChatqReplyState { param($st) $st.down = @{ day = (Get-Date).ToString('yyyy-MM-dd', [System.Globalization.CultureInfo]::InvariantCulture); full = 0; other = 200 } }
$r = & $bdSend (& $bdSeal 'send' ([ordered]@{ h = $hM; id = $idBm.Substring(0, 8); text = 'written for the old view' }))
$null = Use-ChatqReplyState { param($st) $st.down = @{ day = (Get-Date).ToString('yyyy-MM-dd', [System.Globalization.CultureInfo]::InvariantCulture); full = 0; other = 0 } }
Check 'a send refused as moved on with the day''s down messages used: no ack, but the push says it, with no link' ($null -eq $r.Payload -and @(Get-ChatqJobs).Count -eq $jn -and
    $script:BdJoins.Count -eq $n0 + 1 -and (& $bdLastJoin).Q['text'] -like '*moved on at the PC*' -and -not (& $bdLastJoin).Q.ContainsKey('url')) "$($r.Downs) downs / $((& $bdLastJoin).Url)"
# the chat's last answer read since: that is what the phone was shown last
$bmA = [ordered]@{ parentUuid = $null; isSidechain = $false; message = [ordered]@{ model = 'claude-opus-5'; id = 'msg_bm'; type = 'message'; role = 'assistant'
        content = @([ordered]@{ type = 'text'; text = 'answered at the PC' }); stop_reason = 'end_turn' }
    type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); cwd = $bdProj; sessionId = $idBm }
[System.IO.File]::AppendAllText($pBm, ($bmA | ConvertTo-Json -Compress -Depth 8) + "`n", $utf8)
& $bdQuiet
$r = & $bdSend (& $bdSeal 'read' ([ordered]@{ h = $hM }))
$r2 = & $bdSend (& $bdSeal 'send' ([ordered]@{ h = $hM; id = $idBm.Substring(0, 8); text = 'written after reading it' }))
Check 'Read the last answer after the prompt at the PC: a send judged from then, and it goes' ($r.Payload.kind -eq 'reply' -and $r2.Payload.ok -and
    @(Get-ChatqJobs).Count -eq $jn + 1) "$($r.Payload.kind) / $($r2.Payload.say)"
# a board kept for its 10 s is dropped by the refusal: the one asked next is built afresh
$script:ChatqBoardCache = $null
$null = & $bdSend (& $bdSeal 'board' $null)
$cached = [bool]$script:ChatqBoardCache
& $bdTyped $pBm $idBm 'typed at the PC again'
& $bdQuiet
$r = & $bdSend (& $bdSeal 'send' ([ordered]@{ h = $hM; id = $idBm.Substring(0, 8); text = 'old view again' }))
Check 'an out of date refusal drops the board kept in memory, so the next is built with fresh handles' ($cached -and -not $r.Payload.ok -and $null -eq $script:ChatqBoardCache) "$cached / $($r.Payload.say)"
$hM = & $bmChat
$r = & $bdSend (& $bdSeal 'send' ([ordered]@{ h = $hM; id = $idBm.Substring(0, 8); text = 'written for the new view' }))
Check 'the board asked for again, the send goes' ($r.Payload.ok -and @(Get-ChatqJobs).Count -eq $jn + 2) "$($r.Payload.say)"
# jobs the board showed, changed at the PC since
$jBf = (New-ChatqJob -Row $rowBm -Prompt 'failed here' -Kind prompt).Job
Complete-ChatqJob $jBf 'failed' ([pscustomobject]@{ kind = 'failed'; reason = 'broke' }) 'broke'
$jBn = (New-ChatqJob -Row $rowBm -Prompt 'asks here' -Kind prompt).Job
Complete-ChatqJob $jBn 'needs-input' ([pscustomobject]@{ kind = 'needs-input'; reason = 'asked' }) 'asked'
$script:ChatqBoardCache = $null
$b6 = (& $bdSend (& $bdSeal 'board' $null)).Payload
$qm = @{}
foreach ($q in @($b6.queue)) { $qm[[int]$q.n] = $q }
$null = Reset-ChatqJob (Find-ChatqJob $jBf.id -Exact)
& $bdQuiet
$r = & $bdSend (& $bdSeal 'skip' ([ordered]@{ h = $qm[[int]$jBf.seq].h; n = [int]$jBf.seq }))
Check 'Skip on a failed job the PC queued again since the board: refused as out of date, the requeue kept' (-not $r.Payload.ok -and
    $r.Payload.say -eq "#$($jBf.seq) is queued now - the list is out of date, refresh it" -and (Find-ChatqJob $jBf.id -Exact).state -eq 'queued') "$($r.Payload.say)"
& $bdTyped $pBm $idBm 'answered at the PC'
& $bdQuiet
$r = & $bdSend (& $bdSeal 'allow' ([ordered]@{ h = $qm[[int]$jBn.seq].h; n = [int]$jBn.seq }))
$jBn2 = Find-ChatqJob $jBn.id -Exact
Check 'Allow edits & continue on a job answered in its chat at the PC: refused, no mode raised, the job closed as answered there' (-not $r.Payload.ok -and
    $r.Payload.say -eq "#$($jBn.seq) was answered in the chat at the PC and is closed - the list is out of date, refresh it" -and $jBn2.state -eq 'skipped' -and
    -not $jBn2.mode -and $jBn2.result.reason -eq 'answered in the chat') "$($r.Payload.say) / $($jBn2.state) $($jBn2.mode)"
$jBf2 = (New-ChatqJob -Row $rowBm -Prompt 'failed again' -Kind prompt).Job
Complete-ChatqJob $jBf2 'failed' ([pscustomobject]@{ kind = 'failed'; reason = 'broke' }) 'broke'
$script:ChatqBoardCache = $null
$b7 = (& $bdSend (& $bdSeal 'board' $null)).Payload
$hF2 = @($b7.queue | Where-Object { [int]$_.n -eq [int]$jBf2.seq })[0].h
& $bdTyped $pBm $idBm 'went on at the PC'
& $bdQuiet
$r = & $bdSend (& $bdSeal 'retry' ([ordered]@{ h = $hF2; n = [int]$jBf2.seq }))
Check 'Retry on a failed job whose chat took a prompt since the board: refused, nothing sent into it' (-not $r.Payload.ok -and
    $r.Payload.say -eq "the chat of #$($jBf2.seq) moved on at the PC - the list is out of date, refresh it" -and (Find-ChatqJob $jBf2.id -Exact).state -eq 'failed') "$($r.Payload.say)"
# one job maker for the board's send and an alert reply's prompt
# (New-ChatqPhoneJob, which Invoke-ChatqReply's prompt case calls): the
# reply's words for its text, the old job's mode in place of the chat's
# own, that one winning when it ranks lower and a prompt went in since,
# and the cap over both
$pjEmpty = New-ChatqPhoneJob -Row $rowBm -Text '  ' -Cap 'acceptEdits' -Noun reply
$pjLong = New-ChatqPhoneJob -Row $rowBm -Text ('x' * 8001) -Cap 'acceptEdits' -Noun reply
$pjOld = New-ChatqPhoneJob -Row $rowBm -Text 'in the old job''s mode' -Cap 'acceptEdits' -Mode 'acceptEdits'
$pjOwn = New-ChatqPhoneJob -Row $rowBm -Text 'typed into since' -Cap 'acceptEdits' -Mode 'acceptEdits' -OwnIfLower
$pjCap = New-ChatqPhoneJob -Row $rowBm -Text 'above the cap' -Cap 'acceptEdits' -Mode 'bypassPermissions'
Check 'New-ChatqPhoneJob, the reply''s job maker too: its words for an empty or long reply; the old job''s mode, the chat''s own when lower and typed into since, the cap over both' (
    $pjEmpty.Error -eq 'an empty reply - nothing queued' -and $pjLong.Error -eq 'that reply is 8001 characters, 8000 at most - nothing queued' -and
    $pjOld.Job.mode -eq 'acceptEdits' -and $pjOld.Note -eq '' -and $pjOld.Job.rule -eq 'phone' -and
    $pjOwn.Job.mode -eq 'default' -and $pjOwn.Note -eq ' - runs in default, the chat''s own at the PC' -and
    $pjCap.Job.mode -eq 'acceptEdits' -and $pjCap.Note -eq ' - runs in acceptEdits, the phone''s limit') (
    "$($pjEmpty.Error) / $($pjLong.Error) / $($pjOld.Job.mode)$($pjOld.Note) / $($pjOwn.Job.mode)$($pjOwn.Note) / $($pjCap.Job.mode)$($pjCap.Note)")
# a second tap's copy - the same words, sealed afresh - while the first is
# queued or running is dropped; once it ran, or in other words, it queues
$pjTwice = New-ChatqPhoneJob -Row $rowBm -Text ' in the old job''s mode ' -Cap 'acceptEdits' -Noun reply
Set-ChatqJobState $pjOld.Job 'running' 'test'
$pjRun = New-ChatqPhoneJob -Row $rowBm -Text 'in the old job''s mode' -Cap 'acceptEdits'
$pjCase = New-ChatqPhoneJob -Row $rowBm -Text 'In the old job''s mode' -Cap 'acceptEdits'
Set-ChatqJobState $pjOld.Job 'done' 'test'
$pjAfter = New-ChatqPhoneJob -Row $rowBm -Text 'in the old job''s mode' -Cap 'acceptEdits'
Check 'New-ChatqPhoneJob drops the same words for the chat while the first is queued or running, and says which; other words, or the first done, queue' (
    $pjTwice.Error -eq "the same reply is already queued as #$($pjOld.Job.seq) - nothing queued" -and -not $pjTwice.Job -and
    $pjRun.Error -eq "the same message is already queued as #$($pjOld.Job.seq) - nothing queued" -and
    $pjCase.Job -and -not $pjCase.Error -and $pjAfter.Job -and -not $pjAfter.Error) "$($pjTwice.Error) / $($pjRun.Error) / $($pjCase.Error) / $($pjAfter.Error)"
foreach ($j in @(Get-ChatqJobs | Where-Object { $_.sessionId -eq $idBm })) { $null = Remove-ChatqJob $j 'test' }
Remove-Item -LiteralPath $pBm -Force -EA SilentlyContinue
# an open chat's mode, read with its title and prompt
# (Update-ChatOverlayText): the newest a typed prompt names, kept while the
# transcript grows by records that name none; on its overlay row as mode
$idBo = '7a7a7a7a-7a7a-47a7-87a7-7a7a7a7a7a7a'
# a long tool result after the prompt, and a grown transcript read on from
# where the last read ended: the part read next names no mode
$pBo = New-FakeChat $bdProj $idBo 'Mode chat' 0.1 @('begin') -Mode 'acceptEdits' -PadBytes 70000
$boCtx = New-ChatOverlayContext
$boSess = [pscustomobject]@{ SessionId = $idBo; Cwd = $bdProj; Status = 'idle'; Pid = 4848 }
Update-ChatOverlayText $boCtx $boSess
$boM1 = $boCtx.Text[$idBo].Mode
[System.IO.File]::AppendAllText($pBo, (([ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o')
                message = [ordered]@{ role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'more' }) }; cwd = $bdProj; sessionId = $idBo }) | ConvertTo-Json -Compress -Depth 6) + "`n", $utf8)
Update-ChatOverlayText $boCtx $boSess
$boM2 = $boCtx.Text[$idBo].Mode
[System.IO.File]::AppendAllText($pBo, (([ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = 'into plan' }
                uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); permissionMode = 'plan'; cwd = $bdProj; sessionId = $idBo }) | ConvertTo-Json -Compress -Depth 6) + "`n", $utf8)
Update-ChatOverlayText $boCtx $boSess
$boM3 = $boCtx.Text[$idBo].Mode
$boRow = @(Get-ChatOverlayRows -Sessions @($boSess) -Texts $boCtx.Text -Now (Get-Date))[0]
Check 'an open chat''s mode: read with its title, kept while the transcript grows by records naming none, the newest a prompt names, on its overlay row' (
    $boM1 -eq 'acceptEdits' -and $boM2 -eq 'acceptEdits' -and $boM3 -eq 'plan' -and $boRow.mode -eq 'plan') "$boM1 $boM2 $boM3 / $($boRow.mode)"
Remove-Item -LiteralPath $pBo -Force -EA SilentlyContinue
# a turn mid-way when the overlay starts: over 256 KB of tool output since
# the prompt, and the last-prompt record near the end - the first block has
# the prompt and the title but no mode, and the read goes on for it; the
# other readers stop at the prompt and title as ever
$idBl = '7b7b7b7b-7b7b-47b7-87b7-7b7b7b7b7b7b'
$pBl = New-FakeChat $bdProj $idBl 'Long turn' 0.1 @('build it all') -Mode 'plan' -PadBytes 300000
[System.IO.File]::AppendAllText($pBl, (([ordered]@{ type = 'last-prompt'; lastPrompt = 'build it all'; sessionId = $idBl } | ConvertTo-Json -Compress) + "`n"), $utf8)
$blPlain = Find-ChatTailRecords $pBl
$blCtx = New-ChatOverlayContext
Update-ChatOverlayText $blCtx ([pscustomobject]@{ SessionId = $idBl; Cwd = $bdProj; Status = 'busy'; Pid = 4849 })
$blT = $blCtx.Text[$idBl]
Check 'an open chat''s mode on the first read past 256 KB of tool output after its prompt; a read not asking for it stops at prompt and title' (
    $blT.Mode -eq 'plan' -and $blT.Prompt -eq 'build it all' -and $blPlain.Prompt -eq 'build it all' -and -not $blPlain.Mode -and $blPlain.Scanned -le 262144) (
    "$($blT.Mode) $($blT.Prompt) / $($blPlain.Mode) $($blPlain.Scanned)")
Remove-Item -LiteralPath $pBl -Force -EA SilentlyContinue
& $bdQuiet

# --- read on an alert, and the scan with no overlay --------------------------------------
$liveJob = ConvertTo-ChatqLiveJob @{ sessionId = $idBa; title = 'Parser'; path = $pBa; cwd = $bdProj; home = $claudeHome }
$ra = New-ChatqReplyAlert -Event 'done' -Job $liveJob -Rc $bdRc
$n0 = $script:BdJoins.Count
$script:BdSeq++
$script:BdFeed = ([ordered]@{ id = "bdmsg$($script:BdSeq)"; time = 1; event = 'message'; topic = 't'; message = (Protect-ChatqReplyMessage -Key $bdKey -Aid $ra.Aid -Act read) } | ConvertTo-Json -Compress)
$script:BdDown.Clear()
$null = Invoke-ChatqReplyPoll -Force
$rd = @($script:BdDown | Where-Object { $_.Headers['X-Title'] -eq $ra.Aid })[0]
$rdo = if ($rd) { (Unprotect-ChatqDownMessage $rd.Body $bdD $ra.Aid).Payload } else { $null }
Check 'read on a live alert: the whole answer on the down topic under the alert''s id, no push, a use of the alert counted' ($rdo.kind -eq 'reply' -and $rdo.ref -eq $ra.Aid -and
    $script:BdJoins.Count -eq $n0 -and (Get-ChatqReplyState).alerts[$ra.Aid].uses -eq 1) "$($script:BdDown.Count) downs"
# the link made again as the whole answer goes (Update-ChatqReplyFull) keeps
# what the first one carried: a soon usage alert's w=1, a permission card's r=
$raU = New-ChatqReplyAlert -Event 'usage' -Job $null -Rc $bdRc -UsageKind soon
Update-ChatqReplyFull $bdRc $raU 'usage' $null
$raP = New-ChatqReplyAlert -Event 'permission' -Job $liveJob -Rc $bdRc -Card '{"v":1,"t":"Bash","w":"git push","u":1,"h":"AAAAAAAAAAAAAAAAAAAAAA"}'
$cardWas = [regex]::Match([string]$raP.Link, '[#&]r=([^&]+)').Groups[1].Value
Update-ChatqReplyFull $bdRc $raP 'permission' $liveJob
Check 'a link made again after the whole answer keeps a soon alert''s w=1 and a permission card''s r=, and adds neither to the other' (
    [string]$raU.Link -match '[#&]w=1(&|$)' -and [string]$raU.Link -notmatch '[#&]r=' -and $cardWas -like 'chatq1c.*' -and
    [string]$raP.Link -match ('[#&]r=' + [regex]::Escape($cardWas) + '(&|$)') -and [string]$raP.Link -notmatch '[#&]w=') "$($raU.Link) | $($raP.Link)"
# the overlay's snapshot old: the board scans instead, and says so
$idBd = 'b3b3b3b3-b3b3-4b3b-8b3b-b3b3b3b3b3b3'
$pBd = New-FakeChat $bdProj $idBd 'Scan cut chat' 0.1 @('scan me') -CutOff -ResetsAt ([DateTimeOffset]::UtcNow.AddHours(3).ToUnixTimeSeconds())
$old = [ordered]@{} + $snap
$old.at = $nowMs - 600000
Save-ChatqText $script:ChatOverlayPath ($old | ConvertTo-Json -Depth 8 -Compress)
$sessDir = Join-Path $claudeHome 'sessions'
$null = New-Item -ItemType Directory -Path $sessDir -Force
Save-ChatqText (Join-Path $sessDir '4747.json') (@{ pid = 4747; sessionId = $idBb; cwd = $bdProj; status = 'waiting'; waitingFor = 'permission'; kind = 'interactive'; entrypoint = 'claude-vscode'; updatedAt = $nowMs } | ConvertTo-Json -Compress)
$script:ChatqAliveSeam = { param($e) [string]$e.SessionId -eq $idBb }
# auto-continue on, as the overlay's pass would word it: the scan's cut-off
# rows carry its state too (Get-ChatqAutoRowStates)
$bdAutoWas = (Get-ChatqAutoConfig -Fresh).Mode
$null = Set-ChatqAutoContinue -Value on
$null = Update-ChatqAutoState { param($v) $v.Since = (Get-Date).AddHours(-3) }
try { $scan = (Get-ChatqPhoneBoard).Body }
finally {
    $script:ChatqAliveSeam = $bdWas.Alive; Remove-Item -LiteralPath (Join-Path $sessDir '4747.json') -Force -EA SilentlyContinue
    $null = Set-ChatqAutoContinue -Value $bdAutoWas
}
$scanOpen = @($scan.open | ForEach-Object { "$($_.state):$($_.t)" }) -join '|'
$scanCut = @($scan.cut | Where-Object { $_.t -eq 'Scan cut chat' })[0]
Check 'a scan''s rows offer no mark - only a running overlay keeps the dots - a waiting chat Open alone, a cut-off Open, Archive and Delete' (
    (@($scan.open[0].acts) -join ',') -eq 'open' -and (@($scanCut.acts) -join ',') -eq 'open,archive,delete') "$(@($scan.open[0].acts) -join ',') / $(@($scanCut.acts) -join ',')"
Check 'no fresh snapshot: the scan - the registry''s open chats with their titles, the chats the limit cut off, and "from" scan for the page to say so' ($scan.from -eq 'scan' -and
    $scanOpen -eq 'waiting:Radar viewer' -and @($scan.cut | Where-Object { $_.t -eq 'Scan cut chat' -and $_.reset }).Count -eq 1 -and
    -not @($scan.cut | Where-Object { $_.t -eq 'Plugin unification' }).Count -and $scan.open[0].where -eq 'vscode') "$scanOpen / cut $(@($scan.cut | ForEach-Object { "$($_.t) $($_.reset)" }) -join ',')"
Check 'the scan''s cut-off says what auto-continue does with it, as the overlay''s row does: short on the row, in full for the chat view' (
    $scanCut.d -like 'resets *' -and $scanCut.d -notlike 'cut off*' -and $scanCut.al -like "cut off - resets * $($script:ChatqDot) auto-continue queues it") "$($scanCut.d) / $($scanCut.al)"
# a scan is kept 40 s and built on again: its chats' rows as they were, but
# the queue, and each row's jobs, read afresh at every ask past the 10 s a
# board is sent again as it is; its cut-off look reads no transcript twice
$script:ChatqBoardCache = $null
$script:BdScans = 0
$bdScanFn = ${function:Get-ChatqBoardScan}
$script:BdScanFnRef = $bdScanFn
${function:Get-ChatqBoardScan} = { param([datetime]$Now = (Get-Date)) $script:BdScans++; & $script:BdScanFnRef -Now $Now }
try {
    $sa1 = Get-ChatqPhoneBoardAnswer $bdRc 'scanaaaaaa'
    $reads1 = $script:ChatqCutOffReads
    $sa1b = Get-ChatqPhoneBoardAnswer $bdRc 'scanabbbbb'
    # a job queued by itself since - no act from the phone drops the board
    $jK = (New-ChatqJob -Row (Get-ChatqRowById -Id $idBd -Provider claude -Path $pBd) -Prompt 'queued after the scan' -Kind prompt).Job
    $script:ChatqBoardCache.At = (Get-Date).AddSeconds(-25)
    $script:ChatqBoardCache.ScanAt = (Get-Date).AddSeconds(-25)
    $sa2 = Get-ChatqPhoneBoardAnswer $bdRc 'scanbbbbbb'
    $scans2 = $script:BdScans
    $script:ChatqBoardCache.At = (Get-Date).AddSeconds(-45)
    $script:ChatqBoardCache.ScanAt = (Get-Date).AddSeconds(-45)
    $sa3 = Get-ChatqPhoneBoardAnswer $bdRc 'scancccccc'
}
finally { ${function:Get-ChatqBoardScan} = $bdScanFn }
$sa2Cut = @($sa2.Body.cut | Where-Object { $_.t -eq 'Scan cut chat' })[0]
Check 'a board from a scan: sent again within 10 s; 25 s on built again from the same scan with the queue as it is now - a job queued since on its chat''s row; 45 s on scanned again, no transcript read twice' (
    $sa1.Body.from -eq 'scan' -and -not $sa1.Cached -and $sa1b.Cached -and -not $sa2.Cached -and $scans2 -eq 1 -and $sa2.Body.ref -eq 'scanbbbbbb' -and
    @($sa2.Body.queue | Where-Object { [int]$_.n -eq [int]$jK.seq }).Count -eq 1 -and @($sa2Cut.jobs | Where-Object { [int]$_.n -eq [int]$jK.seq }).Count -eq 1 -and
    -not @($sa1.Body.queue | Where-Object { [int]$_.n -eq [int]$jK.seq }).Count -and -not $sa3.Cached -and $script:BdScans -eq 2 -and $script:ChatqCutOffReads -eq $reads1) (
    "$($sa1.Cached) $($sa1b.Cached) $($sa2.Cached) $($sa3.Cached) / scans $scans2 then $($script:BdScans) / reads $reads1 then $($script:ChatqCutOffReads)")
$null = Remove-ChatqJob (Find-ChatqJob $jK.id -Exact) 'test'
$script:ChatqBoardCache = $null
Remove-Item -LiteralPath $script:ChatOverlayPath -Force -EA SilentlyContinue
# a tab a VS Code window's reload brought back, no process behind it
# (extension.js writeTabs): a row of the scan as of the overlay's pass, out
# of its Recent
$bdTabsFile = Join-Path $script:ChatOverlayOpenTabsDir "$PID.json"
$null = New-Item -ItemType Directory -Path $script:ChatOverlayOpenTabsDir -Force
$bdTabStart = [DateTimeOffset]::new((Get-Process -Id $PID).StartTime).ToUnixTimeMilliseconds()
[System.IO.File]::WriteAllText($bdTabsFile, ([ordered]@{ v = 1; pid = $PID; started = $bdTabStart; window = 'projBoard'
            tabs = @([ordered]@{ sessionId = $idBa; cwd = $bdProj; label = 'tab label only' }) } | ConvertTo-Json -Compress -Depth 5), $utf8)
$script:ChatqAliveSeam = { param($e) $false }
try { $bsT = Get-ChatqBoardScan }
finally { $script:ChatqAliveSeam = $bdWas.Alive; Remove-Item -LiteralPath $bdTabsFile -Force -EA SilentlyContinue }
$bsRow = @($bsT.rows | Where-Object { $_.key -eq "s:$idBa" })[0]
Check 'the board''s scan: a VS Code tab with no process an idle open row, titled from its transcript, with no pids - not in Recent' (
    $bsRow -and $bsRow.tab -and $bsRow.status -eq 'idle' -and $bsRow.where -eq 'vscode' -and @($bsRow.pids).Count -eq 0 -and $bsRow.title -like 'Parser*' -and
    $bsRow.project -eq 'projBoard' -and -not @($bsT.recent | Where-Object { $_.sessionId -eq $idBa }).Count) (
    "$($bsRow | ConvertTo-Json -Compress -Depth 4) / $(@($bsT.rows | ForEach-Object { $_.key }) -join ',')")
# usage: stale from 10 minutes on, by the figure's own time - whatever the
# overlay's flag says - and in the scan's own rows
$bdUseT = Get-Date
$bdUse = { param($ago, $flag) [pscustomobject]@{ provider = 'Claude'; stale = $flag; status = ''; windows = @([pscustomobject]@{ label = '5h'; percent = 37 })
        at = $(if ($null -ne $ago) { [DateTimeOffset]::new($bdUseT.AddMinutes(-$ago)).ToUnixTimeMilliseconds() }) } }
$bdUseB = (ConvertTo-ChatqPhoneBoard -Snap ([pscustomobject]@{ rows = @(); recent = @(); header = [pscustomobject]@{ usage = @((& $bdUse 9 $true), (& $bdUse 11 $false), (& $bdUse $null $true)) } }) -Jobs @() -Now $bdUseT).Body
$bdUseFn = ${function:Get-ChatqUsage}
${function:Get-ChatqUsage} = {
    $w = [pscustomobject]@{ Label = '5h'; Percent = 37.0; ResetsAt = $null; Severity = '' }
    foreach ($m in 9, 11, $null) { [pscustomobject]@{ Provider = 'Claude'; Parts = @('5h 37%'); Windows = @($w); AsOf = '12:00'; AsOfAt = $(if ($m) { $bdUseT.AddMinutes(-$m) }) } }
}
try { $bdUseS = Get-ChatqBoardScan -Now $bdUseT }
finally { ${function:Get-ChatqUsage} = $bdUseFn }
Check 'the board''s usage: a figure 11 minutes old is stale, one 9 minutes old is not, by its own time; with no time, as the overlay says - a scan''s entry with none is not stale' (
    (@($bdUseB.usage | ForEach-Object { $_.stale }) -join ',') -eq 'False,True,True' -and (@($bdUseS.header.usage | ForEach-Object { $_.stale }) -join ',') -eq 'False,True,False' -and
    $null -eq @($bdUseS.header.usage)[2].at) (
    "$(@($bdUseB.usage | ForEach-Object { $_.stale }) -join ',') / $(@($bdUseS.header.usage | ForEach-Object { $_.stale }) -join ',')")
# with no overlay the board's figure comes from the tools' own caches, shaped
# as the panel shapes it: each window's reset, the server's colour and the
# watcher's limit, none of them from a window that has ended
$bdCjWas = Read-TestFile (Join-Path $claudeHome '.claude.json')
$bdBlocksFn = ${function:Get-ChatqBlocks}
$bdAhead = [DateTimeOffset]::new([DateTime]::UtcNow.Date.AddDays(3), [TimeSpan]::Zero)
[System.IO.File]::WriteAllText((Join-Path $claudeHome '.claude.json'), ('{"cachedUsageUtilization":{"fetchedAtMs":' + [DateTimeOffset]::Now.AddMinutes(-1).ToUnixTimeMilliseconds() +
    ',"utilization":{"limits":[{"kind":"session","percent":80,"resets_at":"' + $bdAhead.ToString('o') + '","severity":"warning"},' +
    '{"kind":"weekly_all","percent":42,"resets_at":"' + $bdAhead.ToString('o') + '","severity":"normal"},' +
    '{"kind":"weekly_scoped","percent":100,"resets_at":"' + [DateTimeOffset]::Now.AddHours(-1).ToString('o') + '","severity":"critical","scope":{"model":{"display_name":"Opus"}}}]}}}'), $utf8)
${function:Get-ChatqBlocks} = { @{ claude = [pscustomobject]@{ Until = (Get-Date).AddDays(2); Type = 'weekly_all' } } }
try {
    $bdKeptB = (ConvertTo-ChatqPhoneBoard -Snap (Get-ChatqBoardScan) -Jobs @() -Now (Get-Date)).Body
}
finally { ${function:Get-ChatqBlocks} = $bdBlocksFn; Restore-TestFile (Join-Path $claudeHome '.claude.json') $bdCjWas }
$bdKept = @(@($bdKeptB.usage | Where-Object { $_.p -eq 'Claude' })[0].parts)
$bdKeptSay = @($bdKept | ForEach-Object { "$($_.w) $($_.pct) $([bool]$_.reset) $($_.sev) $($_.limited)" }) -join '|'
Check 'the board''s scan keeps each window''s reset and colour and the watcher''s limit; a window past its reset is empty, with no reset and no colour of its own' (
    $bdKeptSay -eq '5h 80 True warning False|week 42 True critical True|Opus week 0 False normal False' -and $bdKept[0].reset -eq (ConvertTo-ChatqIso $bdAhead.LocalDateTime)) "$bdKeptSay / $($bdKept[0].reset)"
# a window with a folder and no chat (extension.js writeTabs: tabs [] with
# folders): the scan carries it as ui.windows, and the board as windows - a
# row with no folder says g ''
$bdOtherWin = Join-Path (Join-Path $sb 'work') 'projOther'
[System.IO.File]::WriteAllText($bdTabsFile, ([ordered]@{ v = 1; pid = $PID; started = $bdTabStart; window = 'projEmpty'
            folders = @($bdEmptyWin, $bdOtherWin); tabs = @() } | ConvertTo-Json -Compress -Depth 5), $utf8)
$script:ChatqAliveSeam = { param($e) $false }
try { $bsW = Get-ChatqBoardScan }
finally { $script:ChatqAliveSeam = $bdWas.Alive; Remove-Item -LiteralPath $bdTabsFile -Force -EA SilentlyContinue }
$bsWb = (ConvertTo-ChatqPhoneBoard -Snap $bsW -Jobs @() -Now (Get-Date)).Body
$bsNoCwd = (ConvertTo-ChatqPhoneBoard -Snap ([pscustomobject]@{ rows = @([ordered]@{ key = 's:x'; kind = 'session'; chat = 'idle'; sessionId = $idBa; title = 'No folder'; prompt = 'no folder here'; project = ''; cwd = $null; since = $nowMs }); recent = @() }) -Jobs @() -Now (Get-Date)).Body
Check 'the board''s scan with a tabs [] file that has folders: ui.windows one per folder, the board''s windows both (no chat is in them); a row with no cwd says g ''''' (
    @($bsW.ui.windows).Count -eq 2 -and $bsW.ui.windows[0].Window -eq 'projEmpty' -and @($bsWb.windows).Count -eq 2 -and $bsWb.windows[0].n -ceq 'projEmpty' -and $bsWb.windows[0].g -ceq $bdGe -and
    $bsWb.windows[1].n -ceq 'projOther' -and $bsWb.windows[1].g -ceq $bdOtherWin.Replace('\', '/').ToLowerInvariant() -and @($bsNoCwd.open).Count -eq 1 -and $bsNoCwd.open[0].g -ceq '' -and @($bsNoCwd.windows).Count -eq 0 -and
    $bsNoCwd.dirs.Count -eq 0 -and $bsWb.dirs[$bsWb.windows[1].g] -ceq $bdOtherWin.Replace('\', '/')) (
    "$($bsW.ui | ConvertTo-Json -Compress -Depth 4) / $($bsWb.windows | ConvertTo-Json -Compress)")
# the list's folders: one on another machine is offered, never looked at -
# a share asleep would hold the watcher's tick
$csWas = Read-TestFile $script:ChatConsoleStatePath
Save-ChatqJson $script:ChatConsoleStatePath ([pscustomobject]@{ folders = @('\\nohost.invalid\share\farproj', $bdProj) })
try { $lsNet = Get-ChatqPhoneList $bdRc -Quick }
finally { Restore-TestFile $script:ChatConsoleStatePath $csWas }
Check 'the list: a folder on another machine is offered without a look at it (Test-ChatOverlayFolder)' (@($lsNet.Body.folders | Where-Object { $_.n -eq 'farproj' }).Count -eq 1) "$(@($lsNet.Body.folders | ForEach-Object { $_.n }) -join ',')"
# the list's order and times: when each chat was last at work, the index's
# When - not its file's write time, which opening a chat moves with nothing
# said in it
$lsDir = Join-Path (Join-Path $claudeHome 'projects') (Get-Slug $bdProj)
$lsLine = { param($id, $min) '{"type":"user","cwd":' + (ConvertTo-Json $bdProj) + ',"message":{"role":"user","content":"ask ' + $id.Substring(0, 4) + '"},"sessionId":"' + $id + '","timestamp":"' + (Get-Date).AddMinutes(-$min).ToUniversalTime().ToString('o') + '"}' }
# the list names a chat by its first 8 characters: the two apart there
$idLsOpened = '5c5c5c5c-5c5c-45c5-85c5-5c5c5c5c5c01'
$idLsSaid = '6c6c6c6c-6c6c-46c6-86c6-6c6c6c6c6c02'
$pLsOpened = Join-Path $lsDir "$idLsOpened.jsonl"
$pLsSaid = Join-Path $lsDir "$idLsSaid.jsonl"
[System.IO.File]::WriteAllText($pLsSaid, (& $lsLine $idLsSaid 0.5) + "`n", $utf8)
[System.IO.File]::SetLastWriteTime($pLsSaid, (Get-Date).AddMinutes(-0.5))
# last at work a minute ago, opened just now
[System.IO.File]::WriteAllText($pLsOpened, (& $lsLine $idLsOpened 1) + "`n" + '{"type":"cost-state"}' + "`n", $utf8)
$lsW = Get-ChatqPhoneList $bdRc
$lsIds = @($lsW.Body.chats | ForEach-Object { [string]$_.id })
$lsOpenedRow = @($lsW.Body.chats | Where-Object { $_.id -eq $idLsOpened.Substring(0, 8) })[0]
$lsOpenedAt = if ($lsOpenedRow) { ConvertTo-ChatqDate $lsOpenedRow.a } else { $null }
Check 'the list: by when each chat was last at work - one only opened since sits below one at work after it, its time its last turn''s' (
    $lsOpenedRow -and [array]::IndexOf($lsIds, $idLsSaid.Substring(0, 8)) -ge 0 -and
    [array]::IndexOf($lsIds, $idLsSaid.Substring(0, 8)) -lt [array]::IndexOf($lsIds, $idLsOpened.Substring(0, 8)) -and
    [Math]::Abs(((Get-Date).AddMinutes(-1) - $lsOpenedAt).TotalSeconds) -lt 10) "$($lsIds -join ',') / $lsOpenedAt"
Remove-Item -LiteralPath $pLsOpened, $pLsSaid -Force -EA SilentlyContinue
# a chat whose project folder was renamed: Claude Code moved its transcript,
# and the index, not synced since (-Quick), still names the old path - the
# list shows its folder and mode from where the file is now, and the pick
# carries that path
$idLsMv = '7c7c7c7c-7c7c-47c7-87c7-7c7c7c7c7c03'
$pLsMv = Join-Path $lsDir "$idLsMv.jsonl"
[System.IO.File]::WriteAllText($pLsMv, (& $lsLine $idLsMv 0.2).Replace('{"type":"user",', '{"type":"user","permissionMode":"plan",') + "`n", $utf8)
$null = Sync-ChatIndex -Provider claude
$lsMvDir = Join-Path (Join-Path $claudeHome 'projects') 'renamed-projBoard'
$null = New-Item -ItemType Directory -Path $lsMvDir -Force
$pLsMvNew = Join-Path $lsMvDir "$idLsMv.jsonl"
Move-Item -LiteralPath $pLsMv -Destination $pLsMvNew
$lsMv = Get-ChatqPhoneList $bdRc -Quick
$lsMvRow = @($lsMv.Body.chats | Where-Object { $_.id -eq $idLsMv.Substring(0, 8) })[0]
$lsMvPick = @($lsMv.Items | Where-Object { $_.Key -eq "chat|$idLsMv" })[0].Pick
Check 'the list with -Quick: a chat whose transcript moved with its folder''s rename, the index not synced since, shows its folder and mode, and is picked at its new path' (
    $lsMvRow -and $lsMvRow.f -eq (Split-Path $bdProj -Leaf) -and $lsMvRow.known -and $lsMvPick.path -eq $pLsMvNew) "$($lsMvRow | ConvertTo-Json -Compress) / $($lsMvPick.path)"
Remove-Item -LiteralPath $lsMvDir -Recurse -Force -EA SilentlyContinue

# --- listening all the time, the poll's pace, the state's pruning --------------------------
$null = Use-ChatqReplyState { param($st) $st.openUntil = $null; $st.hotUntil = $null }
$openBefore = Test-ChatqReplyOpen
$sp0 = $script:BdSpawns
$env:CHATQ_WATCHER = $null
$said = (chatnotify -Listen always 6>&1 | Out-String)
$env:CHATQ_WATCHER = '1'
$openAlways = Test-ChatqReplyOpen
$stat = Get-ChatqPhoneStatusText
Check 'chatnotify -Listen always: the watcher listens with no alert out, one is started to, and the status says listening all the time' (-not $openBefore -and $openAlways -and
    (Get-ChatqReplyState).standing -eq $true -and $script:BdSpawns -eq $sp0 + 1 -and $said -like '*listening all the time*' -and $stat -like '*listening all the time*whole answers on*') "$said / $stat"
Check 'the pace: 20 s listening all the time, 15 s with an alert out, 6 s just after the phone asked; 30 and 10 inside a run' ((Get-ChatqReplyPollSeconds) -eq 20 -and (Get-ChatqReplyPollSeconds -InRun) -eq 30 -and
    $(Open-ChatqReplyWindow $bdRc; (Get-ChatqReplyPollSeconds) -eq 15)) ''
$null = Close-ChatqReplyWindow
Check 'chatqrun -Stop (Close-ChatqReplyWindow): listening all the time stops too, until a shell or the overlay starts it' (-not (Test-ChatqReplyOpen) -and -not (Get-ChatqReplyState).standing) ''
$null = Start-ChatqReplyStanding
$cfgNoKey = Get-ChatqConfig
$cfgNoKey.reply.PSObject.Properties.Remove('key')
Check 'a shell''s start begins it again; no phone paired, it listens for nothing' ((Test-ChatqReplyOpen) -and -not (Test-ChatqReplyOpen $cfgNoKey)) ''
chatnotify -Listen alerts *> $null
Check '-Listen alerts: only while an alert is out again' (-not (Test-ChatqReplyOpen) -and (Get-ChatqReplyConfig).Listen -eq 'alerts') ''
$null = Use-ChatqReplyState {
    param($st)
    $st.picks['aaaaaa'] = @{ kind = 'chat'; sessionId = 'x'; at = (Get-ChatqStamp); expires = (Get-Date).AddMinutes(-5).ToUniversalTime().ToString('o') }
    $st.compose = @(@{ at = (Get-Date).AddHours(-2).ToUniversalTime().ToString('o'); act = 'send' }, @{ at = (Get-ChatqStamp); act = 'board' })
}
$stP = Get-ChatqReplyState
Check 'a save prunes picks past their expiry and acts older than the hour they count in' (-not $stP.picks.ContainsKey('aaaaaa') -and @($stP.compose).Count -eq 1) "$(@($stP.compose).Count)"
$rawWas = [System.IO.File]::ReadAllText($script:ChatqReplyPath, $utf8)
[System.IO.File]::WriteAllText($script:ChatqReplyPath, "{`"picks`": [not json", $utf8)
$threw = $false
try { $null = Get-ChatqReplyState } catch { $threw = $true }
[System.IO.File]::WriteAllText($script:ChatqReplyPath, $rawWas, $utf8)
Check 'and a file that cannot be read still throws rather than read as empty' $threw ''

# --- the settings ---------------------------------------------------------------------------
$bad = @(
    (Set-ChatqNotifyConfig @{ FullText = 'maybe' }).Error
    (Set-ChatqNotifyConfig @{ FullMax = 10 }).Error
    (Set-ChatqNotifyConfig @{ Compose = 'sometimes' }).Error
    (Set-ChatqNotifyConfig @{ NewMode = 'godMode' }).Error
    (Set-ChatqNotifyConfig @{ Listen = 'never'; FullText = 'off' }).Error
)
Check 'a value that is not one of the five settings'' saves nothing - the rest of the change with it' (@($bad | Where-Object { $_ }).Count -eq 5 -and (Get-ChatqReplyConfig).Full) ($bad -join ' | ')
$ok = Set-ChatqNotifyConfig @{ FullText = 'off'; FullMax = 5000; Compose = $false; NewMode = 'plan'; Listen = 'alerts' }
$rcS = Get-ChatqReplyConfig
Check 'each saves: full off, 5000 characters, compose off, new chats in plan' (-not $ok.Error -and -not $rcS.Full -and $rcS.FullMax -eq 5000 -and -not $rcS.Compose -and $rcS.NewMode -eq 'plan') ''
$null = Set-ChatqNotifyConfig @{ FullText = $true; Compose = 'on'; NewMode = 'bypassPermissions' }
$rcS = Get-ChatqReplyConfig
$said = (chatnotify 6>&1 | Out-String)
Check 'a new chat''s mode above the cap is brought down to it; chatnotify lists the three settings' ($rcS.NewMode -eq 'bypassPermissions' -and (Limit-ChatqPhoneMode $rcS.NewMode $rcS.MaxMode).Mode -eq 'acceptEdits' -and
    $said -like '*whole answers on*board and new chats on*listen while an alert is out*') $said
$null = Set-ChatqNotifyConfig @{ NewMode = 'default' }

# --- the board's link to this PC's VS Code tunnel -------------------------------------------
$tnBad = @('a/b', '-pc', 'my pc', 'pc?x=1', ('x' * 61) | ForEach-Object { (Set-ChatqNotifyConfig @{ Tunnel = $_ }).Error })
$tnH0 = [ordered]@{}
Complete-ChatqDownHeader $tnH0 (Get-ChatqReplyConfig) 'tnref0'
Check 'a tunnel name that is not one saves nothing, and with none set the board''s header has no tunnel key' (@($tnBad | Where-Object { $_ }).Count -eq 5 -and
    (Get-ChatqReplyConfig).Tunnel -ceq '' -and -not $tnH0.Contains('tunnel')) ($tnBad -join ' | ')
$tnOk = Set-ChatqNotifyConfig @{ Tunnel = 'my-pc_2' }
$tnH1 = [ordered]@{}
Complete-ChatqDownHeader $tnH1 (Get-ChatqReplyConfig) 'tnref1'
$tnSaid = (chatnotify 6>&1 | Out-String)
Check '-Tunnel <name> saves reply.tunnel, the header carries its address whole and chatnotify names it' (-not $tnOk.Error -and (Get-ChatqConfig).reply.tunnel -ceq 'my-pc_2' -and
    $tnH1['tunnel'] -ceq 'https://vscode.dev/tunnel/my-pc_2' -and $tnSaid -like '*VS Code tunnel my-pc_2*') $tnSaid
# a name written into config.json by hand is checked as -Tunnel's is
$tnC = Get-ChatqConfig
$tnC.reply.tunnel = 'evil/../x'
Save-ChatqJson $script:ChatqConfigPath $tnC
$tnHand = (Get-ChatqReplyConfig).Tunnel
$tnC.reply.tunnel = "pc`n"
Save-ChatqJson $script:ChatqConfigPath $tnC
$tnHandNl = (Get-ChatqReplyConfig).Tunnel
$null = Set-ChatqNotifyConfig @{ Tunnel = 'my-pc_2' }
$tnOff = Set-ChatqNotifyConfig @{ Tunnel = 'off' }
# the header of a board kept from before the change, as the 10 s cache hands it on
Complete-ChatqDownHeader $tnH1 (Get-ChatqReplyConfig) 'tnref2'
$tnOffAgain = Set-ChatqNotifyConfig @{ Tunnel = 'off' }
Check 'a name in config.json that is not one, or one with a newline after it, reads as none; -Tunnel off takes the key out of the file and off a kept board''s header, and a second off changes nothing' (
    $tnHand -ceq '' -and $tnHandNl -ceq '' -and -not $tnOff.Error -and $tnOff.Changed -and
    -not (Get-ChatqConfig).reply.PSObject.Properties['tunnel'] -and -not $tnH1.Contains('tunnel') -and -not $tnOffAgain.Error -and -not $tnOffAgain.Changed) "$tnHand|$tnHandNl|$($tnOff.Changed)|$($tnOffAgain.Changed)"

# --- the chat itself: open, seen, unseen, archive, delete ------------------------------------
# what each row offers, by the rules of Get-ChatqPhoneChatActs
$caId = '7a7a7a7a-7a7a-47a7-87a7-7a7a7a7a7a7a'
$caActs = { param($st, $wh, $held, $new, $cwd = 'C:\x') @(Get-ChatqPhoneChatActs -SessionId $caId -Cwd $cwd -Status $st -Where $wh -Held $held -New $new) -join ',' }
$caGot = @((& $caActs 'idle' 'vscode' $false $true), (& $caActs 'idle' 'vscode' $true $false), (& $caActs 'busy' 'vscode' $false $null), (& $caActs 'idle' 'terminal' $false $false),
    (& $caActs 'idle' 'run' $false $null), (& $caActs 'recent' '' $false $null ''))
Check 'what a chat offers: a mark by its dot, open but in a terminal or with no folder, archive and delete but at work, in a terminal, in a run or with a prompt queued' (
    ($caGot -join ' | ') -eq 'seen,open,archive,delete | unseen,open | open | unseen | open | archive,delete') ($caGot -join ' | ')
$caRow = { param($s, $u, $b, $k = 'session') Test-ChatqRowMarkable ([pscustomobject]@{ kind = $k; status = $s; unread = $u; background = $b }) }
Check 'a chat is held by a prompt queued or running, not by an auto-continue in the queue, nor by a job that needs input' (
    (@('queued', $null), @('running', $null), @('running', 'limit'), @('queued', 'limit'), @('needs-input', $null) | ForEach-Object { [int](Test-ChatqJobHolds ([pscustomobject]@{ state = $_[0]; auto = $_[1] })) }) -join '' -eq '11100') ''
Check 'a dot can be marked but on a chat in its turn with none, as the panel has it; background work alone is no turn' (
    (& $caRow 'idle' $false $null) -and (& $caRow 'busy' $true $null) -and (& $caRow 'busy' $false 'x') -and -not (& $caRow 'busy' $false $null) -and -not (& $caRow 'idle' $true $null 'cutoff')) ''
# a fresh overlay with one idle chat of its own
$caPath = New-FakeChat $bdProj $caId 'Act on me' 2 @('begin') -Mode 'default'
$caOvWas = Read-TestFile $script:ChatOverlayPath
$caCmdWas = Read-TestFile $script:ChatOverlayCmdPath
$caCode = $script:ChatCodeSeam
$caSnap = {
    param([string]$Status = 'idle', [bool]$Unread = $true, [int]$AgeMin = 0, [string]$Where = 'vscode')
    $at = [DateTimeOffset]::UtcNow.AddMinutes(-$AgeMin).ToUnixTimeMilliseconds()
    $s = [ordered]@{ schema = 1; version = 'x'; pid = 1; at = $at; header = [ordered]@{ usage = @() }; counts = @{}; config = @{}; commands = @()
        rows = @([ordered]@{ key = "s:$caId"; kind = 'session'; provider = 'claude'; status = $Status; chat = $Status; rank = 2; project = 'projBoard'; title = 'Act on me'; prompt = 'begin'; detail = $null; since = $at - 60000
                sessionId = $caId; cwd = $bdProj; job = $null; where = $Where; unread = $Unread; mode = 'default' })
        recent = @([ordered]@{ key = "recent:$caId"; kind = 'recent'; provider = 'claude'; status = 'recent'; project = 'projBoard'; title = 'Act on me'; sessionId = $caId; cwd = $bdProj; since = $at - 60000 }) }
    Save-ChatqText $script:ChatOverlayPath ($s | ConvertTo-Json -Depth 8 -Compress)
    $script:ChatqBoardCache = $null
}
$caBoard = { $script:ChatqBoardCache = $null; (& $bdSend (& $bdSeal 'board' $null)).Payload }
$caFresh = { $null = Use-ChatqReplyState { param($st) $st.compose = @(); $st.composeRefusedAt = $null; $st.down = @{ day = (Get-Date).ToString('yyyy-MM-dd', [System.Globalization.CultureInfo]::InvariantCulture); full = 0; other = 0 } } }
$caDo = { param($act, $id = $caId.Substring(0, 8)) & $bdQuiet; & $bdSend (& $bdSeal $act ([ordered]@{ h = $caH; id = $id })) }
$caCmds = { if (Test-Path -LiteralPath $script:ChatOverlayCmdPath) { @([System.IO.File]::ReadAllLines($script:ChatOverlayCmdPath) | ForEach-Object { ($_ -split ' ', 2)[1] }) -join '|' } else { '' } }
try {
    & $caFresh
    & $caSnap
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
    $caB = & $caBoard
    $caH = $caB.open[0].h
    Check 'board: an idle chat in VS Code with its dot offers seen, open, archive, delete' ((@($caB.open[0].acts) -join ',') -eq 'seen,open,archive,delete') "$(@($caB.open[0].acts) -join ',')"
    $n0 = $script:BdJoins.Count
    $caR = & $caDo 'delete' 'zzzzzzzz'
    Check 'delete with an id that is not the handle''s chat: out of date, the chat kept' (-not $caR.Payload.ok -and $caR.Payload.say -eq 'that list is out of date - refresh it' -and (Test-Path -LiteralPath $caPath)) "$($caR.Payload.say)"
    $caH = (& $caBoard).open[0].h
    # the marks: a line for the overlay, no push
    $n0 = $script:BdJoins.Count
    $caR = & $caDo 'seen'
    $caR2 = & $caDo 'unseen'
    Check 'seen and unseen: read and unread for the row in the overlay''s commands, said, no push' ($caR.Payload.ok -and $caR.Payload.say -eq 'marked read at the PC' -and $caR2.Payload.ok -and
        $caR2.Payload.say -eq 'marked unread at the PC' -and (& $caCmds) -eq "read s:$caId|unread s:$caId" -and $script:BdJoins.Count -eq $n0) "$($caR.Payload.say) / $($caR2.Payload.say) / $(& $caCmds)"
    Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
    & $caSnap 'busy' $false
    $caR = & $caDo 'unseen'
    & $caSnap 'idle' $true 10
    $caR2 = & $caDo 'seen'
    Check 'unseen on a chat in its turn, and seen with no overlay running: refused, nothing written, no push' (-not $caR.Payload.ok -and $caR.Payload.say -like 'that chat is working*' -and
        -not $caR2.Payload.ok -and $caR2.Payload.say -like 'the overlay is not running at the PC*' -and (& $caCmds) -eq '' -and $script:BdJoins.Count -eq $n0) "$($caR.Payload.say) / $($caR2.Payload.say)"
    # the index still names the chat, its file is gone: not opened on nothing
    $caRowFn = ${function:Get-ChatqRowById}
    ${function:Get-ChatqRowById} = { param($Id, $Provider, $Path, $Cwd) [pscustomobject]@{ Id = $Id; Provider = 'claude'; Path = "$caPath.gone" } }
    try { $caR = Invoke-ChatqPhoneChatAct 'open' @{ sessionId = $caId; provider = 'claude'; cwd = $bdProj; title = 'x'; path = $caPath } }
    finally { ${function:Get-ChatqRowById} = $caRowFn }
    Check 'open on a chat whose transcript is gone: said, not opened' (-not $caR.Ok -and $caR.Say -eq 'that chat is gone') "$($caR.Say)"
    # open: the overlay's own, waited for
    & $caSnap
    $script:CaOpened = 0
    $caShow = ${function:Show-ChatFresh}
    $script:CaExit = 0
    ${function:Show-ChatFresh} = { param($SessionId, $Cwd, $Title, $ConfigDir, $Transcript, $Via) $script:CaOpened++; $script:CaArgs = "$SessionId|$Cwd|$Via|$Transcript"; [pscustomobject]@{ ExitCode = $script:CaExit } }
    try {
        $caR = & $caDo 'open'
        $script:CaExit = 12
        $caR2 = & $caDo 'open'
    }
    finally { ${function:Show-ChatFresh} = $caShow }
    Check 'open: the overlay''s open of that chat, said when it is up; one that did not open is refused in the balloon''s words; no push either way' ($caR.Payload.ok -and $caR.Payload.say -eq 'opened at the PC' -and
        $script:CaOpened -eq 2 -and $script:CaArgs -eq "$caId|$bdProj|chip|$caPath" -and -not $caR2.Payload.ok -and $caR2.Payload.say -eq (Get-ChatOverlayOpenBalloon 12) -and $script:BdJoins.Count -eq $n0) "$($caR.Payload.say) / $($caR2.Payload.say) / $script:CaArgs"
    # archive and delete keep what the overlay's chip keeps
    $caJ = (New-ChatqJob -Row (Get-ChatqRowById -Id $caId -Provider claude -Path $caPath) -Prompt 'later' -Kind prompt).Job
    $caHeld = @((& $caBoard).open[0].acts) -join ','
    $caR = & $caDo 'archive'
    Check 'a chat with a prompt queued: no archive or delete offered, and one asked for all the same is refused, the chat kept - and pushed, with no link' ($caHeld -eq 'seen,open' -and
        -not $caR.Payload.ok -and $caR.Payload.say -like "*#$($caJ.seq) queued for it - kept*" -and (Test-Path -LiteralPath $caPath) -and $script:BdJoins.Count -eq $n0 + 1 -and -not (& $bdLastJoin).Q.ContainsKey('url')) "$caHeld / $($caR.Payload.say)"
    $null = Remove-ChatqJob $caJ 'test'
    $caSess = Join-Path $claudeHome 'sessions'
    $null = New-Item -ItemType Directory -Path $caSess -Force
    $script:ChatqAliveSeam = { param($e) [string]$e.SessionId -eq $caId }
    $caSaid = foreach ($e in @('busy', 'claude-vscode'), @('idle', 'cli')) {
        Save-ChatqText (Join-Path $caSess '4848.json') (@{ pid = 4848; sessionId = $caId; cwd = $bdProj; status = $e[0]; kind = 'interactive'; entrypoint = $e[1]; updatedAt = $nowMs } | ConvertTo-Json -Compress)
        (& $caDo 'delete').Payload.say
    }
    # idle to the registry, with a workflow it started still out: Older chats
    # offers a delete, the act itself says no
    $caText = [System.IO.File]::ReadAllText($caPath)
    $caWf = [ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = @([ordered]@{ tool_use_id = 'toolu_ca'; type = 'tool_result'; content = 'launched' }) }
        toolUseResult = [ordered]@{ status = 'async_launched'; taskId = 'wca0001'; taskType = 'local_workflow'; workflowName = 'review'; runId = 'wf_ca-0001' }
        timestamp = (Get-Date).ToUniversalTime().AddMinutes(-1).ToString('o'); sessionId = $caId; entrypoint = 'claude-vscode' }
    [System.IO.File]::AppendAllText($caPath, (ConvertTo-NodeJson $caWf) + "`n", $utf8)
    Save-ChatqText (Join-Path $caSess '4848.json') (@{ pid = 4848; sessionId = $caId; cwd = $bdProj; status = 'idle'; kind = 'interactive'; entrypoint = 'claude-vscode'; updatedAt = $nowMs; startedAt = $nowMs - 3600000 } | ConvertTo-Json -Compress)
    & $caFresh
    $caBgSaid = foreach ($a in 'delete', 'archive') { (& $caDo $a).Payload.say }
    Check 'delete and archive with a workflow of the chat still out: refused, the chat kept' ($caBgSaid[0] -eq 'that chat still has work running in the background - delete it once that ends' -and
        $caBgSaid[1] -like '*background - archive it once*' -and (Test-Path -LiteralPath $caPath)) ($caBgSaid -join ' / ')
    [System.IO.File]::WriteAllText($caPath, $caText, $utf8)
    & $caFresh
    $script:ChatqAliveSeam = $bdWas.Alive
    Remove-Item -LiteralPath (Join-Path $caSess '4848.json') -Force -EA SilentlyContinue
    Check 'delete asks the registry itself, whatever the board showed: a chat at work or open in a terminal is kept' ($caSaid[0] -like '*is working - delete it once*' -and $caSaid[1] -like '*open in a terminal*' -and
        (Test-Path -LiteralPath $caPath)) ($caSaid -join ' / ')
    & $caFresh
    & $bdTyped $caPath $caId 'typed at the PC'
    $caR = & $caDo 'delete'
    Check 'delete on a chat typed into at the PC since the board: out of date, kept' (-not $caR.Payload.ok -and $caR.Payload.say -eq 'that chat moved on at the PC - the list is out of date, refresh it' -and (Test-Path -LiteralPath $caPath)) "$($caR.Payload.say)"
    # archived: off the board at once, though the overlay still lists it
    $caH = (Register-ChatqPicks $bdRc @(@{ Key = "chat|$caId"; Pick = @{ kind = 'chat'; sessionId = $caId; provider = 'claude'; cwd = $bdProj; title = 'Act on me'; home = $claudeHome; path = $caPath } }))["chat|$caId"]
    $n0 = $script:BdJoins.Count
    $caR = & $caDo 'archive'
    $caMan = Join-Path $script:ChatArchiveDir "claude\$caId\manifest.json"
    $caB = & $caBoard
    Check 'archive: into data/archive with its manifest, said and pushed with no link, and off the board''s open chats and Recent at once' ($caR.Payload.ok -and $caR.Payload.say -like 'Archived "Act on me"*' -and
        -not (Test-Path -LiteralPath $caPath) -and (Test-Path -LiteralPath $caMan) -and $script:BdJoins.Count -eq $n0 + 1 -and -not (& $bdLastJoin).Q.ContainsKey('url') -and
        @($caB.open).Count -eq 0 -and @($caB.recent).Count -eq 0) "$($caR.Payload.say) / $(@($caB.open).Count) $(@($caB.recent).Count)"
    $caR = & $caDo 'delete'
    Check 'asked again once it is gone: said, nothing done' (-not $caR.Payload.ok -and $caR.Payload.say -eq 'that chat is gone') "$($caR.Payload.say)"
    # by the tombstone, which a PowerShell started for the next act reads too
    $caTomb = [System.IO.File]::ReadAllText($script:ChatTombPath)
    [System.IO.File]::WriteAllText($script:ChatTombPath, "$((Get-Date).AddMinutes(-3).ToString('o'))`t$caPath`n", $utf8)
    $caOld = @((& $caBoard).open).Count
    [System.IO.File]::WriteAllText($script:ChatTombPath, $caTomb, $utf8)
    $caNew = @((& $caBoard).open).Count
    Remove-ChatTombstone $caPath
    $caBack = @((& $caBoard).open).Count
    Check 'held off for 2 minutes by its tombstone, and not once that is gone: a chat brought back is listed again' ("$caOld$caNew$caBack" -eq '101') "$caOld $caNew $caBack"
    Remove-Item -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$caId") -Recurse -Force -EA SilentlyContinue
    $caPath = New-FakeChat $bdProj $caId 'Act on me' 2 @('begin') -Mode 'default'
    $caH = (Register-ChatqPicks $bdRc @(@{ Key = "chat|$caId"; Pick = @{ kind = 'chat'; sessionId = $caId; provider = 'claude'; cwd = $bdProj; title = 'Act on me'; home = $claudeHome; path = $caPath } }))["chat|$caId"]
    $caR = & $caDo 'delete'
    Check 'delete: the transcript gone, not archived, said' ($caR.Payload.ok -and $caR.Payload.say -like 'Deleted "Act on me"*' -and -not (Test-Path -LiteralPath $caPath) -and -not (Test-Path -LiteralPath $caMan)) "$($caR.Payload.say)"
    $null = Use-ChatqReplyState { param($st) $st.compose = @(1..10 | ForEach-Object { @{ at = (Get-ChatqStamp); act = 'archive' } }) }
    $caR = & $caDo 'delete'
    $caR2 = & $caDo 'seen'
    Check 'ten archived or deleted in an hour, the 11th refused; a mark has its own count' (-not $caR.Payload.ok -and $caR.Payload.say -like 'too many from the phone this hour*' -and $caR2.Payload.say -notlike 'too many*') "$($caR.Payload.say) / $($caR2.Payload.say)"
    & $caFresh
    & $bdQuiet
    $caR = & $bdSend (& $bdSeal 'delete' ([ordered]@{ h = $caH; id = $caId.Substring(0, 8) }) ([DateTimeOffset]::UtcNow.AddMinutes(-11).ToUnixTimeMilliseconds()))
    Check 'a delete 11 minutes old: too long ago' (-not $caR.Payload.ok -and $caR.Payload.say -like 'that was sent too long ago*') "$($caR.Payload.say)"
    $caCx = @('open', 'seen', 'unseen', 'archive', 'delete' | ForEach-Object { Invoke-ChatqPhoneChatAct $_ @{ sessionId = $caId; provider = 'codex'; cwd = $bdProj; title = 'x' } })
    Check 'a Codex chat: each of the five refused, and says they are for Claude chats' (@($caCx | Where-Object { -not $_.Ok -and $_.Say -like '* is for Claude chats only' }).Count -eq 5) (@($caCx | ForEach-Object { $_.Say }) -join ' / ')
}
finally {
    Remove-ChatTombstone $caPath
    $script:ChatqAliveSeam = $bdWas.Alive
    $script:ChatCodeSeam = $caCode
    Remove-Item -LiteralPath $caPath -Force -EA SilentlyContinue
    Remove-Item -LiteralPath (Join-Path $script:ChatArchiveDir "claude\$caId") -Recurse -Force -EA SilentlyContinue
    Restore-TestFile $script:ChatOverlayPath $caOvWas
    Restore-TestFile $script:ChatOverlayCmdPath $caCmdWas
    Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
    & $caFresh
    $script:ChatqBoardCache = $null
}

# --- the Panel view's theme, for the page to match ------------------------------------------
$lkCfgWas = Read-TestFile $script:ChatqConfigPath
$lkFile = Join-Path $script:ChatqData 'vscode-theme.json'
$lkFileWas = Read-TestFile $lkFile
$lkBody = [ordered]@{}
# the header completed again on one body, as the 10 s cache does it
$lkLook = {
    Complete-ChatqDownHeader $lkBody (Get-ChatqReplyConfig) 'lkref'
    if ($lkBody.Contains('look')) { $lkBody['look'] | ConvertTo-Json -Compress -Depth 4 } else { '' }
}
$lkTheme = {
    param($Word)
    $c = Get-ChatqConfig
    if (-not $c.PSObject.Properties['overlay']) { Set-ChatqProp $c 'overlay' ([pscustomobject]@{}) }
    Set-ChatqProp $c.overlay 'theme' $Word
    Save-ChatqJson $script:ChatqConfigPath $c
}
$lkWrite = { param($Text) [System.IO.File]::WriteAllText($lkFile, $Text, $utf8) }
$lkGood = '{"v":1,"kind":"dark","name":"x","colors":{"background":"#1e1e1e","foreground":"#ccc","surface":"#252526ff","border":"#4444","accent":"#007FD4","contrastBorder":"#6fc3df","input":"#3c3c3c","hover":"#2a2d2e"}}'
& $lkWrite $lkGood
& $lkTheme 'dark'
$lkDark = & $lkLook
& $lkTheme 'vscode'
$lkVs = & $lkLook
Check 'look: the header says the overlay''s theme, alone when not vscode; a body completed again after a change has the new one, vscode''s with kind and the seven colours as written' (
    $lkDark -ceq '{"t":"dark"}' -and
    $lkVs -ceq '{"t":"vscode","k":"dark","c":{"background":"#1e1e1e","foreground":"#ccc","surface":"#252526ff","border":"#4444","accent":"#007FD4","contrastBorder":"#6fc3df","input":"#3c3c3c"}}') "$lkDark / $lkVs"
& $lkWrite '{"v":1,"kind":"light","colors":{"background":"#fff","foreground":"#333","surface":"red","border":"#12345","accent":"#007acc\n","input":7}}'
$lkBad = & $lkLook
& $lkWrite '{"v":1,"kind":"hc-dark","colors":{"background":"#000","foreground":"#fff"}}'
$lkHc = & $lkLook
& $lkWrite '{"v":1,"kind":"hc-light","colors":{"background":"#fff","foreground":"url(x)"}}'
$lkNoFg = & $lkLook
Check 'look: a colour that is not hex is left out, hc says h, and with no usable ground or text there are no colours' (
    $lkBad -ceq '{"t":"vscode","k":"light","c":{"background":"#fff","foreground":"#333"}}' -and
    $lkHc -ceq '{"t":"vscode","k":"dark","h":true,"c":{"background":"#000","foreground":"#fff"}}' -and
    $lkNoFg -ceq '{"t":"vscode","k":"light","h":true}') "$lkBad / $lkHc / $lkNoFg"
Remove-Item -LiteralPath $lkFile -Force -EA SilentlyContinue
$lkAlone = @(& $lkLook)
foreach ($lkText in 'not json {', '{"kind":', ('[' + $lkGood + ']'), ($lkGood + (' ' * 70000))) { & $lkWrite $lkText; $lkAlone += & $lkLook }
Check 'look: no theme file, garbage, an array or one over 64 KB: the theme word alone' (
    $lkAlone.Count -eq 5 -and -not @($lkAlone | Where-Object { $_ -cne '{"t":"vscode"}' }).Count) ($lkAlone -join ' / ')
$lkHex = '"#11223344"'
& $lkWrite ('{"v":1,"kind":"hc-light","colors":{' + (@(foreach ($n in 'background', 'foreground', 'surface', 'border', 'accent', 'contrastBorder', 'input') { "`"$n`":$lkHex" }) -join ',') + '}}')
$lkFull = & $lkLook
Check 'look: the fullest one is under 260 bytes' ($lkFull -like '*"input":*' -and $utf8.GetByteCount($lkFull) -lt 260) "$($utf8.GetByteCount($lkFull)) $lkFull"
Restore-TestFile $script:ChatqConfigPath $lkCfgWas
Restore-TestFile $lkFile $lkFileWas

# --- no cap set: keep, the default, on the board's side too ---------------------------------
# every check above runs under acceptEdits; this one takes reply.maxMode out
$kpC = Get-ChatqConfig
$kpC.reply.PSObject.Properties.Remove('maxMode')
Save-ChatqJson $script:ChatqConfigPath $kpC
$null = Set-ChatqNotifyConfig @{ NewMode = 'auto' }
$rcK = Get-ChatqReplyConfig
$rowKp = Get-ChatqRowById -Id $idBa -Provider claude -Path $pBa
$hKp = (Register-ChatqPicks $rcK @(@{ Key = "chat|$idBa"; Pick = @{ kind = 'chat'; sessionId = $idBa; provider = 'claude'; cwd = $bdProj; title = 'Parser'; home = $claudeHome; path = $pBa } }))["chat|$idBa"]
& $bdQuiet
$kpS = & $bdSend (& $bdSeal 'send' ([ordered]@{ h = $hKp; id = $idBa.Substring(0, 8); text = 'in its own mode' }))
$kpJ = @(Get-ChatqJobs | Where-Object { $_.rule -eq 'phone' -and $_.sessionId -eq $idBa })[-1]
$kpPj = New-ChatqPhoneJob -Row $rowKp -Text 'no -Cap given' -Mode 'bypassPermissions'
# -Quick reads the index as it stands: synced here, after the stamp
& $bdNewest
$null = Sync-ChatIndex -Provider claude
$kpL = Get-ChatqPhoneListAnswer $rcK 'kpref1' -Quick
$kpLa = @($kpL.Body.chats | Where-Object { $_.id -eq $idBa.Substring(0, 8) })[0]
$rcE = $rcK.PSObject.Copy()
$rcE.MaxMode = ''
$kpH = @{}
Complete-ChatqDownHeader $kpH $rcE 'kpref2'
$kpN = New-ChatqPhoneNewChat -Cwd $bdProj -Name 'Kept' -Text 'start here' -Rc $rcK
# what chatnotify -Compose on says, not saved
$kpSaid = [System.Collections.Generic.List[string]]::new()
$null = Set-ChatqDownChanges (Get-ChatqConfig) @{ Compose = $true } { param($m, $c) $kpSaid.Add($m) }
Check 'no cap set (keep): -Compose on says the chat''s own mode, not keep at most' (
    @($kpSaid | Where-Object { $_ -like "*in the chat's own mode" }).Count -eq 1 -and -not @($kpSaid | Where-Object { $_ -like '*at most*' }).Count) ($kpSaid -join ' | ')
Check 'no cap set (keep): a board send into a bypassPermissions chat keeps its mode, no limit said; the list and the header say keep, a new chat starts in auto' (
    $rcK.MaxMode -eq 'keep' -and $kpS.Payload.ok -and $kpJ -and -not $kpJ.mode -and $kpJ.modeAtQueue -eq 'bypassPermissions' -and $kpS.Payload.say -notlike "*the phone's limit*" -and
    $kpPj.Job.mode -eq 'bypassPermissions' -and $kpPj.Note -eq '' -and $kpL.Body.cap -eq 'keep' -and $kpL.Body.newMode -eq 'auto' -and
    $kpLa.m -eq 'bypassPermissions' -and $kpLa.mc -eq $false -and $kpH['cap'] -eq 'keep' -and $kpH['newMode'] -eq 'auto' -and
    $kpN.Mode -eq 'auto' -and -not $kpN.Capped) (
    "$($rcK.MaxMode) / $($kpS.Payload.say) / $($kpJ.mode) $($kpJ.modeAtQueue) / $($kpPj.Job.mode)$($kpPj.Note) / $($kpL.Body.cap) $($kpL.Body.newMode) $($kpLa.m) $($kpLa.mc) / $($kpH['cap']) $($kpH['newMode']) / $($kpN.Mode) $($kpN.Capped)")
foreach ($j in @($kpJ, $kpPj.Job, $kpN.Job)) { if ($j) { $null = Remove-ChatqJob (Find-ChatqJob $j.id -Exact) 'test' } }
$kpC = Get-ChatqConfig
Set-ChatqProp $kpC.reply 'maxMode' 'acceptEdits'
Save-ChatqJson $script:ChatqConfigPath $kpC
$null = Set-ChatqNotifyConfig @{ NewMode = 'default' }
$script:ChatqBoardCache = $null

# --- earlier messages: the talk before the last answer, a page at a time ------------------
# Get-ChatqTurnText -From says where the last answer's turn began; Get-ChatqEarlierText
# reads whole lines back from there. Offsets are bytes: the fixture's first line has
# Hangul in it, so an offset counted in decoded characters would be wrong from line 2 on.
$erDir = Join-Path $sb 'earlier'
$null = New-Item -ItemType Directory -Path $erDir -Force
$erTs = '2026-11-02T04:02:00.000Z'
$erHm = [DateTimeOffset]::Parse($erTs, [System.Globalization.CultureInfo]::InvariantCulture).LocalDateTime.ToString('HH:mm', [System.Globalization.CultureInfo]::InvariantCulture)
$erDot = [string][char]0xB7
$erUser = {
    param($Content, [switch]$Meta, [switch]$Summary)
    $o = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user' }
    if ($Meta) { $o['isMeta'] = $true }
    if ($Summary) { $o['isCompactSummary'] = $true }
    $o['message'] = [ordered]@{ role = 'user'; content = $Content }
    $o['uuid'] = [guid]::NewGuid().ToString(); $o['timestamp'] = $erTs
    ConvertTo-NodeJson $o 10
}
$erAsst = {
    param($Blocks, [string]$Model = 'claude-opus-5')
    $o = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'; message = [ordered]@{ model = $Model; role = 'assistant'; content = @($Blocks) }; uuid = [guid]::NewGuid().ToString(); timestamp = $erTs }
    ConvertTo-NodeJson $o 10
}
$erText = { param([string]$S) & $erAsst @([ordered]@{ type = 'text'; text = $S }) }
$erBound = {
    param($Content, [string]$Trigger)
    $o = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'system'; subtype = 'compact_boundary' }
    if ($null -ne $Content) { $o['content'] = $Content }
    $o['compactMetadata'] = [ordered]@{ trigger = $Trigger; preTokens = 1000 }
    $o['uuid'] = [guid]::NewGuid().ToString(); $o['timestamp'] = $erTs
    ConvertTo-NodeJson $o 10
}
$erResult = { & $erUser @([ordered]@{ type = 'tool_result'; tool_use_id = 't1'; content = 'ok' }) }
$erWrite = {
    # the lines as a file, and where each one starts: bytes, by the encoder's own count
    param([string]$Path, [string[]]$Lines)
    $off = [System.Collections.Generic.List[int64]]::new()
    $pos = [int64]0
    foreach ($l in $Lines) { $off.Add($pos); $pos += $utf8.GetByteCount($l) + 1 }
    [System.IO.File]::WriteAllText($Path, ($Lines -join "`n") + "`n", $utf8)
    , $off.ToArray()
}
$erShape = { param($p) (@($p.Parts | ForEach-Object { "$($_.t):$($_.s)" }) -join '|') }
$erFile = Join-Path $erDir 'fixture.jsonl'
$erHan = U '\uD55C\uAE00'
$erOff = & $erWrite $erFile @(
    (& $erUser "first question $erHan")
    (& $erText 'Looking around.')
    (& $erAsst @([ordered]@{ type = 'tool_use'; id = 't1'; name = 'Bash'; input = [ordered]@{ command = 'ls -la' } }))
    (& $erBound 'Conversation compacted' 'auto')
    ('{"type":"attachment","attachment":{"type":"file","filename":"a.txt"},"timestamp":"' + $erTs + '"}')
    (& $erUser 'This session is being continued from a previous conversation that ran out of context.' -Summary)
    (& $erText 'After the first compaction.')
    (& $erUser "<command-name>/compact</command-name>`n            <command-message>compact</command-message>`n            <command-args></command-args>")
    (& $erUser '<local-command-caveat>Caveat: the messages below were generated by the user while running local commands.</local-command-caveat>' -Meta)
    (& $erUser '<local-command-stdout>Compacted</local-command-stdout>')
    (& $erBound 'Context cleared by you' 'manual')
    (& $erUser 'This session is being continued from a previous conversation, the second time.' -Summary)
    (& $erUser 'last question')
    (& $erText 'The last answer.')
)
$erLen = (Get-Item -LiteralPath $erFile).Length
$erTt = Get-ChatqTurnText $erFile -From
Check 'Get-ChatqTurnText -From: where the last turn began - the byte before it is a newline and the line there is the prompt, counted in bytes (Hangul above it) - and the result is as it was without the switch' (
    $erTt.From -eq $erOff[12] -and $erTt.From -gt 0 -and (& $erShape $erTt) -eq 'text:The last answer.' -and $erTt.Cut -eq 0 -and
    ((Get-ChatqTurnText $erFile).PSObject.Properties.Name -join ',') -eq 'Parts,Cut,At') "from $($erTt.From) want $($erOff[12])"
$erTc = Get-ChatqTurnText $erFile -Max 10 -From
Check 'Get-ChatqTurnText -From, the front cut: the first kept part''s line, not the prompt''s' ($erTc.Cut -eq 6 -and $erTc.From -eq $erOff[13]) "cut $($erTc.Cut) from $($erTc.From) want $($erOff[13])"
$erNoP = Join-Path $erDir 'noprompt.jsonl'
$erNoPOff = & $erWrite $erNoP @((& $erText 'one'), (& $erText 'two'))
$erTn = Get-ChatqTurnText $erNoP -From
Check 'Get-ChatqTurnText -From, no prompt in a file read whole: the first line, 0' ((& $erShape $erTn) -eq 'text:one|text:two' -and $erTn.From -eq 0) "from $($erTn.From)"
$erSumFile = Join-Path $erDir 'midturn.jsonl'
$erSumOff = & $erWrite $erSumFile @(
    (& $erUser 'real prompt')
    (& $erText 'before the compaction')
    (& $erBound 'Conversation compacted' 'auto')
    (& $erUser 'This session is being continued from a previous conversation.' -Summary)
    (& $erText 'after the compaction')
)
$erS0 = Get-ChatqTurnText $erSumFile -From
$erS1 = Get-ChatqTurnText $erSumFile -From -SkipSummary
Check '-SkipSummary: an auto-compaction in the middle of a turn does not start the answer at its summary - it starts at the prompt that was typed' (
    (& $erShape $erS0) -eq 'text:after the compaction' -and $erS0.From -eq $erSumOff[3] -and
    (& $erShape $erS1) -eq 'text:before the compaction|text:after the compaction' -and $erS1.From -eq 0) "$(& $erShape $erS0) @$($erS0.From) / $(& $erShape $erS1) @$($erS1.From)"

# what the user answered Claude's AskUserQuestion: a tool_result line, shown as a you part holding the answers only
$erAns = {
    param($Result, [switch]$Side, [switch]$Err)
    $blk = [ordered]@{ type = 'tool_result'; tool_use_id = 't9'; content = 'Your questions have been answered' }
    if ($Err) { $blk['is_error'] = $true }
    $o = [ordered]@{ parentUuid = $null; isSidechain = [bool]$Side; type = 'user'; message = [ordered]@{ role = 'user'; content = @($blk) }; toolUseResult = $Result; uuid = [guid]::NewGuid().ToString(); timestamp = $erTs }
    ConvertTo-NodeJson $o 10
}
$erAskQs = @([ordered]@{ question = 'Which?'; header = 'h1'; options = @([ordered]@{ label = 'a'; description = 'd' }); multiSelect = $false }, [ordered]@{ question = 'Which more?'; header = 'h2'; options = @(); multiSelect = $true })
$erAskRes = [ordered]@{ questions = $erAskQs; answers = [ordered]@{ 'Which more?' = 'x, y'; 'Which?' = "do it $erHan`nand then more" }; annotations = [ordered]@{ 'Which?' = [ordered]@{ notes = 'a note' } } }
$erAnsFile = Join-Path $erDir 'answers.jsonl'
$null = & $erWrite $erAnsFile @(
    (& $erUser 'ask me')
    (& $erAsst @([ordered]@{ type = 'tool_use'; id = 't9'; name = 'AskUserQuestion'; input = [ordered]@{ questions = $erAskQs } }))
    (& $erAns $erAskRes)
    (& $erAns ([ordered]@{ answers = [ordered]@{ 'Gone?' = 'z'; 'Other?' = 'y' } }))
    (& $erAns 'User rejected tool use')
    (& $erAns ([ordered]@{ answers = [ordered]@{ 'Which?' = 'a' } }) -Err)
    (& $erAns ([ordered]@{ answers = [ordered]@{ 'Which?' = 'a' } }) -Side)
    (& $erAns ([ordered]@{ questions = $erAskQs; answers = [ordered]@{ 'Which?' = '  ' } }))
    (& $erResult)
    (& $erText 'Thanks.')
)
$erAk = Get-ChatqTurnText $erAnsFile -From
Check 'Get-ChatqTurnText: an AskUserQuestion answer is a you part in its place - the answers only, one a line, in the questions'' order, no question, header or note; one keyed to no question follows in the map''s order; declined, errored, a side chat''s, an empty answer and another tool''s result show nothing' (
    (& $erShape $erAk) -ceq ("tool:AskUserQuestion|you:do it $erHan`nand then more`nx, y|you:z`ny|text:Thanks.") -and $erAk.Cut -eq 0) (& $erShape $erAk)
$erAkE = Get-ChatqEarlierText $erAnsFile ((Get-Item -LiteralPath $erAnsFile).Length)
Check 'Get-ChatqEarlierText: the same answers, as you parts, between the prompt and the talk' (
    (& $erShape $erAkE) -ceq ("you:ask me|tool:AskUserQuestion|you:do it $erHan`nand then more`nx, y|you:z`ny|text:Thanks.")) (& $erShape $erAkE)
Check 'Get-ChatqAskAnswerText: a line with no toolUseResult or answers is not looked at; text that only mentions them is none' (
    $null -eq (Get-ChatqAskAnswerText (& $erUser 'the "answers" and "toolUseResult"')) -and $null -eq (Get-ChatqAskAnswerText (& $erResult)) -and $null -eq (Get-ChatqAskAnswerText '{"type":"user"')) ''

$erAll = Get-ChatqEarlierText $erFile $erLen
$erDotHm = " $erDot $erHm"
Check 'Get-ChatqEarlierText: the talk in order - a prompt as typed (Hangul whole), text, a tool as a line, each boundary a cmp with its own words and its time, a slash command by its name; the summaries, the caveat, the local command''s output and the attachment left out' (
    (& $erShape $erAll) -eq ("you:first question $erHan|text:Looking around.|tool:Bash ls -la|cmp:Conversation compacted$erDotHm|text:After the first compaction.|you:/compact|cmp:Context cleared by you$erDotHm|you:last question|text:The last answer.") -and
    $erAll.From -eq 0 -and $erAll.Top -and $erAll.Cut -eq 0) (& $erShape $erAll)
$erMid = Get-ChatqEarlierText $erFile $erOff[12]
Check 'a page ends at the line it is asked for: from the prompt''s line, the last answer is not in it' ((& $erShape $erMid) -notlike '*last*' -and $erMid.Top -and $erMid.From -eq 0) (& $erShape $erMid)
Check 'a boundary with no content shows nothing; one with no time has no dot and no time' (
    -not @((Get-ChatqEarlierLineParts (& $erBound $null 'auto'))).Count -and
    (Get-ChatqEarlierLineParts '{"type":"system","subtype":"compact_boundary","content":"Conversation compacted"}').s -ceq 'Conversation compacted' -and
    -not @((Get-ChatqEarlierLineParts '{"type":"system","subtype":"compact_boundary","isSidechain":true,"content":"x"}')).Count) ''

# pages: twelve answers, each followed by a tool result that shows nothing; 21 characters a page
$erPg = Join-Path $erDir 'pages.jsonl'
$erPgLines = @(foreach ($i in 1..12) { & $erText ('line {0:00}' -f $i); & $erResult })
$erPgOff = & $erWrite $erPg $erPgLines
$erPgLen = (Get-Item -LiteralPath $erPg).Length
$erPages = [System.Collections.Generic.List[object]]::new()
$erBefore = $erPgLen
for ($k = 0; $k -lt 8 -and $erBefore -gt 0; $k++) {
    $pg = Get-ChatqEarlierText $erPg $erBefore -Max 21
    $erPages.Add($pg)
    $erBefore = $pg.From
}
$erJoined = @(for ($k = $erPages.Count - 1; $k -ge 0; $k--) { & $erShape $erPages[$k] }) -join '|'
$erWant = (@(foreach ($i in 1..12) { 'text:line {0:00}' -f $i })) -join '|'
Check 'pages: four of three answers, each ending where the last began - joined they are the whole, none twice, none missed; the last from 0 and Top, the others not' (
    $erPages.Count -eq 4 -and $erJoined -ceq $erWant -and $erPages[3].From -eq 0 -and $erPages[3].Top -and -not $erPages[0].Top -and -not $erPages[1].Top -and -not $erPages[2].Top -and
    $erPages[0].From -eq $erPgOff[18] -and $erPages[1].From -eq $erPgOff[12] -and ($erPages | ForEach-Object { $_.Cut } | Measure-Object -Sum).Sum -eq 0) "$($erPages.Count) pages / $erJoined"
# the same page after the transcript grew: it ends at its line start, so what came after changes nothing
$erPage2 = ConvertTo-Json (Get-ChatqEarlierText $erPg $erPgOff[18] -Max 21) -Compress -Depth 6
[System.IO.File]::AppendAllText($erPg, ((& $erText 'grown') + "`n"), $utf8)
Check 'a page is the same after the file grows: its end is a line start, and lines only ever follow it' ((ConvertTo-Json (Get-ChatqEarlierText $erPg $erPgOff[18] -Max 21) -Compress -Depth 6) -ceq $erPage2) ''
Check 'no page: 0, a byte past the end, the middle of a line, a file that is not there' (
    $null -eq (Get-ChatqEarlierText $erFile 0) -and $null -eq (Get-ChatqEarlierText $erFile ($erLen + 1)) -and $null -eq (Get-ChatqEarlierText $erFile ($erOff[3] + 4)) -and
    $null -eq (Get-ChatqEarlierText (Join-Path $erDir 'nothing.jsonl') 100) -and $null -ne (Get-ChatqEarlierText $erFile $erOff[1])) ''
# one answer longer than a page: its front goes, and says so; the page still ends at that line
$erBig = Join-Path $erDir 'big.jsonl'
$erBigOff = & $erWrite $erBig @((& $erUser 'p'), (& $erText ('z' * 100)), (& $erText 'tail'))
$erBg = Get-ChatqEarlierText $erBig ((Get-Item -LiteralPath $erBig).Length) -Max 40
$erBgLen = 0; foreach ($p in $erBg.Parts) { $erBgLen += $p.s.Length }
Check 'one part over -Max: the end kept, Cut says how much went, and the page ends at the line it began in' ($erBgLen -eq 40 -and $erBg.Cut -eq 64 -and $erBg.From -eq $erBigOff[1] -and -not $erBg.Top -and @($erBg.Parts)[-1].s -eq 'tail') "len $erBgLen cut $($erBg.Cut) from $($erBg.From)"
# a window of tool results alone: nothing to show, and still a step back
$erTr = Join-Path $erDir 'results.jsonl'
$erTrOff = & $erWrite $erTr (@((& $erText 'old')) + @(foreach ($i in 1..6) { & $erUser @([ordered]@{ type = 'tool_result'; tool_use_id = 't1'; content = ('r' * 900) }) }))
$erTrLen = (Get-Item -LiteralPath $erTr).Length
$erT1 = Get-ChatqEarlierText $erTr $erTrLen -Window 2500
$erT2 = Get-ChatqEarlierText $erTr $erT1.From -Window 2500
$erT3 = Get-ChatqEarlierText $erTr $erT2.From -Window 2500
$erT4 = Get-ChatqEarlierText $erTr $erT3.From -Window 2500
Check 'a window of tool results alone: an empty page that still moves back, to the start in the end - where the one answer is' (
    @($erT1.Parts).Count -eq 0 -and $erT1.From -lt $erTrLen -and $erT1.From -gt 0 -and -not $erT1.Top -and @($erT2.Parts).Count -eq 0 -and $erT2.From -lt $erT1.From -and
    @($erT3.Parts).Count -eq 0 -and $erT3.From -eq $erTrOff[1] -and -not $erT3.Top -and
    $erT4.Top -and $erT4.From -eq 0 -and (& $erShape $erT4) -eq 'text:old') "$($erT1.From) $($erT2.From) $($erT3.From) / $($erT4.From) $(& $erShape $erT4)"
# a line longer than the cap: left out unread, said, and the edge moves back past it
$erLong = Join-Path $erDir 'long.jsonl'
$erLongOff = & $erWrite $erLong @((& $erText 'short before'), (& $erText ('q' * 300000)), (& $erText 'short after'))
$erL1 = Get-ChatqEarlierText $erLong $erLongOff[2] -Window 65536 -Cap 131072
$erL2 = Get-ChatqEarlierText $erLong $erL1.From
Check 'a line longer than the cap is skipped, not read: a note, the edge at its start, never a loop' (
    (& $erShape $erL1) -eq 'note:a line too long to read was left out' -and $erL1.From -eq $erLongOff[1] -and -not $erL1.Top -and
    (& $erShape $erL2) -eq 'text:short before' -and $erL2.Top -and $erL2.From -eq 0) "$(& $erShape $erL1) @$($erL1.From) want $($erLongOff[1])"
# the same file, a line past the window: grown x4 until a whole line is in it
$erG = Get-ChatqEarlierText $erLong $erLongOff[2] -Window 65536 -Max 400000
Check 'a window with no whole line grows x4 until the line is in it, under the cap: the long line is read whole' (@($erG.Parts).Count -eq 2 -and $erG.Parts[1].s.Length -eq 300000 -and $erG.Top -and $erG.Cut -eq 0) "$(@($erG.Parts).Count) parts"

# --- one reader, three providers: a Codex rollout and an Antigravity transcript -----------
# Get-ChatqTalkLine is the per-line parser; the last turn and the earlier pages are the
# Claude ones' (bytes, windows, tail) with -Provider, and Claude's own results are as they were.
$cxFile = Join-Path $erDir 'codex-rollout.jsonl'
$cxN = 0
$cxRec = {
    param([string]$Type, $Payload)
    $script:cxN++
    ConvertTo-NodeJson ([ordered]@{ timestamp = ('2026-12-20T10:00:{0:d2}.000Z' -f $script:cxN); type = $Type; payload = $Payload }) 10
}
$cxMsg = { param([string]$Role, [string[]]$Texts, [string]$Kind = 'output_text') & $cxRec 'response_item' ([ordered]@{ type = 'message'; role = $Role; content = @(foreach ($t in $Texts) { [ordered]@{ type = $Kind; text = $t } }) }) }
$cxOff = & $erWrite $cxFile @(
    (& $cxRec 'session_meta' ([ordered]@{ id = 'x'; cwd = 'C:\p' }))                                                                     # 0 ignored
    (& $cxMsg 'user' @('<environment_context>cwd C:\p</environment_context>') 'input_text')                                              # 1 harness, not a prompt
    (& $cxMsg 'user' @("first codex question $erHan") 'input_text')                                                                      # 2 prompt
    (& $cxRec 'response_item' ([ordered]@{ type = 'reasoning'; summary = @() }))                                                         # 3 ignored
    (& $cxMsg 'assistant' @('Looking around.'))                                                                                          # 4 text
    (& $cxRec 'response_item' ([ordered]@{ type = 'custom_tool_call'; name = 'exec'; input = "ls -la`nsecond line"; call_id = 'c1' }))   # 5 tool
    (& $cxRec 'response_item' ([ordered]@{ type = 'custom_tool_call_output'; call_id = 'c1'; output = 'files' }))                        # 6 ignored
    (& $cxRec 'event_msg' ([ordered]@{ type = 'token_count'; info = $null }))                                                            # 7 ignored
    (& $cxMsg 'assistant' @('First answer.'))                                                                                            # 8 text
    (& $cxMsg 'user' @('last codex question') 'input_text')                                                                              # 9 prompt
    (& $cxMsg 'developer' @('<permissions>on</permissions>') 'input_text')                                                               # 10 ignored
    (& $cxMsg 'assistant' @('Checking one more thing.'))                                                                                 # 11 text
    (& $cxRec 'response_item' ([ordered]@{ type = 'custom_tool_call'; name = 'exec'; input = 'pwd'; call_id = 'c2' }))                   # 12 tool
    (& $cxRec 'response_item' ([ordered]@{ type = 'function_call'; name = 'shell'; arguments = '{"command":"git status\nmore"}'; call_id = 'c3' }))   # 13 tool
    (& $cxRec 'response_item' ([ordered]@{ type = 'function_call'; name = 'exec_command'; arguments = '{"cmd":"dir"}'; call_id = 'c4' }))             # 14 tool
    (& $cxRec 'response_item' ([ordered]@{ type = 'function_call'; name = 'update_plan'; arguments = '{"plan":[]}'; call_id = 'c5' }))               # 15 name alone
    (& $cxRec 'response_item' ([ordered]@{ type = 'local_shell_call'; action = [ordered]@{ type = 'exec'; command = @('bash', '-lc', 'echo hi') } })) # 16 tool
    (& $cxRec 'response_item' ([ordered]@{ type = 'web_search_call'; status = 'completed'; action = [ordered]@{ type = 'search'; query = 'how to x' } })) # 17 tool
    (& $cxRec 'response_item' ([ordered]@{ type = 'function_call_output'; call_id = 'c3'; output = 'ok' }))                              # 18 ignored
    (& $cxMsg 'assistant' @('Done.', 'All good.'))                                                                                       # 19 final, two texts
    (& $cxRec 'event_msg' ([ordered]@{ type = 'agent_message'; message = 'Done.' }))                                                     # 20 ignored
)
$cxWant = "text:Checking one more thing.|tool:exec pwd|tool:shell git status|tool:exec_command dir|tool:update_plan|tool:local_shell bash -lc echo hi|tool:web_search how to x|text:Done.`n`nAll good."
$cxTt = Get-ChatqTurnText $cxFile -From -Provider 'Codex'
Check 'Codex, the last turn: after the last typed prompt - the harness message and the developer one are none - each tool kind as a line (the first line of what it ran, the name alone), the answer''s two texts one part; At the last line''s time; From the prompt''s line' (
    (& $erShape $cxTt) -eq $cxWant -and $cxTt.Cut -eq 0 -and $cxTt.From -eq $cxOff[9] -and
    $cxTt.At.ToUniversalTime() -eq [DateTimeOffset]::Parse('2026-12-20T10:00:20.000Z', [System.Globalization.CultureInfo]::InvariantCulture).UtcDateTime) "$(& $erShape $cxTt) from $($cxTt.From) at $($cxTt.At)"
Check 'Codex: the provider is read case-blind, -SkipSummary changes nothing, and without -From the result is Parts,Cut,At' (
    (& $erShape (Get-ChatqTurnText $cxFile -Provider 'codex' -SkipSummary)) -eq $cxWant -and
    ((Get-ChatqTurnText $cxFile -Provider 'CODEX').PSObject.Properties.Name -join ',') -eq 'Parts,Cut,At') ''
$cxTc = Get-ChatqTurnText $cxFile -Max 30 -From -Provider 'codex'
Check 'Codex, the front cut: the end kept, Cut says how much, From the first kept part''s line' (
    $cxTc.Cut -gt 0 -and (@($cxTc.Parts | ForEach-Object { $_.s.Length } | Measure-Object -Sum).Sum) -eq 30 -and @($cxTc.Parts)[-1].s -eq "Done.`n`nAll good." -and $cxTc.From -gt $cxOff[9]) "cut $($cxTc.Cut) from $($cxTc.From)"
$cxAll = Get-ChatqEarlierText $cxFile ((Get-Item -LiteralPath $cxFile).Length) -Provider 'Codex'
$cxAllWant = "you:first codex question $erHan|text:Looking around.|tool:exec ls -la|text:First answer.|you:last codex question|$cxWant"
Check 'Codex, earlier: you (the typed prompt only), text and tool in order, from the file''s end to its start' ((& $erShape $cxAll) -eq $cxAllWant -and $cxAll.Top -and $cxAll.From -eq 0 -and $cxAll.Cut -eq 0) "$(& $erShape $cxAll)"
$cxPg = Get-ChatqEarlierText $cxFile $cxTt.From -Provider 'codex'
Check 'Codex, earlier from the last turn''s From: the talk before the last prompt, to the start' ((& $erShape $cxPg) -eq "you:first codex question $erHan|text:Looking around.|tool:exec ls -la|text:First answer." -and $cxPg.Top) "$(& $erShape $cxPg)"
$cxSmall = Get-ChatqEarlierText $cxFile $cxTt.From -Max 24 -Provider 'codex'
Check 'Codex, earlier, a small page: whole lines back to -Max, From the earliest line looked at, not the top' ((& $erShape $cxSmall) -eq 'tool:exec ls -la|text:First answer.' -and $cxSmall.From -eq $cxOff[5] -and -not $cxSmall.Top -and $cxSmall.Cut -eq 0) "$(& $erShape $cxSmall) from $($cxSmall.From)"
Check 'Codex: a harness user message, a developer one and an event_msg are no prompt and show nothing' (
    -not (Get-ChatqTalkLine 'codex' (Get-Content -LiteralPath $cxFile -Encoding UTF8)[1]).Prompt -and @((Get-ChatqTalkLine 'codex' (Get-Content -LiteralPath $cxFile -Encoding UTF8)[1]).Parts).Count -eq 0 -and
    @((Get-ChatqTalkLine 'codex' (Get-Content -LiteralPath $cxFile -Encoding UTF8)[10]).Parts).Count -eq 0 -and @((Get-ChatqTalkLine 'codex' (Get-Content -LiteralPath $cxFile -Encoding UTF8)[20]).Parts).Count -eq 0) ''

$agFile = Join-Path $erDir 'agy-transcript.jsonl'
$agN = 0
$agStep = {
    param([int]$Index, [string]$Type, [string]$Status = 'DONE', $Extra)
    $script:agN++
    $o = [ordered]@{ step_index = $Index; source = $(if ($Type -eq 'USER_INPUT') { 'USER_EXPLICIT' } else { 'MODEL' }); type = $Type; status = $Status; created_at = ('2026-12-21T09:00:{0:d2}Z' -f $script:agN) }
    foreach ($k in $Extra.Keys) { $o[$k] = $Extra[$k] }
    ConvertTo-NodeJson $o 10
}
$agOff = & $erWrite $agFile @(
    (& $agStep 0 'SYSTEM_MESSAGE' 'DONE' @{ content = 'You are Antigravity.' })                                                                                   # 0 ignored
    (& $agStep 1 'USER_INPUT' 'DONE' @{ content = "<USER_REQUEST>`nfirst agy question $erHan`n</USER_REQUEST>`n<ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>" })     # 1 prompt
    (& $agStep 5 'PLANNER_RESPONSE' 'DONE' @{ content = 'Looking at it.'; thinking = 'hmm'; tool_calls = @([ordered]@{ name = 'run_command'; args = [ordered]@{ CommandLine = '"ls -la\nsecond"' } }) })   # 2 text + tool
    (& $agStep 2 'GENERIC' 'DONE' @{ content = 'files' })                                                                                                       # 3 ignored
    (& $agStep 6 'PLANNER_RESPONSE' 'DONE' @{ content = 'First answer.' })                                                                                      # 4 text
    (& $agStep 7 'USER_INPUT' 'DONE' @{ content = "<USER_REQUEST>`nlast agy question`n</USER_REQUEST>" })                                                       # 5 prompt
    (& $agStep 9 'PLANNER_RESPONSE' 'DONE' @{ content = 'Checking.'; tool_calls = @([ordered]@{ name = 'view_file'; args = [ordered]@{ AbsolutePath = '"C:\\x\\a.txt"'; StartLine = '1' } }, [ordered]@{ name = 'wait_ms'; args = [ordered]@{ n = 5 } }, [ordered]@{ name = 'noop'; args = [ordered]@{} }) })   # 6 text + 3 tools
    (& $agStep 3 'GENERIC' 'ERROR' @{ error = 'boom' })                                                                                                         # 7 ignored
    (& $agStep 4 'PLANNER_RESPONSE' 'CANCELED' @{ thinking = 'cancelled thought' })                                                                             # 8 nothing
    (& $agStep 8 'PLANNER_RESPONSE' 'DONE' @{ content = 'The long answer, cut.'; truncated_fields = @('content') })                                              # 9 text
)
$agWant = 'text:Checking.|tool:view_file C:\x\a.txt|tool:wait_ms 5|tool:noop|text:The long answer, cut.'
$agTt = Get-ChatqTurnText $agFile -From -Provider 'Antigravity'
Check 'Antigravity, the last turn: after the last USER_INPUT, in file order whatever the step_index - text, a tool line for each call (the first argument decoded from its JSON string, a number as it is, the name alone), a thinking-only CANCELED step and the results nothing, a truncated step as it is; At the last shown step''s created_at; From the prompt''s line' (
    (& $erShape $agTt) -eq $agWant -and $agTt.Cut -eq 0 -and $agTt.From -eq $agOff[5] -and
    $agTt.At.ToUniversalTime() -eq [DateTimeOffset]::Parse('2026-12-21T09:00:10Z', [System.Globalization.CultureInfo]::InvariantCulture).UtcDateTime) "$(& $erShape $agTt) from $($agTt.From) at $($agTt.At)"
$agAll = Get-ChatqEarlierText $agFile ((Get-Item -LiteralPath $agFile).Length) -Provider 'antigravity'
Check 'Antigravity, earlier: the typed prompt (inside USER_REQUEST, the metadata dropped, Hangul whole) as you, text and tool in order, to the start' (
    (& $erShape $agAll) -eq "you:first agy question $erHan|text:Looking at it.|tool:run_command ls -la|text:First answer.|you:last agy question|$agWant" -and $agAll.Top -and $agAll.From -eq 0) "$(& $erShape $agAll)"
$agPg = Get-ChatqEarlierText $agFile $agTt.From -Provider 'antigravity'
Check 'Antigravity, earlier from the last turn''s From: the talk before the last prompt' ((& $erShape $agPg) -eq "you:first agy question $erHan|text:Looking at it.|tool:run_command ls -la|text:First answer." -and $agPg.Top) "$(& $erShape $agPg)"

$erClaudeJson = ConvertTo-Json (Get-ChatqTurnText $erFile -From) -Compress -Depth 6
$erClaudeEarly = ConvertTo-Json (Get-ChatqEarlierText $erFile $erLen) -Compress -Depth 6
Check 'Claude is as it was: -Provider ''Claude'' (any case) gives the same turn and the same earlier page as no provider, and a Claude file read as codex shows nothing' (
    (ConvertTo-Json (Get-ChatqTurnText $erFile -From -Provider 'Claude') -Compress -Depth 6) -ceq $erClaudeJson -and
    (ConvertTo-Json (Get-ChatqEarlierText $erFile $erLen -Provider 'CLAUDE') -Compress -Depth 6) -ceq $erClaudeEarly -and
    @((Get-ChatqTurnText $erFile -Provider 'codex').Parts).Count -eq 0 -and @((Get-ChatqEarlierText $erFile $erLen -Provider 'agy').Parts).Count -eq 0) ''
$tjOne = Get-ChatqJobTurnText ([pscustomobject]@{ id = 'no-such-log-job'; provider = 'Codex'; path = $cxFile; sessionId = 'x' })
$tjTwo = Get-ChatqJobTurnText ([pscustomobject]@{ id = 'no-such-log-job'; provider = 'antigravity'; path = $agFile; sessionId = 'x' })
Check 'a job with no log falls back on its transcript for Codex and Antigravity too, by the job''s provider' ((& $erShape $tjOne) -eq $cxWant -and (& $erShape $tjTwo) -eq $agWant) "$(& $erShape $tjOne) / $(& $erShape $tjTwo)"

# the act, through a poll: a Claude chat by its handle
$erId = 'e4e4e4e4-e4e4-4e4e-8e4e-e4e4e4e4e4e4'
$pEr = New-FakeChat $bdProj $erId 'Earlier chat' 0.5 @('old prompt') -Mode 'default'
[System.IO.File]::AppendAllText($pEr, ((& $erUser 'earlier prompt') + "`n" + (& $erText 'earlier answer') + "`n" + (& $erUser 'newest prompt') + "`n" + (& $erText 'newest answer') + "`n"), $utf8)
$erHandle = { (Register-ChatqPicks $bdRc @(@{ Key = "chat|$erId"; Pick = @{ kind = 'chat'; sessionId = $erId; provider = 'claude'; cwd = $bdProj; title = 'Earlier chat'; home = $claudeHome; path = $pEr } }))["chat|$erId"] }
$hEr = & $erHandle
$null = Use-ChatqReplyState { param($st) $st.compose = @(); $st.composeRefusedAt = $null }
$erRd = & $bdSend (& $bdSeal 'read' ([ordered]@{ h = $hEr }))
$erBytes = [System.IO.File]::ReadAllBytes($pEr)
$erFrom0 = [int64]$erRd.Payload.from
Check 'read carries from: the offset of the newest prompt''s line - a line start of a CRLF file too' ($erRd.Payload.kind -eq 'reply' -and $erFrom0 -gt 0 -and $erBytes[$erFrom0 - 1] -eq 10 -and
    $utf8.GetString($erBytes, [int]$erFrom0, 60) -like '*"type":"user"*' -and (@($erRd.Payload.parts | ForEach-Object { $_.s }) -join '|') -eq 'newest answer') "from $erFrom0 / $($erRd.Payload | ConvertTo-Json -Compress -Depth 4)"
$erSt0 = Get-ChatqReplyState
$erPick0 = "$($erSt0.picks[$hEr].at)|$($erSt0.picks[$hEr].len)"
$erFull0 = [int]$erSt0.down.full
$n0 = $script:BdJoins.Count
$erR1 = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $hEr; from = $erFrom0 }))
$erSt1 = Get-ChatqReplyState
Check 'earlier, by the chat''s handle: a page on the down topic - the talk before the newest prompt, to the file''s start - no push, one more whole answer on the day, the handle''s at and len as the read left them' (
    $erR1.Payload.kind -eq 'earlier' -and $erR1.Payload.from -eq 0 -and $erR1.Payload.top -eq $true -and $erR1.Payload.cut -eq 0 -and
    (@($erR1.Payload.parts | ForEach-Object { "$($_.t):$($_.s)" }) -join '|') -eq 'you:old prompt|text:reply 1|you:earlier prompt|text:earlier answer' -and
    $script:BdJoins.Count -eq $n0 -and [int]$erSt1.down.full -eq $erFull0 + 1 -and "$($erSt1.picks[$hEr].at)|$($erSt1.picks[$hEr].len)" -eq $erPick0) "$($erR1.Payload | ConvertTo-Json -Compress -Depth 5)"
Check 'earlier: its own class and its own hour - 60 - so paging a long chat leaves read''s 20 alone; each page is a whole answer, with read' (
    $script:ChatqComposeActs['earlier'].Class -eq 'earlier' -and $script:ChatqComposeActs['earlier'].Kind -eq 'chat' -and $script:ChatqComposeLimits['earlier'] -eq 60 -and
    $script:ChatqComposeActs['read'].Class -eq 'read' -and $script:ChatqComposeLimits['read'] -eq 20) ''
# refusals: each an ack, none pushed
& $bdQuiet
$n0 = $script:BdJoins.Count
$erMidLine = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $hEr; from = $erFrom0 + 3 }))
& $bdQuiet
$erPast = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $hEr; from = $erBytes.Length + 50 }))
& $bdQuiet
$erFrac = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $hEr; from = 12.5 }))
& $bdQuiet
$erText0 = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $hEr; from = 'abc' }))
Check 'a from that is no line start of this file - the middle of a line, past the end, not a whole number, not a number - is an ack that says the transcript changed; nothing pushed' (
    (@($erMidLine, $erPast, $erFrac, $erText0) | Where-Object { $_.Payload.kind -eq 'ack' -and -not $_.Payload.ok -and $_.Payload.say -eq 'that chat''s transcript changed - open it again' }).Count -eq 4 -and
    $script:BdJoins.Count -eq $n0) "$($erMidLine.Payload.say) / $($erPast.Payload.say) / $($erFrac.Payload.say) / $($erText0.Payload.say)"
& $bdQuiet
chatnotify -FullText off *> $null
$erOff2 = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $hEr; from = $erFrom0 }))
chatnotify -FullText on *> $null
Check 'with whole answers off, earlier is refused too and says how to turn them on; nothing pushed' ($erOff2.Payload.kind -eq 'ack' -and -not $erOff2.Payload.ok -and $erOff2.Payload.say -like '*-FullText on*' -and $script:BdJoins.Count -eq $n0) "$($erOff2.Payload.say)"
& $bdQuiet
# A Codex rollout and an Antigravity transcript the index has no row for (the fixtures above, copied to
# the names their providers describe a chat by): read and earlier find the chat by the pick's own path
# (Get-ChatqRowById) and answer with the one reader's parts.
$cxRId = '01900000-0000-7000-8000-0000000000c1'
$cxRoll = Join-Path $erDir "rollout-2026-12-20T10-00-00-$cxRId.jsonl"
Copy-Item -LiteralPath $cxFile -Destination $cxRoll
$agRId = '01900000-0000-7000-8000-0000000000a9'
$agRDir = Join-Path $erDir "agyhome\brain\$agRId\.system_generated\logs"
$null = New-Item -ItemType Directory -Path $agRDir -Force
$agRoll = Join-Path $agRDir 'transcript.jsonl'
Copy-Item -LiteralPath $agFile -Destination $agRoll
$hCx = (Register-ChatqPicks $bdRc @(@{ Key = "chat|$cxRId"; Pick = @{ kind = 'chat'; sessionId = $cxRId; provider = 'codex'; cwd = $projA; title = 'Codex rollout thread'; home = $codexHome; path = $cxRoll } }))["chat|$cxRId"]
$hAg = (Register-ChatqPicks $bdRc @(@{ Key = "chat|$agRId"; Pick = @{ kind = 'chat'; sessionId = $agRId; provider = 'antigravity'; cwd = $projA; title = 'Agy transcript thread'; home = $null; path = $agRoll } }))["chat|$agRId"]
$null = Use-ChatqReplyState { param($st) $st.compose = @(); $st.composeRefusedAt = $null }
$cxRd = & $bdSend (& $bdSeal 'read' ([ordered]@{ h = $hCx }))
$agRd = & $bdSend (& $bdSeal 'read' ([ordered]@{ h = $hAg }))
Check 'a Codex and an Antigravity chat not in the index: read answers with the last turn''s parts, the time of its last line and the offset of the prompt''s line' (
    $cxRd.Payload.kind -eq 'reply' -and (& $erShape $cxRd.Payload) -eq $cxWant -and $cxRd.Payload.from -eq $cxOff[9] -and $cxRd.Payload.cut -eq 0 -and (ConvertTo-ChatqDate $cxRd.Payload.at).ToUniversalTime() -eq [datetime]::new(2026, 12, 20, 10, 0, 20, [System.DateTimeKind]::Utc) -and
    $agRd.Payload.kind -eq 'reply' -and (& $erShape $agRd.Payload) -eq $agWant -and $agRd.Payload.from -eq $agOff[5] -and $agRd.Payload.cut -eq 0 -and (ConvertTo-ChatqDate $agRd.Payload.at).ToUniversalTime() -eq [datetime]::new(2026, 12, 21, 9, 0, 10, [System.DateTimeKind]::Utc)) "$($cxRd.Payload | ConvertTo-Json -Compress -Depth 4) / $($agRd.Payload | ConvertTo-Json -Compress -Depth 4)"
& $bdQuiet
$n0 = $script:BdJoins.Count
$cxEr = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $hCx; from = [int64]$cxRd.Payload.from }))
$agEr = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $hAg; from = [int64]$agRd.Payload.from }))
Check 'a Codex and an Antigravity chat: earlier pages back from the read''s from - you, text and tool in order, to the start - an earlier page and no push' (
    $cxEr.Payload.kind -eq 'earlier' -and $cxEr.Payload.top -eq $true -and $cxEr.Payload.from -eq 0 -and (& $erShape $cxEr.Payload) -eq "you:first codex question $erHan|text:Looking around.|tool:exec ls -la|text:First answer." -and
    $agEr.Payload.kind -eq 'earlier' -and $agEr.Payload.top -eq $true -and $agEr.Payload.from -eq 0 -and (& $erShape $agEr.Payload) -eq "you:first agy question $erHan|text:Looking at it.|tool:run_command ls -la|text:First answer." -and
    $script:BdJoins.Count -eq $n0) "$(& $erShape $cxEr.Payload) / $(& $erShape $agEr.Payload) / $($cxEr.Payload.say) / $($agEr.Payload.say)"
$cxMis = Get-ChatqRowById -Id $agRId -Provider 'codex' -Path $agRoll
$cxRow = Get-ChatqRowById -Id $cxRId -Provider 'Codex' -Path $cxRoll
$agRow = Get-ChatqRowById -Id $agRId -Provider 'antigravity' -Path $agRoll
Check 'Get-ChatqRowById: a Codex or Antigravity chat the index lacks is described from its path alone and by its provider; another id, no path or another tool''s is none' (
    $cxRow.Provider -eq 'codex' -and $cxRow.Id -eq $cxRId -and $cxRow.Path -eq $cxRoll -and $agRow.Provider -eq 'antigravity' -and $agRow.Id -eq $agRId -and
    $null -eq $cxMis -and $null -eq (Get-ChatqRowById -Id $cxRId -Provider 'codex') -and $null -eq (Get-ChatqRowById -Id $cxRId -Provider 'gemini' -Path $cxRoll)) "$($cxRow.Provider)/$($agRow.Provider)"
# the hour's 60: the 61st is refused, and read is not
$null = Use-ChatqReplyState { param($st) $st.composeRefusedAt = $null; $st.compose = @(1..60 | ForEach-Object { @{ at = (Get-ChatqStamp); act = 'earlier' } }) }
$erMany = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $hEr; from = $erFrom0 }))
$erRdAgain = & $bdSend (& $bdSeal 'read' ([ordered]@{ h = $hEr }))
$null = Use-ChatqReplyState { param($st) $st.compose = @(); $st.composeRefusedAt = $null }
Check 'earlier: the 61st in an hour is refused; a read is not, for it has its own count' (-not $erMany.Payload.ok -and $erMany.Payload.say -like 'too many*' -and $erRdAgain.Payload.kind -eq 'reply') "$($erMany.Payload.say) / $($erRdAgain.Payload.kind)"

# --- the alert page's earlier messages: by the alert's own id, the first page from -1 ----------
# The alert's entry in replies.json keeps the transcript's length as the alert went (len); the
# first page ends where the turn the alert showed began, read as the file was then, however the
# chat went on after it. Get-ChatqTurnText -End is that reading.
$eaId = 'a5a5a5a5-a5a5-4a5a-8a5a-a5a5a5a5a5a5'
$pEa = New-FakeChat $bdProj $eaId 'Alert chat' 0.5 @('p1', 'p2') -Mode 'default'
$eaAdd = { param([string[]]$Lines) [System.IO.File]::AppendAllText($pEa, (($Lines -join "`n") + "`n"), $utf8) }
$eaLinePrompt = & $erUser 'big prompt'
$eaBigAt = (Get-Item -LiteralPath $pEa).Length + $utf8.GetByteCount($eaLinePrompt) + 1
# the saved FullMax, not $bdRc's: an earlier check here changed it
$eaMax = (Get-ChatqReplyConfig).FullMax
& $eaAdd @($eaLinePrompt, (& $erText ('z' * ($eaMax + 5000))))
$eaTurnAt = (Get-Item -LiteralPath $pEa).Length
& $eaAdd @((& $erUser 'alert prompt'), (& $erText 'alert answer'))
$eaJob = ConvertTo-ChatqLiveJob @{ sessionId = $eaId; title = 'Alert chat'; path = $pEa; cwd = $bdProj; home = $claudeHome }
$eaAid = (New-ChatqReplyAlert -Event 'done' -Job $eaJob -Rc $bdRc).Aid
$eaLen = (Get-Item -LiteralPath $pEa).Length
& $eaAdd @((& $erUser 'newer prompt'), (& $erText 'newer answer'))
$eaNow = Get-ChatqTurnText $pEa -From
$eaOld = Get-ChatqTurnText $pEa -From -End $eaLen
$eaZero = Get-ChatqTurnText $pEa -From -End 0
Check 'Get-ChatqTurnText -End: the turn as the file was at that length - the alert''s, not the newer one; its From the alert prompt''s line; -End 0 is the file as it is' (
    (& $erShape $eaNow) -eq 'text:newer answer' -and (& $erShape $eaOld) -eq 'text:alert answer' -and $eaOld.From -eq $eaTurnAt -and
    (& $erShape $eaZero) -eq 'text:newer answer' -and $eaZero.From -eq $eaNow.From) "now $(& $erShape $eaNow) / old $(& $erShape $eaOld) @$($eaOld.From) want $eaTurnAt"
Check 'Get-ChatqTurnText -End past the file''s length is $null (it was rewritten); without -End the result is as it was' (
    $null -eq (Get-ChatqTurnText $pEa -From -End ((Get-Item -LiteralPath $pEa).Length + 1)) -and $null -ne (Get-ChatqTurnText $pEa -From -End ((Get-Item -LiteralPath $pEa).Length)) -and
    ((Get-ChatqTurnText $pEa -End $eaLen).PSObject.Properties.Name -join ',') -eq 'Parts,Cut,At') ''

& $bdQuiet
$null = Use-ChatqReplyState { param($st) $st.compose = @(); $st.composeRefusedAt = $null }
$eaSt0 = Get-ChatqReplyState
$eaUses0 = [int]$eaSt0.alerts[$eaAid].uses
$eaFull0 = [int]$eaSt0.down.full
$n0 = $script:BdJoins.Count
$eaR1 = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $eaAid; from = -1 }))
$eaR2 = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $eaAid; from = [int64]$eaR1.Payload.from }))
$eaSt1 = Get-ChatqReplyState
$eaP1 = @($eaR1.Payload.parts)
Check 'earlier by an alert''s id, from -1, after the chat went on: a page that ends before the alert''s turn - its prompt and answer are not in it - the front of the long answer cut, ending at that answer''s line' (
    $eaR1.Payload.kind -eq 'earlier' -and $eaR1.Payload.from -eq $eaBigAt -and -not $eaR1.Payload.top -and $eaR1.Payload.cut -eq 5000 -and $eaP1.Count -eq 1 -and
    $eaP1[0].t -eq 'text' -and $eaP1[0].s.Length -eq $eaMax -and ($eaR1.Payload | ConvertTo-Json -Compress -Depth 5) -notmatch 'alert (prompt|answer)|newer') "$($eaR1.Payload | ConvertTo-Json -Compress -Depth 3 | ForEach-Object { $_.Substring(0, [Math]::Min(200, $_.Length)) }) want from $eaBigAt"
Check 'and that from pages on, by the same alert id, to the chat''s start - the older talk in order' (
    $eaR2.Payload.kind -eq 'earlier' -and $eaR2.Payload.from -eq 0 -and $eaR2.Payload.top -eq $true -and
    (& $erShape $eaR2.Payload) -eq 'you:p1|text:reply 1|you:p2|text:reply 2|you:big prompt') "$(& $erShape $eaR2.Payload)"
Check 'both pages: no push, two more whole answers on the day, two in the earlier class, and the alert''s own 20 uses untouched' (
    $script:BdJoins.Count -eq $n0 -and [int]$eaSt1.down.full -eq $eaFull0 + 2 -and [int]$eaSt1.alerts[$eaAid].uses -eq $eaUses0 -and
    @($eaSt1.compose | Where-Object { $_.act -eq 'earlier' }).Count -eq 2) "$($script:BdJoins.Count - $n0) pushes, full $([int]$eaSt1.down.full - $eaFull0), uses $($eaSt1.alerts[$eaAid].uses)"

# refusals: each an ack, none pushed - an id nobody has, an alert past its time, -1 with a
# board handle, compose off; and the Codex and Antigravity alerts, which are answered
& $bdQuiet
$n0 = $script:BdJoins.Count
$eaUnk = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = 'abcdefghij'; from = -1 }))
& $bdQuiet
$eaExpAid = (New-ChatqReplyAlert -Event 'done' -Job $eaJob -Rc $bdRc).Aid
$null = Use-ChatqReplyState { param($st) $st.alerts[$eaExpAid].expires = (Get-Date).ToUniversalTime().AddHours(-1).ToString('o') }
$eaExp = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $eaExpAid; from = -1 }))
& $bdQuiet
$eaCxJob = [pscustomobject]@{ id = $null; seq = $null; sessionId = $cxRId; provider = 'codex'; title = 'Codex rollout thread'; path = $cxRoll; cwd = $projA; home = $codexHome; state = 'live'; live = $true }
$eaCxAid = (New-ChatqReplyAlert -Event 'done' -Job $eaCxJob -Rc $bdRc).Aid
$eaCx = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $eaCxAid; from = -1 }))
& $bdQuiet
$eaAgJob = [pscustomobject]@{ id = $null; seq = $null; sessionId = $agRId; provider = 'antigravity'; title = 'Agy transcript thread'; path = $agRoll; cwd = $projA; home = $null; state = 'live'; live = $true }
$eaAgAid = (New-ChatqReplyAlert -Event 'done' -Job $eaAgJob -Rc $bdRc).Aid
$eaAg = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $eaAgAid; from = -1 }))
& $bdQuiet
# the same Codex alert as the outbox hands it on: the record Send-ChatqLiveAlert writes, read back as
# Send-ChatqOutboxFile reads it, through ConvertTo-ChatqLiveJob - the record carries the provider (Claude's
# when it names none) - the entry says codex, so its page is read as one
$eaSeam = $script:ChatqLiveSendSeam
$script:ChatqLiveSendSeam = { param($a) }
$eaOb = Send-ChatqLiveAlert ([ordered]@{ event = 'done'; text = 'x'; priority = 1; sessionId = $cxRId; provider = 'Codex'; title = 'Codex rollout thread'; path = $cxRoll; cwd = $projA; home = $codexHome })
$script:ChatqLiveSendSeam = $eaSeam
$eaCxLive = ConvertTo-ChatqLiveJob (Read-ChatqJson $eaOb)
Remove-Item -LiteralPath $eaOb -Force
$eaNoProv = ConvertTo-ChatqLiveJob @{ sessionId = $cxRId; title = 'x' }
$eaCxLAid = (New-ChatqReplyAlert -Event 'done' -Job $eaCxLive -Rc $bdRc).Aid
& $bdQuiet
$eaCxL = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $eaCxLAid; from = -1 }))
& $bdQuiet
Check 'the outbox record and ConvertTo-ChatqLiveJob keep the alert''s provider, claude when it names none; a live Codex alert''s earlier page is read from the rollout' (
    $eaCxLive.provider -eq 'Codex' -and $eaNoProv.provider -eq 'claude' -and (Get-ChatqReplyState).alerts[$eaCxLAid].provider -eq 'Codex' -and
    $eaCxL.Payload.kind -eq 'earlier' -and (& $erShape $eaCxL.Payload) -eq "you:first codex question $erHan|text:Looking around.|tool:exec ls -la|text:First answer.") "$($eaCxLive.provider) / $($eaNoProv.provider) / $(& $erShape $eaCxL.Payload) / $($eaCxL.Payload.say)"
$eaBoard = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $hEr; from = -1 }))
& $bdQuiet
chatnotify -Compose off *> $null
$eaOffR = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $eaAid; from = -1 }))
chatnotify -Compose on *> $null
& $bdQuiet
$eaGone = 'that alert expired - open the chat from the board'
Check 'an alert id the PC does not have, and an alert past its time: an ack that says so, no push' (
    @($eaUnk, $eaExp | Where-Object { $_.Payload.kind -eq 'ack' -and -not $_.Payload.ok -and $_.Payload.say -eq $eaGone }).Count -eq 2 -and $script:BdJoins.Count -eq $n0) "$($eaUnk.Payload.say) / $($eaExp.Payload.say)"
Check 'a Codex and an Antigravity alert: the alert page''s first page is the talk before the alert''s turn, to the start, and no push' (
    $eaCx.Payload.kind -eq 'earlier' -and $eaCx.Payload.top -eq $true -and $eaCx.Payload.from -eq 0 -and (& $erShape $eaCx.Payload) -eq "you:first codex question $erHan|text:Looking around.|tool:exec ls -la|text:First answer." -and
    $eaAg.Payload.kind -eq 'earlier' -and $eaAg.Payload.top -eq $true -and $eaAg.Payload.from -eq 0 -and (& $erShape $eaAg.Payload) -eq "you:first agy question $erHan|text:Looking at it.|tool:run_command ls -la|text:First answer." -and
    $script:BdJoins.Count -eq $n0) "$(& $erShape $eaCx.Payload) / $($eaCx.Payload.say) / $(& $erShape $eaAg.Payload) / $($eaAg.Payload.say)"
Check 'from -1 with a board handle: the transcript changed, an ack and no push - -1 is the alert page''s alone' (
    $eaBoard.Payload.kind -eq 'ack' -and -not $eaBoard.Payload.ok -and $eaBoard.Payload.say -eq 'that chat''s transcript changed - open it again' -and $script:BdJoins.Count -eq $n0) "$($eaBoard.Payload.say)"
Check 'compose off: the alert page''s earlier is refused as any act is, and says how to turn it on' (
    $eaOffR.Payload.kind -eq 'ack' -and -not $eaOffR.Payload.ok -and $eaOffR.Payload.say -like '*chatnotify -Compose on*' -and $script:BdJoins.Count -eq $n0) "$($eaOffR.Payload.say)"

# an alert whose turn is the chat's first: an empty page that is the start
$eoId = 'b6b6b6b6-b6b6-4b6b-8b6b-b6b6b6b6b6b6'
$pEo = New-FakeChat $bdProj $eoId 'Only turn' 0.5 @('only prompt') -Mode 'default'
$eoAid = (New-ChatqReplyAlert -Event 'done' -Job (ConvertTo-ChatqLiveJob @{ sessionId = $eoId; title = 'Only turn'; path = $pEo; cwd = $bdProj; home = $claudeHome }) -Rc $bdRc).Aid
$eoR = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $eoAid; from = -1 }))
Check 'an alert on the chat''s first turn: from 0, top, no parts, nothing read on' (
    $eoR.Payload.kind -eq 'earlier' -and $eoR.Payload.from -eq 0 -and $eoR.Payload.top -eq $true -and $eoR.Payload.cut -eq 0 -and @($eoR.Payload.parts).Count -eq 0 -and $script:BdJoins.Count -eq $n0) "$($eoR.Payload | ConvertTo-Json -Compress -Depth 3)"
# an alert with no len (words older than the push): the file as it is now - the alert's turn is in the page
$eaNoLenAid = (New-ChatqReplyAlert -Event 'done' -Job $eaJob -Rc $bdRc -SeenAt ((Get-Date).AddHours(-1))).Aid
$eaNl = & $bdSend (& $bdSeal 'earlier' ([ordered]@{ h = $eaNoLenAid; from = -1 }))
Check 'an alert with no saved length reads the file as it is now: the page ends at the newer turn, so the alert''s own turn is in it' (
    $null -eq (Get-ChatqReplyState).alerts[$eaNoLenAid].len -and $eaNl.Payload.kind -eq 'earlier' -and (& $erShape $eaNl.Payload) -like '*you:alert prompt|text:alert answer' -and (& $erShape $eaNl.Payload) -notlike '*newer*') "$(& $erShape $eaNl.Payload)"

# --- a relay that keeps what goes to the phone (reply.relay) ------------------------------
$cfg = Get-ChatqConfig; Set-ChatqProp $cfg.reply 'relay' 'https://relay.example.workers.dev'; Save-ChatqJson $script:ChatqConfigPath $cfg
$rlRc = Get-ChatqReplyConfig
$rlTopic = Get-ChatqDownTopic $rlRc.Master
$rlKeep = "https://relay.example.workers.dev/$rlTopic/keep?title="
$rlRefuse = { param($m, $u) if ($u -like '*/keep`?title=*') { 'the relay is out' } }
$rlDay = { $null = Use-ChatqReplyState { param($st) $st.down = @{ day = (Get-Date).ToString('yyyy-MM-dd', [System.Globalization.CultureInfo]::InvariantCulture); full = 0; other = 0 }; $st.compose = @(); $st.composeRefusedAt = $null } }
$rlCounts = { $d = (Get-ChatqReplyState).down; "$([int]$d.full)/$([int]$d.other)" }
$rlJob = (New-ChatqJob -Row (Get-ChatqRowById -Id $idBa -Provider claude) -Prompt 'relay it' -Kind prompt).Job
Complete-ChatqJob $rlJob 'done' ([pscustomobject]@{ kind = 'done'; reason = 'finished' }) 'finished'
& $rlDay
$script:BdOrder.Clear(); $script:BdDown.Clear()
$sentR = Send-ChatqAlert 'done' 'finished' 1 -Job $rlJob
$jR = & $bdLastJoin
$aR = $jR.F['a']
$dR = @($script:BdDown)[0]
$oR = if ($dR) { (Unprotect-ChatqDownMessage $dR.Body $bdD $aR).Payload } else { $null }
$sR = Get-ChatqDownSent $aR
Check 'a relay keeps the whole answer: one POST to its keep route, nothing to ntfy.sh, nothing counted, f=1 in the link, noted as an attachment is' (
    $sentR -and ($script:BdOrder -join ',') -eq 'down,join' -and $script:BdDown.Count -eq 1 -and $dR.Method -eq 'POST' -and $dR.Url -ceq "$rlKeep$aR" -and
    $oR.kind -eq 'reply' -and $jR.F['f'] -eq '1' -and (& $rlCounts) -eq '0/0' -and $sR.Attached) "$($dR.Method) $($dR.Url) / $(& $rlCounts) / $($jR.Q['url'])"
$script:BdDownFail = $rlRefuse
$script:ChatqDownErrAt = $null
$rlLog = Join-Path $script:ChatqLogDir 'replies.log'
$rlSaid = { @(Get-Content -LiteralPath $rlLog -EA SilentlyContinue | Where-Object { $_ -match 'down: the relay did not keep .* - the relay is out' }).Count }
$said0 = & $rlSaid
$script:BdDown.Clear()
$sentR = Send-ChatqAlert 'done' 'finished' 1 -Job $rlJob
$jR = & $bdLastJoin
$aR = $jR.F['a']
Check 'the relay not keeping it: the whole answer with an alert does not go to ntfy.sh - not counted, not in downSent, no f=1, the push goes, a line in replies.log' (
    $sentR -and $script:BdDown.Count -eq 0 -and (& $rlCounts) -eq '0/0' -and -not (Get-ChatqDownSent $aR) -and -not $jR.F.ContainsKey('f') -and (& $rlSaid) -eq $said0 + 1) "$($script:BdDown.Count) downs / $(& $rlCounts) / $($jR.Q['url'])"
$rlRead = {
    $script:BdSeq++
    $script:BdFeed = ([ordered]@{ id = "bdmsg$($script:BdSeq)"; time = 1; event = 'message'; topic = 't'; message = (Protect-ChatqReplyMessage -Key $bdKey -Aid $aR -Act read) } | ConvertTo-Json -Compress)
    $script:BdDown.Clear()
    $null = Invoke-ChatqReplyPoll -Force
}
& $rlRead
$dR = @($script:BdDown)[0]
$oR = if ($dR) { (Unprotect-ChatqDownMessage $dR.Body $bdD $aR).Payload } else { $null }
Check 'opened, the page asks by read: with the relay still refusing it goes through ntfy.sh, and is counted then' (
    $script:BdDown.Count -eq 1 -and $dR.Url -ceq "$($rlRc.Server)/$rlTopic" -and $dR.Headers['X-Title'] -eq $aR -and $oR.kind -eq 'reply' -and (& $rlCounts) -eq '1/0') "$($script:BdDown.Count) downs / $(& $rlCounts)"
# the relay back and the page loaded again: kept there, so the poll has the
# answer and not a refusal that would hide ntfy.sh's copy
$script:BdDownFail = $null
& $rlRead
$dR = @($script:BdDown)[0]
$oR = if ($dR) { (Unprotect-ChatqDownMessage $dR.Body $bdD $aR).Payload } else { $null }
Check 'asked by read again after an inline ntfy.sh send, the relay back: the answer kept, no refusal, nothing more counted' (
    $script:BdDown.Count -eq 1 -and $dR.Url -ceq "$rlKeep$aR" -and $oR.kind -eq 'reply' -and (& $rlCounts) -eq '1/0') "$($script:BdDown.Count) downs $($oR.kind) / $(& $rlCounts)"
$script:BdDownFail = $rlRefuse
# the day's whole answers used, the relay still out: today's words, the ack
# itself counted on its way through ntfy.sh
$cfg = Get-ChatqConfig; Set-ChatqProp $cfg.reply 'downPerDay' 1; Save-ChatqJson $script:ChatqConfigPath $cfg
$null = Use-ChatqReplyState { param($st) $st.downSent.Remove($aR) }
& $rlRead
$dR = @($script:BdDown)[0]
$oR = if ($dR) { (Unprotect-ChatqDownMessage $dR.Body $bdD $aR).Payload } else { $null }
Check 'the relay out and the day''s whole answers used: today''s words, and the ack counted on its way through ntfy.sh' (
    $script:BdDown.Count -eq 1 -and $oR.kind -eq 'ack' -and -not $oR.ok -and $oR.say -eq 'today''s 1 whole answers are used (ntfy.sh''s free limit)' -and (& $rlCounts) -eq '1/1') "$($oR.say) / $(& $rlCounts)"
$cfg = Get-ChatqConfig; $cfg.reply.PSObject.Properties.Remove('downPerDay'); Save-ChatqJson $script:ChatqConfigPath $cfg
$rlBoard = {
    # a board asked, and what answered it, whichever way it went
    $sealed = & $bdSeal 'board' $null
    $script:BdSeq++
    $script:BdFeed = ([ordered]@{ id = "bdmsg$($script:BdSeq)"; time = 1; event = 'message'; topic = 't'; message = $sealed.Message } | ConvertTo-Json -Compress)
    $script:BdDown.Clear(); $script:ChatqBoardCache = $null
    $null = Invoke-ChatqReplyPoll -Force
    $ans = @($script:BdDown)[0]
    [pscustomobject]@{ Downs = $script:BdDown.Count; Url = [string]$ans.Url; Cid = $sealed.Cid; Payload = $(if ($ans) { (Unprotect-ChatqDownMessage $ans.Body $bdD $sealed.Cid).Payload } else { $null }) }
}
& $rlDay
$script:BdDownFail = $null
$rb = & $rlBoard
Check 'a board the relay keeps: nothing to ntfy.sh, nothing counted, and no "left" - the page warns of no count it does not spend' (
    $rb.Downs -eq 1 -and $rb.Url -ceq "$rlKeep$($rb.Cid)" -and $rb.Payload.kind -eq 'board' -and @($rb.Payload.PSObject.Properties.Name) -notcontains 'left' -and (& $rlCounts) -eq '0/0') "$($rb.Url) / $(& $rlCounts)"
$script:BdDownFail = $rlRefuse
$rb = & $rlBoard
Check 'the relay not keeping a board: through ntfy.sh as without one, counted once, with its "left"' (
    $rb.Downs -eq 1 -and $rb.Url -ceq "$($rlRc.Server)/$rlTopic" -and $rb.Payload.kind -eq 'board' -and @($rb.Payload.PSObject.Properties.Name) -contains 'left' -and (& $rlCounts) -eq '0/1') "$($rb.Url) / $(& $rlCounts)"
$null = Use-ChatqReplyState { param($st) $st.down.full = $rlRc.DownPerDay; $st.down.other = 50 }
$rb = & $rlBoard
$rlNoneSpent = $rb.Downs -eq 0 -and (& $rlCounts) -eq "$($rlRc.DownPerDay)/50"
$script:BdDownFail = $null
$rb = & $rlBoard
Check 'the day''s count used: nothing through ntfy.sh, while a relay that keeps still answers' ($rlNoneSpent -and $rb.Downs -eq 1 -and $rb.Payload.kind -eq 'board' -and $rb.Url -ceq "$rlKeep$($rb.Cid)") "$rlNoneSpent $($rb.Downs) $($rb.Url)"
# both refusing: the relay's line takes the 10 minutes' one, ntfy.sh's is still written
$script:BdDownFail = { param($m, $u) 'both are out' }
$script:ChatqDownErrAt = $null
$rlBoth = { @(Get-Content -LiteralPath $rlLog -EA SilentlyContinue | Where-Object { $_ -match 'down: .*both are out' }).Count }
$both0 = & $rlBoth
$null = Send-ChatqDown $rlRc 'abcdefghij' ([ordered]@{ v = 3; kind = 'x' })
$null = Send-ChatqDown $rlRc 'abcdefghij' ([ordered]@{ v = 3; kind = 'x' })
Check 'the relay and ntfy.sh both refusing: a line for each, then quiet for 10 minutes' ((& $rlBoth) -eq $both0 + 2) "$((& $rlBoth) - $both0)"
$script:BdDownFail = $null
# a phone paired before the relay was set looks at ntfy.sh: nothing is kept
$cfg = Get-ChatqConfig; Set-ChatqProp $cfg.reply 'pairedRelay' ''; Save-ChatqJson $script:ChatqConfigPath $cfg
& $rlDay
$rb = & $rlBoard
Check 'a relay the phone was not paired through: through ntfy.sh as without one, counted' (
    $rb.Downs -eq 1 -and $rb.Url -ceq "$($rlRc.Server)/$rlTopic" -and (& $rlCounts) -eq '0/1') "$($rb.Url) / $(& $rlCounts)"
$cfg = Get-ChatqConfig; foreach ($k in 'relay', 'pairedRelay') { $cfg.reply.PSObject.Properties.Remove($k) }; Save-ChatqJson $script:ChatqConfigPath $cfg
& $rlDay
$script:ChatqDownErrAt = $null
# "pair again" goes by the relay the pairing link carried (reply.pairedRelay),
# not by the one saved last: saved back to that one, the phone has it already.
# The config is changed in memory only; a 1 is a save that said it
$pgCfg = Get-ChatqConfig
$pgSave = { @(foreach ($u in $args) { $l = New-Object System.Collections.ArrayList; $null = Set-ChatqDownChanges $pgCfg @{ Relay = $u } { param($t, $c) $null = $l.Add([string]$t) }; [int][bool]@($l -like '*pair again*').Count }) -join '' }
$pgA = 'https://a.example'; $pgB = 'https://b.example'
# paired through A (the note by hand, its slash left on): to B, back, off, back
Set-ChatqProp $pgCfg.reply 'relay' $pgA; Set-ChatqProp $pgCfg.reply 'pairedRelay' "$pgA/"
$pg1 = & $pgSave $pgB $pgA '' $pgA
# paired before the note: the relay it had is noted as it is changed
$pgCfg.reply.PSObject.Properties.Remove('pairedRelay')
$pg2 = & $pgSave $pgB $pgA
$pg2Note = [string]$pgCfg.reply.pairedRelay
# paired with no relay: -Relay off again takes the phone back to what it has
$pgCfg.reply.PSObject.Properties.Remove('relay'); Set-ChatqProp $pgCfg.reply 'pairedRelay' ''
$pg3 = & $pgSave $pgA ''
Check 'pair again is said only for a relay the pairing''s link did not carry: saved back to that one, or off again when it carried none, nothing' (
    $pg1 -eq '1010' -and $pg2 -eq '10' -and $pg2Note -ceq $pgA -and $pg3 -eq '10' -and -not $pgCfg.reply.PSObject.Properties['relay']) "$pg1 / $pg2 $pg2Note / $pg3"

# --- put it all back ------------------------------------------------------------------------
foreach ($j in @(Get-ChatqJobs | Where-Object { $_.id -notin $bdJobsBefore })) { $j.state = 'skipped'; $null = Remove-ChatqJob $j 'test' }
Remove-Item -LiteralPath $pBa, $pBb, $pBc, $pBd, $pEr, $pEa, $pEo, $cxRoll -Force -EA SilentlyContinue
Remove-Item -LiteralPath (Join-Path $erDir 'agyhome') -Recurse -Force -EA SilentlyContinue
Remove-Item -LiteralPath $bdProj, $bdGone -Recurse -Force -EA SilentlyContinue
Remove-Item -LiteralPath $script:ChatqWakePath -Force -EA SilentlyContinue
# Web Push's act (native/SPEC.md 2.13) is chatqd's: here it is answered so
& $bdQuiet
$bdPu = & $bdSend (& $bdSeal 'push' @{ op = 'key' })
Check 'a push act is answered: it needs the native program' ($bdPu.Payload.kind -eq 'push' -and $bdPu.Payload.on -eq $false -and $bdPu.Payload.why -eq 'needs the native program') ($bdPu.Payload | ConvertTo-Json -Compress)
if ($keyC) { Remove-Item -LiteralPath (Join-Path $script:ChatqAutoDir "$keyC.json") -Force -EA SilentlyContinue }
Restore-TestFile $script:ChatqConfigPath $bdCfgWas
Remove-Item -LiteralPath $script:ChatqReplyPath -Force -EA SilentlyContinue
$script:ChatqJoinSeam = $bdWas.Join
$script:ChatqReplyPollSeam = $bdWas.Poll
$script:ChatqDownSeam = $bdWas.Down
$script:ChatqSpawn = $bdWas.Spawn
$script:ChatqAliveSeam = $bdWas.Alive
$script:ChatqBoardCache = $null
$script:ChatqReplyPolledAt = $null; $script:ChatqReplyErrAt = $null; $script:ChatqReplySavedAt = $null
$script:ChatqReplySeen = @{}; $script:ChatqReplyHandled = @{}; $script:ChatqReplyJunkLog = @{}
$env:CHATQ_WATCHER = '1'
