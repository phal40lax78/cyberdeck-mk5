# tests/sections/sandbox.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# --- sandbox -----------------------------------------------------------------
$claudeHome = Join-Path $sb 'claude'
$codexHome = Join-Path $sb 'codex'
$work = Join-Path $sb 'work'
$projA = Join-Path $work 'projA'
$projM = Join-Path $work 'projA-Mobile'
foreach ($d in $claudeHome, $codexHome, $projA, $projM, (Join-Path $sb 'tool')) { $null = New-Item -ItemType Directory -Path $d -Force }
Copy-Item -LiteralPath (Join-Path $root 'Chat-Session-Agent-Mk5.ps1') -Destination (Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')
Copy-Item -LiteralPath (Join-Path $root 'src') -Destination (Join-Path $sb 'tool') -Recurse
# run-tests.ps1 -Chatqd: the exe where an install has it, bin/<version>/, the
# version the loader's own. No bin/ at all without the switch.
if ($suiteChatqd) {
    $suiteVer = [regex]::Match([System.IO.File]::ReadAllText((Join-Path $root 'Chat-Session-Agent-Mk5.ps1')), "\`$script:ChatVersion = '(\d+\.\d+\.\d+)'").Groups[1].Value
    $suiteBin = [System.IO.Path]::Combine($sb, 'tool', 'bin', $suiteVer, 'x86_64-pc-windows-msvc')
    $null = New-Item -ItemType Directory -Path $suiteBin -Force
    Copy-Item -LiteralPath $suiteChatqd -Destination (Join-Path $suiteBin 'chatqd.exe')
}
# A section that copies the tool to a folder of its own copies this too, so
# the copy has the chatqd an install has; without -Chatqd there is none.
function Copy-SuiteBin([string]$To) {
    if ($suiteChatqd) { Copy-Item -LiteralPath (Join-Path $sb 'tool\bin') -Destination $To -Recurse -Force }
}

$env:CLAUDE_CONFIG_DIR = $claudeHome
$env:CODEX_HOME = $codexHome
# Copilot CLI's home: a real ~/.copilot is never read, and its CLI is the fake
$env:COPILOT_HOME = Join-Path $sb 'copilot-cli'
$env:CHATQ_COPILOTCLI = Join-Path $here 'fake-claude.cmd'
# Gemini CLI's home is the PARENT of .gemini: a real ~/.gemini is never read
$gmHome = Join-Path $sb 'gemini-cli'
$gmRoot = Join-Path $gmHome '.gemini'
$env:GEMINI_CLI_HOME = $gmHome
# Copilot's store too: an index sync without -Provider would otherwise read
# this machine's real Copilot chats into the sandbox
$codeUser = Join-Path $sb 'code-user'
$env:CHAT_CODE_USER = $codeUser
$env:CHATQ_CLAUDE = Join-Path $here 'fake-claude.cmd'
$env:CHATQ_CODEX = Join-Path $here 'fake-claude.cmd'
# agy is never found on the PATH or in ~/.gemini/bin here: this fake or none
$env:CHATQ_ANTIGRAVITY = Join-Path $here 'fake-claude.cmd'
$env:CHATQ_WATCHER = '1'      # no auto-start from the load below
# all 25 parts, the overlay's own among them, which a shell's load leaves
# out - for this run and every child it starts
$env:CHATQ_ALLPARTS = '1'
# gh's login is this machine's, whatever the sandbox: no run - child
# processes included - ever reaches it
$env:CHATQ_GH = Join-Path $here 'no-such-gh.exe'
# nor does any run - its children included, which inherit this - ever bring
# a real window to the front: the overlay's exe refuses the calls for it
$env:CHATQ_NOFRONT = '1'
foreach ($n in 'FAKE_RECORD', 'FAKE_SCENARIO', 'FAKE_LAND', 'FAKE_STDERR', 'FAKE_SLEEP', 'FAKE_AGENTS', 'FAKE_AGENTS_SEEN', 'FAKE_VERSION', 'FAKE_APPSERVER', 'FAKE_APPSERVER_NOMETHOD', 'FAKE_APPSERVER_SLEEP_METHOD', 'FAKE_CODEX_QUEUE', 'FAKE_CODEX_QUEUE_RACE', 'CHATQ_CODE', 'CHATQ_CHATQD', 'CHATQ_ENGINE', 'CHATQ_ENGINE_HOOKS', 'CHATQ_NATIVE_SEAMS') { Remove-Item "env:$n" -EA SilentlyContinue }

function Get-Slug([string]$Path) { $Path.TrimEnd('\', '/') -replace '[^A-Za-z0-9]', '-' }

function ConvertTo-NodeJson($Record, [int]$Depth = 8) {
    # a record as Claude Code writes it: Node's JSON.stringify leaves < > & '
    # alone, where 5.1's ConvertTo-Json writes them as \u escapes
    $u = [string][char]92 + 'u00'
    ($Record | ConvertTo-Json -Compress -Depth $Depth).Replace("${u}3c", '<').Replace("${u}3e", '>').Replace("${u}26", '&').Replace("${u}27", "'")
}

function New-FakeChat {
    # one Claude transcript: a prompt and a reply per entry in $Prompts, the
    # title record, and optionally the synthetic limit record at the end -
    # its uuid -LimitUuid, which names that cut-off (Get-ChatqCutKey)
    param([string]$Proj, [string]$Id, [string]$Title, [double]$HoursAgo, [string[]]$Prompts,
        [string]$Mode = 'auto', [switch]$CutOff, [int64]$ResetsAt, [int]$PadBytes = 0, [switch]$ModeFarBack,
        [switch]$Overloaded, [string]$LimitType = 'five_hour', [string]$HomeDir = $claudeHome, [string]$LimitUuid = [guid]::NewGuid().ToString())
    $dir = Join-Path (Join-Path $HomeDir 'projects') (Get-Slug $Proj)
    $null = New-Item -ItemType Directory -Path $dir -Force
    $path = Join-Path $dir "$Id.jsonl"
    $t = (Get-Date).ToUniversalTime().AddHours(-$HoursAgo)
    $sbuf = [System.Text.StringBuilder]::new()
    $k = 0
    foreach ($p in $Prompts) {
        $k++
        $ts = $t.AddMinutes(-10 + $k).ToString('o')
        $u = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'user'; message = [ordered]@{ role = 'user'; content = $p }
            uuid = [guid]::NewGuid().ToString(); timestamp = $ts; permissionMode = $Mode; cwd = $Proj; sessionId = $Id }
        [void]$sbuf.AppendLine(($u | ConvertTo-Json -Compress -Depth 6))
        $a = [ordered]@{ parentUuid = $null; isSidechain = $false; message = [ordered]@{ model = 'claude-opus-5'; id = 'msg_1'; type = 'message'; role = 'assistant'
                content = @([ordered]@{ type = 'text'; text = "reply $k" }); stop_reason = 'end_turn' }
            type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = $ts; cwd = $Proj; sessionId = $Id }
        [void]$sbuf.AppendLine(($a | ConvertTo-Json -Compress -Depth 8))
    }
    if ($PadBytes) {
        # a long tool result after the last mode record: pushes it far back
        $pad = [ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'tool_result'; content = ('y' * $PadBytes) }) }
            uuid = [guid]::NewGuid().ToString(); timestamp = $t.ToString('o'); sessionId = $Id }
        [void]$sbuf.AppendLine(($pad | ConvertTo-Json -Compress -Depth 8))
    }
    [void]$sbuf.AppendLine(([ordered]@{ type = 'ai-title'; aiTitle = $Title; sessionId = $Id } | ConvertTo-Json -Compress))
    if ($CutOff) {
        $s = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'; uuid = $LimitUuid; timestamp = $t.ToString('o')
            message = [ordered]@{ model = '<synthetic>'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = "You've hit your session limit" }) }
            quotaLimits = [ordered]@{ status = 'rejected'; resetsAt = $ResetsAt; rateLimitType = $LimitType }
            error = 'rate_limit'; isApiErrorMessage = $true; cwd = $Proj; sessionId = $Id }
        [void]$sbuf.AppendLine(($s | ConvertTo-Json -Compress -Depth 8))
    }
    if ($Overloaded) {
        # the 529 turn exactly as Claude Code writes it
        $s = [ordered]@{ parentUuid = $null; isSidechain = $false; type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = $t.ToString('o')
            message = [ordered]@{ model = '<synthetic>'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'API Error: 529 Overloaded. This is a server-side issue, usually temporary - try again in a moment. If it persists, check https://status.claude.com.' }) }
            error = 'server_error'; isApiErrorMessage = $true; apiErrorStatus = 529; cwd = $Proj; sessionId = $Id }
        [void]$sbuf.AppendLine(($s | ConvertTo-Json -Compress -Depth 8))
    }
    [System.IO.File]::WriteAllText($path, $sbuf.ToString(), $utf8)
    (Get-Item -LiteralPath $path).LastWriteTime = $t.ToLocalTime()
    return $path
}

$now = [DateTimeOffset]::UtcNow
$future = $now.AddHours(2).ToUnixTimeSeconds()
$past = $now.AddHours(-3).ToUnixTimeSeconds()
$idFw = '11111111-1111-4111-8111-111111111111'
$idCard = '22222222-2222-4222-8222-222222222222'
$idTong = '33333333-3333-4333-8333-333333333333'
$idOld = '44444444-4444-4444-8444-444444444444'
$idMob = '55555555-5555-4555-8555-555555555555'
$idA = '66666666-6666-4666-8666-666666666666'
$idB = '77777777-7777-4777-8777-777777777777'
$idLong = '88888888-8888-4888-8888-888888888888'
$idFar = '99999999-9999-4999-8999-999999999999'
$tSel = U '\uC120\uD0DD'                 # "selection"
$tTong = U '\uD1B5\uD569'                # "integration"
$titleCard = "$tSel card UI redesign"
$titleTong = "card UI $tTong"
$longTitle = 'Investigate why the log viewer drops lines when the input pipe is saturated by a chatty build'

$pFw = New-FakeChat $projA $idFw 'Parser rewrite and plugin unification' 1 @('unify the parser entry points', 'now the plugins') -CutOff -ResetsAt $future
$pCard = New-FakeChat $projA $idCard $titleCard 2 @('redesign the selection card layout', 'level the card heights') -Mode 'acceptEdits'
$null = New-FakeChat $projA $idTong $titleTong 3 @("$tTong $tTong card merge", "$tTong UI merge the two cards") -CutOff -ResetsAt $past
$null = New-FakeChat $projA $idOld 'Old chat about gitignore rules' 72 @('write gitignore rules')
$null = New-FakeChat $projM $idMob 'Mobile only chat' 1.5 @('mobile layout')
$null = New-FakeChat $projA $idLong $longTitle 30 @('lines drop')
$pFar = New-FakeChat $projA $idFar 'Mode far back' 40 @('long one') -Mode 'plan' -PadBytes 1300000
$idOver = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa'
$pOver = New-FakeChat $projA $idOver 'Overloaded mid task' 0.5 @('refactor the parser') -Overloaded

# a second account whose only limit is one model's weekly one
$claude2 = Join-Path $sb 'claude2'
$null = New-FakeChat $projA 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb' 'Opus only' 1 @('x') -CutOff -ResetsAt $now.AddDays(4).ToUnixTimeSeconds() -LimitType 'seven_day_opus' -HomeDir $claude2
$statusFile = Join-Path $sb 'status.json'
function Set-FakeStatus([string]$State) {
    $j = @{ components = @(@{ name = 'claude.ai'; status = 'operational' }, @{ name = 'Claude Code'; status = $State }) } | ConvertTo-Json -Depth 4
    [System.IO.File]::WriteAllText($statusFile, $j, $utf8)
}

# two chats for the 5 h edge, in a folder of their own
$projE = Join-Path $work 'projE'
$null = New-Item -ItemType Directory -Path $projE -Force
$null = New-FakeChat $projE $idA 'Edge alpha tool' 1 @('alpha')
$null = New-FakeChat $projE $idB 'Edge beta tool' (1 + 4.98) @('beta')

# codex: one rollout with its thread name, sandbox and a full rate window
$cxId = '01900000-0000-7000-8000-000000000001'
$cxDir = Join-Path $codexHome 'sessions\2026\09\20'
$null = New-Item -ItemType Directory -Path $cxDir -Force
$cxPath = Join-Path $cxDir "rollout-2026-09-20T10-00-00-$cxId.jsonl"
$cxLines = @(
    ([ordered]@{ timestamp = $now.AddHours(-1).ToString('o'); type = 'session_meta'; payload = [ordered]@{ session_id = $cxId; id = $cxId; cwd = $projA; originator = 'codex_vscode' } } | ConvertTo-Json -Compress -Depth 6)
    ([ordered]@{ timestamp = $now.AddHours(-1).ToString('o'); type = 'response_item'; payload = [ordered]@{ type = 'message'; role = 'user'; content = @([ordered]@{ type = 'input_text'; text = 'add the codex gitignore' }) } } | ConvertTo-Json -Compress -Depth 6)
    ([ordered]@{ timestamp = $now.AddHours(-1).ToString('o'); type = 'turn_context'; payload = [ordered]@{ cwd = $projA; approval_policy = 'on-request'; sandbox_policy = [ordered]@{ type = 'workspace-write'; network_access = $true }; model = 'gpt-5.6' } } | ConvertTo-Json -Compress -Depth 6)
    ([ordered]@{ timestamp = $now.AddHours(-1).ToString('o'); type = 'event_msg'; payload = [ordered]@{ type = 'token_count'; rate_limits = [ordered]@{ limit_id = 'codex'; primary = [ordered]@{ used_percent = 100.0; window_minutes = 300; resets_at = $future }; secondary = [ordered]@{ used_percent = 12.0; window_minutes = 10080; resets_at = $now.AddDays(3).ToUnixTimeSeconds() } } } } | ConvertTo-Json -Compress -Depth 6)
)
[System.IO.File]::WriteAllText($cxPath, ($cxLines -join "`n") + "`n", $utf8)
# a second thread, named in Hangul: the index is BOM-less UTF-8, which 5.1
# reads in the ANSI code page unless told otherwise
$cx2Id = '01900000-0000-7000-8000-000000000002'
$tHan = -join [char[]](0xD55C, 0xAE00, 0x20, 0xC2A4, 0xB808, 0xB4DC)   # "Hangul thread"
$cx2Lines = @(
    ([ordered]@{ timestamp = $now.AddHours(-2).ToString('o'); type = 'session_meta'; payload = [ordered]@{ session_id = $cx2Id; id = $cx2Id; cwd = $projA; originator = 'codex_vscode' } } | ConvertTo-Json -Compress -Depth 6)
    ([ordered]@{ timestamp = $now.AddHours(-2).ToString('o'); type = 'response_item'; payload = [ordered]@{ type = 'message'; role = 'user'; content = @([ordered]@{ type = 'input_text'; text = 'name me' }) } } | ConvertTo-Json -Compress -Depth 6)
)
[System.IO.File]::WriteAllText((Join-Path $cxDir "rollout-2026-09-20T09-00-00-$cx2Id.jsonl"), ($cx2Lines -join "`n") + "`n", $utf8)
[System.IO.File]::WriteAllText((Join-Path $codexHome 'session_index.jsonl'),
    ((([ordered]@{ id = $cxId; thread_name = 'Codex gitignore thread'; updated_at = $now.ToString('o') } | ConvertTo-Json -Compress),
            ([ordered]@{ id = $cx2Id; thread_name = $tHan; updated_at = $now.ToString('o') } | ConvertTo-Json -Compress)) -join "`n") + "`n", $utf8)

# Copilot: one chat in this project's folder, so a title can name it
$wsDir = Join-Path (Join-Path $codeUser 'workspaceStorage') 'ws1'
$null = New-Item -ItemType Directory -Path (Join-Path $wsDir 'chatSessions') -Force
[System.IO.File]::WriteAllText((Join-Path $wsDir 'workspace.json'), (@{ folder = ([Uri]$projA).AbsoluteUri } | ConvertTo-Json -Compress), $utf8)
$cpId = '15151515-1515-4151-8151-151515151515'
$cpJson = [ordered]@{ version = 3; requests = @([ordered]@{ message = [ordered]@{ text = 'explain the copilot tests' } })
    customTitle = 'Copilot chat about tests'; lastMessageDate = $now.AddHours(-1).ToUnixTimeMilliseconds() } | ConvertTo-Json -Compress -Depth 6
[System.IO.File]::WriteAllText((Join-Path (Join-Path $wsDir 'chatSessions') "$cpId.json"), $cpJson, $utf8)

# Gemini CLI: tmp/<project>/chats/session-<stamp>-<id8>.jsonl, as the CLI
# appends it - a metadata line, a line a message, {"$set":...} lines for
# what changes. Eight days old, so no digest window or age check meets them.
$gmAt = $now.AddDays(-8)
function Get-GmStamp([double]$MinutesIn) { $gmAt.AddMinutes($MinutesIn).ToString('yyyy-MM-ddTHH:mm:ss.fffZ') }
function Get-GmJson($Record) { $Record | ConvertTo-Json -Compress -Depth 8 }
function Get-GmMeta([string]$Id) {
    Get-GmJson ([ordered]@{ sessionId = $Id; projectHash = ('ab' * 32); startTime = (Get-GmStamp 0); lastUpdated = (Get-GmStamp 0); kind = 'main' })
}
function Get-GmMsg([string]$MsgId, [double]$Min, [string]$Type, $Content, $More = @{}) {
    $m = [ordered]@{ id = $MsgId; timestamp = (Get-GmStamp $Min); type = $Type; content = $Content }
    foreach ($k in $More.Keys) { $m[$k] = $More[$k] }
    Get-GmJson $m
}
function Get-GmSet($Set) { Get-GmJson ([ordered]@{ '$set' = $Set }) }
function New-FakeGemini {
    # one session file; -Name is the file name when it is not the usual one.
    # Shaped from the record types in Gemini CLI's source, no real chat copied
    param([string]$Dir, [string[]]$Lines, [string]$Name, [double]$AgeMinutes = 0)
    $null = New-Item -ItemType Directory -Path $Dir -Force
    $path = Join-Path $Dir $Name
    [System.IO.File]::WriteAllText($path, ($Lines -join "`n") + "`n", $utf8)
    (Get-Item -LiteralPath $path).LastWriteTime = $gmAt.AddMinutes($AgeMinutes).ToLocalTime().DateTime
    return $path
}
$gmA = 'a1b2c3d4-e5f6-4789-8abc-ef1234567890'
$gmB = 'b2c3d4e5-f6a7-4890-8bcd-f01234567891'
$gmC = 'c3d4e5f6-a7b8-4901-8cde-012345678912'
$gmG = 'a7b8c9d0-e1f2-4a34-8def-123456789013'
$gmH = 'b8c9d0e1-f2a3-4b45-8ef0-234567890124'
$gmDoom = 'd0e1f2a3-b4c5-4d6e-8f70-a1b2c3d4e5f6'
$gmHash = 'f' * 64
# the CLI keeps each folder as projects.json says; on Windows it lowercases the path
$null = New-Item -ItemType Directory -Force -Path $gmRoot
[System.IO.File]::WriteAllText((Join-Path $gmRoot 'projects.json'), (Get-GmJson ([ordered]@{ projects = [ordered]@{
                ($projA.ToLowerInvariant()) = 'proja'; ($projM.ToLowerInvariant()) = 'proja-mobile' } })), $utf8)
$gmChats = Join-Path $gmRoot 'tmp\proja\chats'
# (a) parts for content, a gemini line with tool calls - one with an args key
# named summary - two $set summaries, the last one the title, a later prompt
# with displayContent, and a $set after it that carries no summary
$gmPathA = New-FakeGemini $gmChats @(
    (Get-GmMeta $gmA)
    (Get-GmMsg 'm1' 1 'user' @([ordered]@{ text = 'gemini fixture alpha prompt' }))
    (Get-GmSet ([ordered]@{ lastUpdated = (Get-GmStamp 1); summary = 'Gemini alpha first summary' }))
    (Get-GmMsg 'm2' 2 'gemini' 'Done.' @{ model = 'gemini-3-pro'; tokens = [ordered]@{ input = 12; output = 3; total = 15 }
            toolCalls = @([ordered]@{ id = 't1'; name = 'run_shell_command'; args = [ordered]@{ command = 'ls'; summary = 'NOT THE TITLE' }; status = 'success'; timestamp = (Get-GmStamp 2) }) })
    (Get-GmSet ([ordered]@{ lastUpdated = (Get-GmStamp 2); summary = 'Gemini alpha summary' }))
    (Get-GmMsg 'm3' 5 'user' 'RAW expanded text of the later prompt' @{ displayContent = 'gemini later prompt shown' })
    (Get-GmSet ([ordered]@{ lastUpdated = (Get-GmStamp 5) }))
) 'session-2026-12-06T09-00-a1b2c3d4.jsonl' 5
$gmWhenA = $gmAt.AddMinutes(5)
# (b) a string for content and no summary: the first message is the title
$gmPathB = New-FakeGemini $gmChats @(
    (Get-GmMeta $gmB)
    (Get-GmMsg 'm1' 1 'user' 'plain gemini question')
    (Get-GmMsg 'm2' 2 'gemini' 'an answer')
) 'session-2026-12-06T08-00-b2c3d4e5.jsonl' 20   # not the last message's minute: the file's time is not the chat's
# (c) a folder named by a hash, which nothing maps to a path
$gmPathC = New-FakeGemini (Join-Path $gmRoot "tmp\$gmHash\chats") @(
    (Get-GmMeta $gmC)
    (Get-GmMsg 'm1' 1 'user' 'gemini hash folder question')
) 'session-2026-12-06T07-00-c3d4e5f6.jsonl' 1
# (d) a subagent's file, in a folder named by its parent's id
$null = New-FakeGemini (Join-Path $gmChats $gmA) @(
    (Get-GmMeta 'd4e5f6a7-b8c9-4a01-8bcd-345678901235')
    (Get-GmMsg 'm1' 1 'user' 'gemini subagent never listed')
) 'session-2026-12-06T09-30-d4e5f6a7.jsonl' 1
# (e) an interrupted write, an unreadable file, the format before v0.39
foreach ($n in 'session-2026-12-06T06-00-e5f6a7b8.jsonl.tmp-123', 'session-2026-12-06T06-00-e5f6a7b8.jsonl.unreadable-20261206', 'session-2026-12-06T06-00-e5f6a7b8.json') {
    $null = New-FakeGemini $gmChats @((Get-GmMeta 'e5f6a7b8-c9d0-4b12-8cde-456789012346'), (Get-GmMsg 'm1' 1 'user' 'gemini leftover never listed')) $n 1
}
# (f) the Antigravity install that shares the folder: files, none of them Gemini CLI's
$null = New-FakeGemini (Join-Path $gmRoot 'antigravity\conversations') @((Get-GmMeta 'f6a7b8c9-d0e1-4c23-8def-567890123457'), (Get-GmMsg 'm1' 1 'user' 'gemini antigravity never listed')) 'session-2026-12-06T05-00-f6a7b8c9.jsonl' 1
# (g) a project whose slug begins with another's
$null = New-FakeGemini (Join-Path $gmRoot 'tmp\proja-mobile\chats') @(
    (Get-GmMeta $gmG)
    (Get-GmMsg 'm1' 1 'user' 'gemini mobile project question')
) 'session-2026-12-06T04-00-a7b8c9d0.jsonl' 1
# (h) a Hangul prompt, as UTF-8 on disk
$gmPathH = New-FakeGemini $gmChats @(
    (Get-GmMeta $gmH)
    (Get-GmMsg 'm1' 1 'user' "gemini $tHan")
) 'session-2026-12-06T03-00-b8c9d0e1.jsonl' 1
# a file that lost its first line (the CLI appended to one that was deleted)
$gmPathNoMeta = New-FakeGemini $gmChats @(
    (Get-GmMsg 'm1' 1 'user' 'gemini file with no metadata line')
) 'session-2026-12-06T02-00-c9d0e1f2.jsonl' 20
# one to delete by its full id
$gmPathDoom = New-FakeGemini $gmChats @(
    (Get-GmMeta $gmDoom)
    (Get-GmMsg 'm1' 1 'user' 'gemini doomed question')
) 'session-2026-12-06T01-00-d0e1f2a3.jsonl' 1
# what stays when it goes: the project's own files
$gmLogs = Join-Path (Split-Path $gmChats -Parent) 'logs.json'
[System.IO.File]::WriteAllText($gmLogs, '[]', $utf8)

# Antigravity's CLI (agy): antigravity-cli/brain/<uuid>/.system_generated/logs/
# transcript.jsonl, a step a line, and conversation_summaries.db beside them -
# SQLite in WAL mode, built here through the same winsqlite3.dll that chatq reads
# it with. Eight days old, like the Gemini fixtures.
$agRoot = Join-Path $gmRoot 'antigravity-cli'
function Get-AgStamp([double]$Min) { $gmAt.AddMinutes($Min).UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'") }
function Get-AgStep([int]$Index, [string]$Type, [string]$Content, [double]$Min, [string]$Source = 'MODEL') {
    ConvertTo-NodeJson ([ordered]@{ step_index = $Index; source = $Source; type = $Type; status = 'DONE'; created_at = (Get-AgStamp $Min)
            model = 'gemini-4-hydrogen-low'; some_future_field = [ordered]@{ a = 1 }; content = $Content })
}
function Get-AgUser([int]$Index, [string]$Prompt, [double]$Min) {
    Get-AgStep $Index 'USER_INPUT' "<USER_REQUEST>`n$Prompt`n</USER_REQUEST>`n<ADDITIONAL_METADATA>`nThe current local time is: 2026-12-06T18:00:00+09:00.`n</ADDITIONAL_METADATA>" $Min 'USER_EXPLICIT'
}
function New-FakeAgy {
    # one chat's transcript, under -Root (the CLI's home unless a test names another).
    # Shaped from a real chat's transcript.jsonl, no chat copied
    param([string]$Id, [string[]]$Lines, [double]$AgeMinutes = 0, [string]$Root = $agRoot, [switch]$Full)
    $dir = Join-Path $Root "brain\$Id\.system_generated\logs"
    $null = New-Item -ItemType Directory -Path $dir -Force
    $path = Join-Path $dir 'transcript.jsonl'
    [System.IO.File]::WriteAllText($path, ($Lines -join "`n") + "`n", $utf8)
    (Get-Item -LiteralPath $path).LastWriteTime = $gmAt.AddMinutes($AgeMinutes).ToLocalTime().DateTime
    if ($Full) { [System.IO.File]::WriteAllText((Join-Path $dir 'transcript_full.jsonl'), ($Lines -join "`n") + "`n", $utf8) }
    return $path
}
$agA = '1a2b3c4d-1111-4a11-8a11-aaaaaaaaaa01'
$agB = '2b3c4d5e-2222-4b22-8b22-bbbbbbbbbb02'
$agC = '3c4d5e6f-3333-4c33-8c33-cccccccccc03'
$agK = '4d5e6f70-4444-4d44-8d44-dddddddddd04'
$agHub = '5e6f7081-5555-4e55-8e55-eeeeeeeeee05'
# (a) a --mode plan chat: "/plan " in front of both prompts; steps in completion
# order, so a step_index goes backwards; a step type and a field nothing knows;
# its summaries row has no title and no folder
$agPathA = New-FakeAgy $agA @(
    (Get-AgUser 0 '/plan agy alpha first prompt' 0)
    (Get-AgStep 1 'PLANNER_RESPONSE' 'agy alpha first reply' 1)
    (Get-AgStep 4 'SOME_NEW_STEP_TYPE' 'agy never a prompt' 2)
    (Get-AgUser 3 '/plan agy alpha later prompt' 3)
    (Get-AgStep 2 'SYSTEM_MESSAGE' 'agy never listed system message' 4 'SYSTEM')
    (Get-AgStep 5 'PLANNER_RESPONSE' 'agy alpha last reply' 5)
) 6 -Full
# (b) its folder is in the summaries row, which sits in the -wal; the db names
# the title too
$agPathB = New-FakeAgy $agB @(
    (Get-AgUser 0 'agy beta prompt' 0)
    (Get-AgStep 1 'PLANNER_RESPONSE' 'agy beta reply' 1)
) 3
# (c) no summaries row: the folder is the one last_conversations.json names; Hangul
$agPathC = New-FakeAgy $agC @((Get-AgUser 0 "agy $tHan" 0)) 2
# (d) killed in the db: its transcript is still there, and is not listed
$agPathK = New-FakeAgy $agK @((Get-AgUser 0 'agy killed never listed' 0)) 1
# (e) the VS Code sidebar's store (antigravity/, beside antigravity-cli/): a chat of
# its own, read like the CLI's - its title is in the sidebar's own summaries db
# (built below), and its conversations/<id>.db is the chat agy would run
$agSide = Join-Path $gmRoot 'antigravity'
$agPathHub = New-FakeAgy $agHub @(
    (Get-AgUser 0 'agy hub first prompt' 0)
    (Get-AgStep 1 'PLANNER_RESPONSE' 'agy hub reply needle-hubdeep' 1)
) 4 -Root $agSide
$null = New-Item -ItemType Directory -Path (Join-Path $agSide 'conversations') -Force
[System.IO.File]::WriteAllText((Join-Path $agSide "conversations\$agHub.db"), 'the sidebar chat', $utf8)
# negatives: conversations/<id>.db, implicit/x.pb and a brain folder that is no GUID
$null = New-Item -ItemType Directory -Path (Join-Path $agRoot 'conversations'), (Join-Path $agRoot 'implicit') -Force
[System.IO.File]::WriteAllText((Join-Path $agRoot "conversations\$agA.db"), 'not a transcript', $utf8)
[System.IO.File]::WriteAllText((Join-Path $agRoot 'implicit\x.pb'), 'agy never listed', $utf8)
$null = New-FakeAgy 'not-a-guid' @((Get-AgUser 0 'agy no-guid never listed' 0)) 1

Add-Type -Language CSharp -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class ChatTestSqlite
{
    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_open_v2(byte[] file, out IntPtr db, int flags, IntPtr vfs);
    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_exec(IntPtr db, byte[] sql, IntPtr cb, IntPtr arg, IntPtr err);
    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl)] static extern int sqlite3_close(IntPtr db);
    static byte[] Z(string s) { return Encoding.UTF8.GetBytes(s + "\0"); }
    public static IntPtr Open(string path)
    {
        IntPtr db;
        int rc = sqlite3_open_v2(Z(path), out db, 6, IntPtr.Zero);   // read-write, create
        if (rc != 0) throw new InvalidOperationException("sqlite open " + rc);
        return db;
    }
    public static void Exec(IntPtr db, string sql)
    {
        int rc = sqlite3_exec(db, Z(sql), IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
        if (rc != 0) throw new InvalidOperationException("sqlite exec " + rc + ": " + sql);
    }
    public static void Close(IntPtr db) { sqlite3_close(db); }
}
'@
function Get-AgRowSql([string]$Id, [string]$Title, [string]$Preview, [double]$Min, [string[]]$Folders, [int]$Killed = 0, [string]$AppDir = 'antigravity-cli') {
    $q = { param($t) "'" + ([string]$t).Replace("'", "''") + "'" }
    $uris = '[' + ((@($Folders) | ForEach-Object { '"' + ([Uri]$_).AbsoluteUri + '"' }) -join ',') + ']'
    $at = $gmAt.AddMinutes($Min).UtcDateTime.ToString('yyyy-MM-dd HH:mm:ss.fffffff') + '+00:00'
    "INSERT INTO conversation_summaries (conversation_id, title, preview, step_count, last_modified_time, workspace_uris, status, killed, app_data_dir, last_user_input_time) VALUES ($(& $q $Id), $(& $q $Title), $(& $q $Preview), 4, $(& $q $at), $(& $q $uris), 'CASCADE_RUN_STATUS_IDLE', $Killed, $(& $q $AppDir), $(& $q $at));"
}
# the db with two rows checkpointed, then a third only in the -wal, copied out
# while its connection is still open - the state agy leaves while it runs
$agScratch = Join-Path $sb 'agy-build'
$null = New-Item -ItemType Directory -Path $agScratch -Force
$agDbPath = Join-Path $agScratch 'conversation_summaries.db'
$agH = [ChatTestSqlite]::Open($agDbPath)
[ChatTestSqlite]::Exec($agH, 'PRAGMA journal_mode=WAL;')
[ChatTestSqlite]::Exec($agH, 'CREATE TABLE `conversation_summaries` (`conversation_id` text,`title` text NOT NULL DEFAULT "",`preview` text NOT NULL DEFAULT "",`step_count` integer NOT NULL DEFAULT 0,`last_modified_time` datetime NOT NULL,`workspace_uris` text NOT NULL,`status` text NOT NULL DEFAULT "",`killed` numeric NOT NULL DEFAULT false,`last_user_input_time` datetime NOT NULL,`app_data_dir` text NOT NULL DEFAULT "",PRIMARY KEY (`conversation_id`));')
[ChatTestSqlite]::Exec($agH, (Get-AgRowSql $agA '' '/plan agy alpha first prompt' 7 @()))
[ChatTestSqlite]::Exec($agH, (Get-AgRowSql $agK 'agy killed chat' 'agy killed never listed' 8 @($projA) -Killed 1))
[ChatTestSqlite]::Close($agH)
$agH = [ChatTestSqlite]::Open($agDbPath)
[ChatTestSqlite]::Exec($agH, (Get-AgRowSql $agB 'Agy beta title' 'agy beta prompt' 9 @($projA, $projM)))
foreach ($n in 'conversation_summaries.db', 'conversation_summaries.db-wal') { Copy-Item -LiteralPath (Join-Path $agScratch $n) -Destination (Join-Path $agRoot $n) -Force }
[ChatTestSqlite]::Close($agH)
Remove-Item -LiteralPath $agScratch -Recurse -Force
# the sidebar's own summaries db: its chat, titled, with no folder
$agSideSch = Join-Path $sb 'agy-side-build'
$null = New-Item -ItemType Directory -Path $agSideSch -Force
$agH = [ChatTestSqlite]::Open((Join-Path $agSideSch 'conversation_summaries.db'))
[ChatTestSqlite]::Exec($agH, 'CREATE TABLE `conversation_summaries` (`conversation_id` text,`title` text NOT NULL DEFAULT "",`preview` text NOT NULL DEFAULT "",`step_count` integer NOT NULL DEFAULT 0,`last_modified_time` datetime NOT NULL,`workspace_uris` text NOT NULL,`status` text NOT NULL DEFAULT "",`killed` numeric NOT NULL DEFAULT false,`last_user_input_time` datetime NOT NULL,`app_data_dir` text NOT NULL DEFAULT "",PRIMARY KEY (`conversation_id`));')
[ChatTestSqlite]::Exec($agH, (Get-AgRowSql $agHub 'Agy hub chat' 'agy hub first prompt' 10 @() -AppDir 'antigravity'))
[ChatTestSqlite]::Close($agH)
Copy-Item -LiteralPath (Join-Path $agSideSch 'conversation_summaries.db') -Destination (Join-Path $agSide 'conversation_summaries.db') -Force
Remove-Item -LiteralPath $agSideSch -Recurse -Force
# cache/last_conversations.json: folder -> the last chat there. The db's folder wins over it.
$null = New-Item -ItemType Directory -Path (Join-Path $agRoot 'cache') -Force
[System.IO.File]::WriteAllText((Join-Path $agRoot 'cache\last_conversations.json'), ([ordered]@{ $projM = $agC; $work = $agB } | ConvertTo-Json -Compress), $utf8)

# find-and-delete: chats that get deleted, one with every leftover a Claude
# chat keeps beside its transcript
$idDoom1 = 'cccccccc-cccc-4ccc-8ccc-cccccccccccc'
$idDoom2 = 'dddddddd-dddd-4ddd-8ddd-dddddddddddd'
$pDoom1 = New-FakeChat $projA $idDoom1 'Doomed chat one' 2 @('delete me later', 'unique prompt phrase zebra')
$pDoom2 = New-FakeChat $projA $idDoom2 'Doomed chat two' 2 @('delete me too')
$side = Join-Path (Split-Path $pDoom1 -Parent) $idDoom1
$null = New-Item -ItemType Directory -Path (Join-Path $side 'subagents') -Force
[System.IO.File]::WriteAllText((Join-Path $side 'subagents\agent-1.jsonl'), '{}', $utf8)
foreach ($d in 'file-history', 'session-env') {
    $dd = Join-Path (Join-Path $claudeHome $d) $idDoom1
    $null = New-Item -ItemType Directory -Path $dd -Force
    [System.IO.File]::WriteAllText((Join-Path $dd 'x'), 'x', $utf8)
}
# the rest of claude-chats-delete's inventory, each named or found by the id
$left = @{
    Debug = Join-Path $claudeHome "debug\$idDoom1.txt"
    Tasks = Join-Path $claudeHome "tasks\$idDoom1\t.json"
    Sec = Join-Path $claudeHome "security\security_warnings_state_$idDoom1.json"
    SecLock = Join-Path $claudeHome "security\security_warnings_state_$idDoom1.lock"
    Tele = Join-Path $claudeHome "telemetry\evt-$idDoom1-1.json"
    Todo = Join-Path $claudeHome "todos\$idDoom1-agent-1.json"
    Job = Join-Path $claudeHome 'jobs\cccccccc\state.json'
    Plan = Join-Path $claudeHome 'plans\doom-slug.md'
    PlanAgent = Join-Path $claudeHome 'plans\doom-slug-agent-a1.md'
    Shared = Join-Path $claudeHome 'plans\shared-slug.md'
}
foreach ($p in $left.Values) {
    $null = New-Item -ItemType Directory -Path (Split-Path $p -Parent) -Force
    [System.IO.File]::WriteAllText($p, 'x', $utf8)
}
[System.IO.File]::WriteAllText($left.Job, ('{"sessionId":"' + $idDoom1 + '"}'), $utf8)
function Add-Slug([string]$Path, [string]$Slug) {
    [System.IO.File]::AppendAllText($Path, ('{"type":"system","subtype":"x","slug":"' + $Slug + '","sessionId":"s"}' + "`n"), $utf8)
}
Add-Slug $pDoom1 'doom-slug'
Add-Slug $pDoom2 'shared-slug'
# more prompts than the index previews, one of them only -Deep can see - and
# it shares doomed chat two's plan slug, so that plan must stay
$idDeep = 'eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee'
$pDeep = New-FakeChat $projA $idDeep 'Many prompts chat' 3 @('p1', 'p2', 'p3', 'p4', 'needle-deep-xyz', 'p6', 'p7', 'p8')
Add-Slug $pDeep 'shared-slug'
# one to hold open while deleting, one to archive and bring back
$idLock = '16161616-1616-4161-8161-161616161616'
$pLock = New-FakeChat $projA $idLock 'Locked open chat' 8 @('hold me')
$lockHist = Join-Path $claudeHome "file-history\$idLock"
$null = New-Item -ItemType Directory -Path $lockHist -Force
[System.IO.File]::WriteAllText((Join-Path $lockHist 'x'), 'x', $utf8)
$idArch = '17171717-1717-4171-8171-171717171717'
$pArch = New-FakeChat $projA $idArch 'Archive me please' 9 @('archive this one')
$archHist = Join-Path $claudeHome "file-history\$idArch"
$null = New-Item -ItemType Directory -Path $archHist -Force
[System.IO.File]::WriteAllText((Join-Path $archHist 'x'), 'x', $utf8)
$idQuote = 'ffffffff-ffff-4fff-8fff-ffffffffffff'
$null = New-FakeChat $projA $idQuote 'Say "hi" to it' 4 @('greet')
$idDead = '12121212-1212-4121-8121-121212121212'
$null = New-FakeChat $projA $idDead 'Deadline notes' 5 @('dates')
$idSmart = '13131313-1313-4131-8131-131313131313'
$tSmart = "Don$([char]0x2019)t break it"
$null = New-FakeChat $projA $idSmart $tSmart 6 @('careful')
# a subagent transcript: flagged on its first line, hidden from search and Tab
$idHid = '14141414-1414-4141-8141-141414141414'
$hidLines = @(
    ([ordered]@{ type = 'user'; isSidechain = $true; message = [ordered]@{ role = 'user'; content = 'sub task' }; uuid = [guid]::NewGuid().ToString()
            timestamp = $now.AddHours(-1).ToString('o'); cwd = $projA; sessionId = $idHid } | ConvertTo-Json -Compress -Depth 5)
    ([ordered]@{ type = 'ai-title'; aiTitle = 'Hidden subagent work'; sessionId = $idHid } | ConvertTo-Json -Compress)
)
[System.IO.File]::WriteAllText((Join-Path (Join-Path (Join-Path $claudeHome 'projects') (Get-Slug $projA)) "$idHid.jsonl"), ($hidLines -join "`n") + "`n", $utf8)

# --- load --------------------------------------------------------------------
. (Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')
Set-Location -LiteralPath $projA
# nothing real leaves the sandbox: no desktop toast, no idle clock (as if
# nobody were at the PC), no push service, no ghost-watch events
$script:Toasts = [System.Collections.Generic.List[string]]::new()
$script:ChatqToastSeam = { param($t, $x) $script:Toasts.Add("$t|$x") }
# no alert footer: it reads this PC's real usage and chats (Get-ChatqAlertFooter)
$script:ChatqFooterSeam = { $null }
$script:ChatqIdleSeam = 99999
$script:Ntfys = [System.Collections.Generic.List[object]]::new()
$script:ChatqNtfySeam = { param($server, $body, $headers) $script:Ntfys.Add([pscustomobject]@{ Server = $server; Body = $body; Headers = $headers }) }
# nor to the phone's down topic (src/phone-down.ps1): the whole answer an
# alert sends ahead of its push lands here, from the first section on
$script:Downs = [System.Collections.Generic.List[object]]::new()
$script:ChatqDownSeam = { param($m, $u, $h, $b) $script:Downs.Add([pscustomobject]@{ Method = $m; Url = $u; Headers = $h; Body = $b }); $null }
$script:ChatNoGhostWatch = $true
# and no real background watcher: one would outlive the sandbox it runs in
$script:ChatqSpawn = { $true }
# Nothing a test does ever ends a process, starts code, reads a real
# window's title or starts the overlay's child: every chat process's parent
# is a VS Code window's, ending one only says it is gone, code always works.
# Sections that need otherwise set their own and put these back.
$script:ChatStopSeam = { param($e) 'gone' }
$script:ChatParentSeam = { param($e) @{ Pid = 4242; Name = 'Code'; StartTime = [datetime]::MinValue } }
$script:ChatCodeSeam = { param($f) [pscustomobject]@{ Ok = $true; Code = 'ok'; Why = $null; Slow = $false } }
$script:ChatWindowTitlesSeam = { @() }
$script:ChatCodeExesSeam = { @() }
$script:ChatCodeProfilesSeam = { @() }
$script:ChatShowSpawnSeam = { param($c) $null }
# nor which window is in front: none, so a chat that finishes is marked unread
$script:ChatForegroundSeam = { 0 }
# nor does any overlay pass start codex app-server for Codex's usage
# (Start-ChatqCodexUsageFetch): CHATQ_CODEX is the fake, and a pass would
# leave one behind per collector. Answered as a codex that is not there -
# quiet, the rollout's figure kept; 'codex usage live' sets its own.
$script:ChatOverlayCodexUsageSeam = { param($h) @{ Ok = $false; Why = 'no app-server in the tests'; Quiet = $true } }
# nor starts agy for its usage (Start-ChatqAgyUsageFetch): CHATQ_ANTIGRAVITY
# is the fake agent too. Answered as an agy that is not there - quiet;
# 'antigravity usage' sets its own.
$script:ChatOverlayAgyUsageSeam = { @{ Ok = $false; Status = 0; Why = 'no agy in the tests'; Quiet = $true } }
# and no run waits out a window showing its chat: tests run one job after
# another into the same chat. 'show fresh' checks the wait itself.
$script:ChatShowHoldSeconds = 0
# nor asks a window to hand its tab over, and waits seconds for an answer
# no extension here gives: every chat's parent is a window (above), so every
# run into a live chat would. The 'handover' section turns it on.
$script:ChatHandoverOff = $true
# nor is VS Code's real log read for why a window went (Get-ChatHostEndCause),
# nor Windows' real memory looked at (Get-ChatMemoryCommit, Get-ChatMemoryTop,
# Get-ChatMemorySums): no log, plenty free, and no program growing.
# 'host-work' sets its own.
$script:ChatHostLogRootsSeam = { @() }
$script:ChatMemorySeam = { @{ Limit = 32GB; Free = 16GB } }
$script:ChatMemoryTopSeam = { @() }
$script:ChatMemorySumsSeam = { @{} }
$script:SeamsAtStart = @{ Stop = $script:ChatStopSeam; Parent = $script:ChatParentSeam; Code = $script:ChatCodeSeam; Titles = $script:ChatWindowTitlesSeam }

# The sidebar's hub, as far as the overlay's steps call it (docs/provider-core-spec.md 4.4): a
# loopback listener in a runspace that answers GetCascadeTrajectory,
# SendUserCascadeMessage, CancelCascadeInvocation and DeleteCascadeTrajectory for the chats of
# -Chats (id -> @{ BusyFirst; RunPolls; ShortError; NoStart; FailDelete }),
# writes <home>\daemon\hub_<port>.json for this process, beside stale ones, and
# records each request as {method, body, tokenOk} in .Seen - never the header.
# The token is a made-up one. Any other method is a 404, recorded.
$script:FakeHubToken = 'fake-csrf-0000'
function Start-FakeAgyHub {
    param([string]$AgyHome, [hashtable]$Chats = @{}, [switch]$NoFile)
    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    $port = $listener.LocalEndpoint.Port
    $daemon = Join-Path $AgyHome 'daemon'
    $null = New-Item -ItemType Directory -Path $daemon -Force
    # stale files: a dead pid, this pid with a write time from 2000, a type that is no hub
    $stale = @(
        @{ n = 'hub_1.json'; pid = 2147483000; type = 'hub'; at = $null }
        @{ n = 'hub_2.json'; pid = $PID; type = 'hub'; at = [datetime]'2000-01-01' }
        @{ n = 'hub_3.json'; pid = $PID; type = 'agent'; at = $null }
    )
    foreach ($s in $stale) {
        $p = Join-Path $daemon $s.n
        $j = [ordered]@{ pid = $s.pid; httpPort = 1; csrfToken = 'stale-csrf'; subclientType = $s.type } | ConvertTo-Json -Compress
        [IO.File]::WriteAllText($p, $j, $utf8)
        if ($s.at) { (Get-Item -LiteralPath $p).LastWriteTime = $s.at }
    }
    $file = Join-Path $daemon "hub_$port.json"
    if (-not $NoFile) {
        [IO.File]::WriteAllText($file, ([ordered]@{ pid = $PID; httpPort = $port; csrfToken = $script:FakeHubToken; subclientType = 'hub' } | ConvertTo-Json -Compress), $utf8)
    }
    $seen = [System.Collections.ArrayList]::Synchronized([System.Collections.ArrayList]::new())
    $state = [hashtable]::Synchronized(@{})
    foreach ($id in $Chats.Keys) {
        $c = $Chats[$id]
        $state[$id] = [hashtable]::Synchronized(@{
                Steps = [System.Collections.ArrayList]::new(); Pending = $null
                BusyFirst = [int]$c.BusyFirst; RunPolls = [int]$(if ($c.ContainsKey('RunPolls')) { $c.RunPolls } else { 1 })
                ShortError = [string]$c.ShortError; NoStart = [bool]$c.NoStart; FailDelete = [bool]$c.FailDelete
            })
    }
    $rs = [powershell]::Create()
    $null = $rs.AddScript({
            param($L, $Home2, $Seen, $State, [string]$Token)
            $u8 = [Text.UTF8Encoding]::new($false)
            $stamp = { (Get-Date).ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'") }
            # a transcript line in agy's shape, appended to the chat's brain folder
            $note = {
                param($Id, [string]$Type, [string]$Content)
                $dir = Join-Path $Home2 "brain\$Id\.system_generated\logs"
                $null = New-Item -ItemType Directory -Path $dir -Force
                $p = Join-Path $dir 'transcript.jsonl'
                $n = if (Test-Path -LiteralPath $p) { @([IO.File]::ReadAllLines($p, $u8)).Count } else { 0 }
                $l = [ordered]@{ step_index = $n; source = 'MODEL'; type = $Type; status = 'DONE'; created_at = (& $stamp); model = 'fake-hub-model'; content = $Content } | ConvertTo-Json -Compress
                [IO.File]::AppendAllText($p, $l + "`n", $u8)
            }
            while ($true) {
                try { $c = $L.AcceptTcpClient() } catch { return }
                try {
                    $s = $c.GetStream()
                    $head = [System.Text.StringBuilder]::new()
                    while (-not $head.ToString().EndsWith("`r`n`r`n")) { $x = $s.ReadByte(); if ($x -lt 0) { break }; $null = $head.Append([char]$x) }
                    $h = $head.ToString()
                    $len = if ($h -match '(?im)^content-length:\s*(\d+)') { [int]$Matches[1] } else { 0 }
                    $buf = [byte[]]::new($len); $got = 0
                    while ($got -lt $len) { $r = $s.Read($buf, $got, $len - $got); if ($r -le 0) { break }; $got += $r }
                    $body = $u8.GetString($buf, 0, $got)
                    $method = if ($h -match '(?m)^POST\s+\S*/(\w+)\s') { $Matches[1] } else { '' }
                    $tokenOk = [bool]($h -match "(?im)^x-codeium-csrf-token:\s*$([regex]::Escape($Token))\s*$") -and [bool]($h -match '(?im)^connect-protocol-version:\s*1\s*$')
                    $null = $Seen.Add([pscustomobject]@{ method = $method; body = $body; tokenOk = $tokenOk })
                    $code = 200; $out = '{}'
                    $j = try { $body | ConvertFrom-Json } catch { $null }
                    $id = if ($j -and $j.PSObject.Properties['cascadeId']) { [string]$j.cascadeId } else { '' }
                    $chat = $State[$id]
                    if (-not $tokenOk) { $code = 401 }
                    elseif ($method -eq 'GetCascadeTrajectory' -and $chat) {
                        $status = 'CASCADE_RUN_STATUS_IDLE'
                        if ($chat.BusyFirst -gt 0) { $chat.BusyFirst--; $status = 'CASCADE_RUN_STATUS_RUNNING' }
                        elseif ($chat.Pending) {
                            if ($chat.Pending.Left -gt 0) { $chat.Pending.Left--; $status = 'CASCADE_RUN_STATUS_RUNNING' }
                            elseif ($chat.ShortError) {
                                $null = $chat.Steps.Add(@{ type = 'CORTEX_STEP_TYPE_ERROR_MESSAGE'; status = 'CORTEX_STEP_STATUS_DONE'; errorMessage = @{ error = @{ shortError = $chat.ShortError } } })
                                $chat.Pending = $null
                            }
                            else {
                                $reply = "fake reply: $($chat.Pending.Text)"
                                $null = $chat.Steps.Add(@{ type = 'CORTEX_STEP_TYPE_PLANNER_RESPONSE'; status = 'CORTEX_STEP_STATUS_DONE'; plannerResponse = @{ response = $reply } })
                                & $note $id 'PLANNER_RESPONSE' $reply
                                $chat.Pending = $null
                            }
                        }
                        $out = @{ status = $status; numTotalSteps = $chat.Steps.Count; trajectory = @{ steps = @($chat.Steps) } } | ConvertTo-Json -Depth 10 -Compress
                    }
                    elseif ($method -eq 'SendUserCascadeMessage' -and $chat) {
                        $text = [string]$j.items[0].text
                        if (-not $chat.NoStart) {
                            $null = $chat.Steps.Add(@{ type = 'CORTEX_STEP_TYPE_USER_INPUT'; status = 'CORTEX_STEP_STATUS_DONE' })
                            & $note $id 'USER_INPUT' "<USER_REQUEST>`n$text`n</USER_REQUEST>`n<ADDITIONAL_METADATA>`nThe current local time is: 2026-12-06T18:00:00+09:00.`n</ADDITIONAL_METADATA>"
                            $chat.Pending = @{ Left = $chat.RunPolls; Text = $text }
                        }
                    }
                    elseif ($method -eq 'CancelCascadeInvocation' -and $chat) {
                        # the running turn ends: its planner step is CANCELED, the chat IDLE
                        if ($chat.Pending) {
                            $null = $chat.Steps.Add(@{ type = 'CORTEX_STEP_TYPE_PLANNER_RESPONSE'; status = 'CORTEX_STEP_STATUS_CANCELED' })
                            $chat.Pending = $null
                        }
                    }
                    elseif ($method -eq 'DeleteCascadeTrajectory' -and $chat) {
                        if ($chat.FailDelete) { $code = 500 }
                        else {
                            Remove-Item -LiteralPath (Join-Path $Home2 "conversations\$id.db") -Force -EA SilentlyContinue
                            Remove-Item -LiteralPath (Join-Path $Home2 "brain\$id") -Recurse -Force -EA SilentlyContinue
                            Remove-Item -LiteralPath (Join-Path $Home2 "presence\$id.lock") -Force -EA SilentlyContinue
                            $State.Remove($id)
                        }
                    }
                    else { $code = 404 }
                    $b = $u8.GetBytes($out)
                    $hd = $u8.GetBytes("HTTP/1.1 $code X`r`nContent-Type: application/json`r`nContent-Length: $($b.Length)`r`nConnection: close`r`n`r`n")
                    $s.Write($hd, 0, $hd.Length); $s.Write($b, 0, $b.Length); $s.Flush()
                }
                catch { }
                finally { $c.Close() }
            }
        }).AddArgument($listener).AddArgument($AgyHome).AddArgument($seen).AddArgument($state).AddArgument($script:FakeHubToken)
    $null = $rs.BeginInvoke()
    [pscustomobject]@{ Port = $port; Home = $AgyHome; File = $file; Seen = $seen; State = $state; Listener = $listener; Rs = $rs }
}
function Stop-FakeAgyHub {
    param($Hub)
    $Hub.Listener.Stop()
    $Hub.Rs.Dispose()
    Remove-Item -LiteralPath (Join-Path $Hub.Home 'daemon') -Recurse -Force -EA SilentlyContinue
}

# The Codex sidebar, as far as X1 calls it (docs/provider-core-spec.md 5.5): a
# runspace that holds each thread's rollout open for writing (shared with
# readers, so the gate's read-only-sharing open fails and the bridge can read)
# and polls the fake queue (a JSON list under a .lock file, the file
# FAKE_CODEX_QUEUE names for the fake app-server) every 200 ms. For each thread of
# -Threads (id -> @{ Rollout; Take; Error; Abort; BusyFirstSec; NoClose; Drop;
# DeleteFalse }): Take runs a queued item as the sidebar does - task_started,
# the user message, an assistant message `fake sidebar reply: <text>`, task_complete -
# Error <text> ends it with an error event and an empty last_agent_message, Abort with
# turn_aborted, NoClose leaves it open, Drop lets go of the rollout mid-turn,
# BusyFirstSec n opens a turn of the user's own for n seconds first, and DeleteFalse
# takes the item only once the fake app-server is deleting it (the marker file
# <queue>.race), so the delete answers false. .Took records each item taken.
function Start-FakeCodexSidebar {
    param([string]$Queue, [hashtable]$Threads)
    $took = [System.Collections.ArrayList]::Synchronized([System.Collections.ArrayList]::new())
    $ctl = [hashtable]::Synchronized(@{ Stop = $false; OwnClosedAt = $null })
    $rs = [powershell]::Create()
    $null = $rs.AddScript({
            param($Queue, $Threads, $Took, $Ctl)
            $u8 = [Text.UTF8Encoding]::new($false)
            $files = @{}; $busyUntil = @{}; $n = 0
            $put = {
                param($Id, [string]$Kind, $Payload)
                $l = ([ordered]@{ timestamp = (Get-Date).ToUniversalTime().ToString('o'); type = $Kind; payload = $Payload } | ConvertTo-Json -Compress -Depth 8)
                $b = $u8.GetBytes($l + "`n")
                $files[$Id].Write($b, 0, $b.Length); $files[$Id].Flush()
            }
            $msg = { param($Id, $Role, $Text, $Type) & $put $Id 'response_item' ([ordered]@{ type = 'message'; role = $Role; content = @([ordered]@{ type = $Type; text = $Text }) }) }
            try {
                foreach ($id in $Threads.Keys) {
                    $files[$id] = [IO.File]::Open($Threads[$id].Rollout, 'Open', 'ReadWrite', 'ReadWrite')
                    $null = $files[$id].Seek(0, 'End')
                    if ($Threads[$id].BusyFirstSec) {
                        & $put $id 'event_msg' ([ordered]@{ type = 'task_started'; turn_id = 't-own' })
                        $busyUntil[$id] = (Get-Date).AddSeconds([double]$Threads[$id].BusyFirstSec)
                    }
                }
                while (-not $Ctl.Stop) {
                    Start-Sleep -Milliseconds 200
                    foreach ($id in @($files.Keys)) {
                        $c = $Threads[$id]
                        if ($busyUntil[$id]) {
                            if ((Get-Date) -lt $busyUntil[$id]) { continue }
                            & $put $id 'event_msg' ([ordered]@{ type = 'task_complete'; turn_id = 't-own'; last_agent_message = 'mine' })
                            $busyUntil.Remove($id); $Ctl.OwnClosedAt = Get-Date
                        }
                        if (-not $c.Take -or ($c.DeleteFalse -and -not (Test-Path -LiteralPath "$Queue.race"))) { continue }
                        # the item, taken out of the queue under its lock
                        $item = $null; $lock = $null
                        for ($i = 0; $i -lt 100 -and -not $lock; $i++) { try { $lock = [IO.File]::Open("$Queue.lock", 'OpenOrCreate', 'ReadWrite', 'None') } catch { Start-Sleep -Milliseconds 20 } }
                        if (-not $lock) { continue }
                        try {
                            $t = if (Test-Path -LiteralPath $Queue) { [IO.File]::ReadAllText($Queue, $u8).Trim() } else { '' }
                            # read by assignment, written item by item (Windows PowerShell 5.1 nests and wraps arrays)
                            $read = if ($t) { ConvertFrom-Json $t }
                            $all = @($read)
                            $item = $all | Where-Object { $_.threadId -eq $id } | Select-Object -First 1
                            if ($item) { [IO.File]::WriteAllText($Queue, ('[' + ((@($all | Where-Object { $_.id -ne $item.id }) | ForEach-Object { ConvertTo-Json -InputObject $_ -Compress -Depth 10 }) -join ',') + ']'), $u8) }
                        }
                        finally { $lock.Dispose() }
                        if (-not $item) { continue }
                        $text = [string]$item.input[0].text
                        $null = $Took.Add([pscustomobject]@{ Thread = $id; Text = $text; At = (Get-Date) })
                        $n++; $turn = "t-$n"
                        & $put $id 'event_msg' ([ordered]@{ type = 'task_started'; turn_id = $turn })
                        Start-Sleep -Milliseconds 150
                        & $msg $id 'user' $text 'input_text'
                        if ($c.Drop) { $files[$id].Dispose(); $files.Remove($id); continue }
                        Start-Sleep -Milliseconds 150
                        if ($c.Error) {
                            & $put $id 'event_msg' ([ordered]@{ type = 'error'; message = [string]$c.Error })
                            & $put $id 'event_msg' ([ordered]@{ type = 'task_complete'; turn_id = $turn; last_agent_message = $null })
                        }
                        elseif ($c.Abort) { & $put $id 'event_msg' ([ordered]@{ type = 'turn_aborted'; turn_id = $turn }) }
                        else {
                            $reply = "fake sidebar reply: $text"
                            & $msg $id 'assistant' $reply 'output_text'
                            if (-not $c.NoClose) { & $put $id 'event_msg' ([ordered]@{ type = 'task_complete'; turn_id = $turn; last_agent_message = $reply }) }
                        }
                    }
                }
            }
            finally { foreach ($f in $files.Values) { $f.Dispose() } }
        }).AddArgument($Queue).AddArgument($Threads).AddArgument($took).AddArgument($ctl)
    $null = $rs.BeginInvoke()
    [pscustomobject]@{ Queue = $Queue; Took = $took; Ctl = $ctl; Rs = $rs }
}
function Stop-FakeCodexSidebar {
    param($Sidebar)
    # It runs until told to stop. Over already, something threw: its rollouts
    # were closed, so every case since found its chat let go. Nothing else says
    # what threw - a try with no catch ends the runspace as Completed, no
    # Reason, the error only in its stream.
    $state = $Sidebar.Rs.InvocationStateInfo.State
    if ($state -ne 'Running') {
        $why = @(@($Sidebar.Rs.InvocationStateInfo.Reason) + @($Sidebar.Rs.Streams.Error) | Where-Object { $_ }) -join ' | '
        Check 'the stand-in Codex sidebar ran until it was told to stop' $false "$state`: $why"
    }
    $Sidebar.Ctl.Stop = $true
    $deadline = (Get-Date).AddSeconds(5)
    while ($Sidebar.Rs.InvocationStateInfo.State -eq 'Running' -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 50 }
    $Sidebar.Rs.Dispose()
}

# --- the engine this run is for ----------------------------------------------
# A stale -Chatqd fails its preflight and every section would quietly be the
# PowerShell engine's: said here, before any of them
Section 'the engine this run is for'
$suiteWe = Get-ChatqWatcherEngine
$suiteHe = Get-ChatqHookEngine
if ($suiteChatqd) {
    Check 'with -Chatqd the watcher and the hooks both pick the staged chatqd' ($suiteWe.Engine -eq 'native' -and $suiteHe.Engine -eq 'native' -and
        $suiteWe.Exe -eq (Join-Path $suiteBin 'chatqd.exe') -and $suiteHe.Exe -eq $suiteWe.Exe) "watcher: $($suiteWe.Engine), $($suiteWe.Why); hooks: $($suiteHe.Engine), $($suiteHe.Why)"
}
else {
    Check 'without -Chatqd there is no chatqd to pick: both are the PowerShell engine' ($suiteWe.Engine -eq 'ps' -and $suiteHe.Engine -eq 'ps' -and
        -not (Test-Path -LiteralPath (Join-Path $sb 'tool\bin'))) "watcher: $($suiteWe.Engine), $($suiteWe.Exe); hooks: $($suiteHe.Engine), $($suiteHe.Exe)"
}
