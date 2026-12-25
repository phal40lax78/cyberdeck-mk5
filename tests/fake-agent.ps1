# Fake claude / codex for tests/run-tests.ps1. Driven by environment variables:
#   FAKE_RECORD    folder: writes stdin.bin (raw bytes), argv.txt, env.txt,
#                  and settings.json - a copy of the --settings file, if any
#   FAKE_SCENARIO  a .jsonl to replay on stdout, {{RESETS}} / {{SESSION}}
#                  replaced; absent means a plain success
#   FAKE_LAND      a transcript to append the prompt to as a user record, the
#                  way a real run does before the limit cuts it off
#   FAKE_TOOK      .jsonl lines to append to FAKE_TOOK_INTO (a transcript),
#                  {{SESSION}} replaced: the run's own notice and turn
#   FAKE_STDERR    bytes of noise to write to stderr first (pipe-deadlock test)
#   FAKE_SLEEP     seconds to hang before answering (timeout test)
#   FAKE_AGENTS    what `claude agents --json` prints (live chats)
#   FAKE_AGENTS_SEEN  a file a line is added to each time `claude agents` runs
#   FAKE_NEW_CHAT  with --session-id, write the new chat's transcript where
#                  Claude Code would, as a real first run does - under
#                  CLAUDE_CODE_PROJECT_DIR_NAME when set - and refuse an id
#                  already on disk
#   FAKE_ARCHIVE_FAIL  make `codex archive` / `unarchive` fail
#   FAKE_REGISTER  a registry file (sessions/<pid>.json) to write while the
#                  run goes on, from FAKE_REGISTER_BODY with {{NOW}} replaced
#                  by the time in Unix ms: a window opening the chat meanwhile.
#                  With FAKE_AGENTS_FILE, the same entry goes there too, as
#                  what `claude agents --json` lists from then on
#   FAKE_AGENTS_FILE  once it exists, what `claude agents --json` prints,
#                  ahead of FAKE_AGENTS
#   FAKE_PERMIT    a JSON list of tool calls {tool_name, input, id} that each
#                  meet a permission prompt. With --permission-prompt-tool and
#                  --mcp-config in argv the fake starts the server that config
#                  names, as claude -p does, and asks it about each call - a
#                  tool_use line first, then tools/call - recording every
#                  answer in FAKE_RECORD/permit.jsonl; a deny becomes a
#                  permission_denials entry. A server that does not come up
#                  ends the run at the first call, as S35 saw claude do.
#   FAKE_PERMIT_SELF  the model calls mcp__chatqpermit__decide itself: a
#                  call with no tool_use line of its own before it
#   FAKE_PERMIT_HOLD  seconds the permit run waits after its last call, the
#                  bridge up, before it ends: a run a case can plant a
#                  request file in the bridge's folder for (native twin)
#   FAKE_PERMIT_FAIL  the permit run ends, after its calls, as one whose bridge
#                  went wrong: exit 1, no result, and the error naming
#                  chatqpermit on stderr
#   FAKE_VERSION   the line --version prints, in place of Claude Code's
#                  2.1.278: 'codex-cli 0.150.0' for a codex of that version
#   FAKE_APPSERVER  with `app-server` in argv: a fixture folder to answer
#                  codex app-server's requests from, by method - the
#                  app-server branch below says how, and how FAKE_SLEEP,
#                  FAKE_VERSION, FAKE_RECORD and FAKE_APPSERVER_NOMETHOD
#                  work there
#   FAKE_CODEX_QUEUE  with `app-server` in argv: a JSON list standing for codex's
#                  queue_1.sqlite (behind <file>.lock, opened exclusively with
#                  retry): thread/queue/add appends {id, threadId,
#                  clientUserMessageId, input}, list answers the thread's items,
#                  delete removes one and answers {deleted: true}, or false for
#                  one that is not there - the app-server branch below says more
#   FAKE_HOLD      a folder: a run writes its first stdout line, then waits
#                  until <folder>/<sessionId>.go exists (the chat's id, as
#                  --resume or --session-id gives it, or codex's thread id).
#                  The serial twin's runs overlap for certain this way: its
#                  harness writes the go files once every run's .jsonl has
#                  a line. A probe
#                  (--no-session-persistence, --ephemeral) is never held
#   (copilot)      a Copilot CLI run - `--output-format json --no-ask-user ...`
#                  with --resume=<id> or --session-id <id>, the prompt on stdin.
#                  Prints lines recorded from copilot 1.0.129, trimmed, as
#                  FAKE_COPILOT says: ok (the default), denied, limit, noauth or
#                  inuse. It records cwd.txt and copilot-env.txt, and writes the
#                  prompt into the chat's events.jsonl under COPILOT_HOME, making
#                  that and its workspace.yaml for a new chat
#   (agy)          an agy run - `-p <prompt> ... --conversation <id>`, the prompt in
#                  argv and stdin empty - takes its session from --conversation,
#                  records the folder it started in (cwd.txt) and the API keys it
#                  was given (env.txt), and replays FAKE_SCENARIO, or a plain
#                  success of agy's stream. A NEW agy chat has no --conversation:
#                  FAKE_AGY_NEW=<id> is the id the run makes - it says it in its
#                  init line, and writes the chat's transcript under the Gemini
#                  home (GEMINI_CLI_HOME), the prompt as a USER_INPUT step
#   (agy clean)    `conversations clean --yes <id>` does what agy 1.6.0 does (seen
#                  2026-12-18): deletes <home>\conversations\<id>.db and
#                  presence\<id>.lock under (GEMINI_CLI_HOME or ~)\.gemini\
#                  antigravity-cli (or <app_data_dir> after a leading
#                  --app_data_dir=<name>), leaves brain\<id>, and with no .db exits 1
#                  with `error: conversation "<id>" not found` on stderr. Any
#                  other argument shape exits 2, so a missing id never cleans
#                  "all" here. Knobs, in this order:
#                  FAKE_AGY_CLEAN_HANG   seconds to hang first (timeout test)
#                  FAKE_AGY_CLEAN_EXIT   exit with this code, delete nothing,
#                                        after saying FAKE_AGY_CLEAN_ERR on
#                                        stdout and stderr (agy's text can hold
#                                        a path or an email: it is never shown)
#                  FAKE_AGY_CLEAN_KEEP   exit 0 and delete nothing
# Output goes out as raw UTF-8 bytes: Write-Output would encode it in the
# console code page, which is exactly the bug class these tests exist for.

$ErrorActionPreference = 'Stop'
# fake-claude.cmd hands the command line over as one string; split it the way
# the MSVCRT does for what chatq sends - quoted runs, \" inside them - which
# keeps "" (an empty argument) and a lone - intact
$argv = @([regex]::Matches([string]$env:FAKE_ARGV, '"((?:\\"|[^"])*)"|(\S+)') | ForEach-Object {
        if ($_.Groups[1].Success) { $_.Groups[1].Value.Replace('\"', '"') } else { $_.Groups[2].Value }
    })
$utf8 = New-Object System.Text.UTF8Encoding $false
function Exit-Fake([string]$Line, [int]$Code) {
    # one line out - stdout for an answer, stderr for an error - and exit
    $s = if ($Code) { [Console]::OpenStandardError() } else { [Console]::OpenStandardOutput() }
    $b = $utf8.GetBytes("$Line`n")
    $s.Write($b, 0, $b.Length); $s.Flush()
    exit $Code
}

if ($argv -contains 'app-server') {
    # codex app-server over stdio, before anything reads stdin to its end: a
    # line in, a line out, until stdin closes - then exit 0, as 0.159.2 does
    # (TESTING.md, S-A4). Each request is answered from FAKE_APPSERVER, a
    # folder of <method with / as _>.json files, each the reply less its id:
    # {"result": ...} or {"error": {...}}. A <method>.before.jsonl beside it
    # goes out first, line by line - notifications, or a request of the
    # server's own. initialize has a reply of its own when there is no
    # initialize.json; initialized, a notification, gets none.
    #   FAKE_APPSERVER_NOMETHOD  methods (comma-separated) answered as
    #                  0.159.2 answers one it does not know - for an older codex
    #   FAKE_SLEEP     seconds to hang before answering anything but initialize;
    #                  stdin ending meanwhile drops it unanswered
    #   FAKE_APPSERVER_SLEEP_METHOD  FAKE_SLEEP for that method alone
    #   FAKE_CODEX_QUEUE  a queue file (see the top): thread/queue/add, list and
    #                  delete work on it. appserver.jsonl is then added to across
    #                  starts, not begun afresh by each
    #   FAKE_CODEX_QUEUE_RACE  with it: a delete first writes <queue>.race, which
    #                  the fake sidebar takes as its cue to take the item, and
    #                  waits up to 3 s for the item to be gone - so it answers false
    #   FAKE_VERSION   the version initialize's userAgent carries
    #   FAKE_RECORD    appserver.jsonl: every line received; pid.txt, argv.txt
    #                  and env.txt (CODEX_HOME and the API keys) as for a run,
    #                  and cwd.txt, the working folder it was started in
    #   FAKE_STDERR    bytes of noise on stderr before anything else, as for a run
    $dir = $env:FAKE_APPSERVER
    $ver = if ("$env:FAKE_VERSION" -match '(\d+\.\d+\.\d+)') { $Matches[1] } else { '0.159.2' }
    $nomethod = @("$env:FAKE_APPSERVER_NOMETHOD" -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    if ($env:FAKE_RECORD) {
        New-Item -ItemType Directory -Path $env:FAKE_RECORD -Force | Out-Null
        [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'pid.txt'), "$PID", $utf8)
        [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'argv.txt'), ($argv -join "`n"), $utf8)
        [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'env.txt'), ((@('CODEX_HOME', 'OPENAI_API_KEY', 'CODEX_API_KEY') | ForEach-Object { "$_=$([Environment]::GetEnvironmentVariable($_))" }) -join "`n"), $utf8)
        [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'cwd.txt'), (Get-Location).ProviderPath, $utf8)
        if (-not $env:FAKE_CODEX_QUEUE) { [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'appserver.jsonl'), '', $utf8) }
    }
    function Edit-FakeQueue([scriptblock]$Do) {
        # the queue file under its lock; $Do takes the items and answers @{ Items; Reply }
        $q = $env:FAKE_CODEX_QUEUE
        $lock = $null
        for ($i = 0; $i -lt 400 -and -not $lock; $i++) {
            try { $lock = [IO.File]::Open("$q.lock", 'OpenOrCreate', 'ReadWrite', 'None') } catch { Start-Sleep -Milliseconds 25 }
        }
        try {
            $t = if (Test-Path -LiteralPath $q) { [IO.File]::ReadAllText($q, $utf8).Trim() } else { '' }
            # a list read by assignment and written item by item: Windows PowerShell 5.1 nests
            # an array from ConvertFrom-Json in the pipeline, and wraps one given to ConvertTo-Json
            $read = if ($t) { ConvertFrom-Json $t }
            $r = & $Do @($read)
            [IO.File]::WriteAllText($q, ('[' + ((@($r.Items) | ForEach-Object { ConvertTo-Json -InputObject $_ -Compress -Depth 10 }) -join ',') + ']'), $utf8)
            return $r.Reply
        }
        finally { if ($lock) { $lock.Dispose() } }
    }
    if ($env:FAKE_STDERR) {
        $e = [Console]::OpenStandardError()
        $junk = $utf8.GetBytes(('x' * 1023) + "`n")
        for ($i = 0; $i -lt [int]$env:FAKE_STDERR / 1024; $i++) { $e.Write($junk, 0, $junk.Length) }
        $e.Flush()
    }
    $out = [Console]::OpenStandardOutput()
    $say = { param($s) $b = $utf8.GetBytes($s.TrimEnd("`r", "`n") + "`n"); $out.Write($b, 0, $b.Length); $out.Flush() }
    $reader = New-Object System.IO.StreamReader([Console]::OpenStandardInput(), $utf8)
    # stdin is read beside the work, as the real server reads it: the moment
    # it ends, the fake exits 0 - a request still waiting, or one held by
    # FAKE_SLEEP, is never answered. A client that closed stdin before every
    # reply was in gets 'exited', as against 0.159.2; read a line at a time
    # and answered in full first, every buffered request would be answered.
    $queue = New-Object System.Collections.Generic.Queue[string]
    $task = $reader.ReadLineAsync()
    $take = {
        # what stdin has said since, dot-sourced so $task moves on; exits at its end
        while ($task.IsCompleted) {
            if ($task.IsFaulted -or $task.IsCanceled -or $null -eq $task.Result) { exit 0 }
            $queue.Enqueue($task.Result)
            $task = $reader.ReadLineAsync()
        }
    }
    while ($true) {
        . $take
        if (-not $queue.Count) { [void]$task.Wait(100); continue }
        $line = $queue.Dequeue()
        if (-not $line.Trim()) { continue }
        if ($env:FAKE_RECORD) { [IO.File]::AppendAllText((Join-Path $env:FAKE_RECORD 'appserver.jsonl'), $line + "`n", $utf8) }
        $m = try { $line | ConvertFrom-Json } catch { $null }
        # a notification (no id) or the client's answer to a request of the
        # fake's own (no method) is recorded, and wants no reply
        if (-not $m -or -not $m.PSObject.Properties['id'] -or -not $m.PSObject.Properties['method']) { continue }
        $method = [string]$m.method
        $idJson = ConvertTo-Json $m.id -Compress
        $file = if ($dir) { Join-Path $dir (($method -replace '/', '_') + '.json') } else { $null }
        if ($dir) {
            $pre = Join-Path $dir (($method -replace '/', '_') + '.before.jsonl')
            if (Test-Path -LiteralPath $pre) { foreach ($l in [IO.File]::ReadAllLines($pre, $utf8)) { if ($l.Trim()) { & $say $l } } }
        }
        if ($method -ne 'initialize' -and $env:FAKE_SLEEP -and (-not $env:FAKE_APPSERVER_SLEEP_METHOD -or $method -eq $env:FAKE_APPSERVER_SLEEP_METHOD)) {
            # stdin still read meanwhile: its end drops this request unanswered
            $until = (Get-Date).AddSeconds([int]$env:FAKE_SLEEP)
            while ((Get-Date) -lt $until) { . $take; Start-Sleep -Milliseconds 50 }
        }
        if ($method -in $nomethod) {
            & $say ('{"error":{"code":-32600,"message":"Invalid request: unknown variant `' + $method + '`, expected one of `initialize`"},"id":' + $idJson + '}')
        }
        elseif ($env:FAKE_CODEX_QUEUE -and $method -like 'thread/queue/*') {
            $pa = $m.params
            $reply = switch ($method) {
                'thread/queue/add' {
                    Edit-FakeQueue {
                        param($items)
                        $it = [ordered]@{ id = "q-$([DateTime]::UtcNow.Ticks)"; threadId = [string]$pa.threadId; clientUserMessageId = [string]$pa.clientUserMessageId; input = @($pa.input) }
                        @{ Items = @($items) + $it; Reply = @{ queuedSubmission = $it } }
                    }
                }
                'thread/queue/list' {
                    Edit-FakeQueue { param($items) @{ Items = $items; Reply = [ordered]@{ data = @($items | Where-Object { $_.threadId -eq $pa.threadId }); nextCursor = $null } } }
                }
                'thread/queue/delete' {
                    if ($env:FAKE_CODEX_QUEUE_RACE) {
                        [IO.File]::WriteAllText("$env:FAKE_CODEX_QUEUE.race", '', $utf8)
                        $until = (Get-Date).AddSeconds(3)
                        while ((Get-Date) -lt $until -and (Edit-FakeQueue { param($items) @{ Items = $items; Reply = [bool]@($items | Where-Object { $_.id -eq $pa.queuedSubmissionId }).Count } })) { Start-Sleep -Milliseconds 100 }
                    }
                    Edit-FakeQueue {
                        param($items)
                        $kept = @($items | Where-Object { -not ($_.threadId -eq $pa.threadId -and $_.id -eq $pa.queuedSubmissionId) })
                        @{ Items = $kept; Reply = @{ deleted = ($kept.Count -lt @($items).Count) } }
                    }
                }
            }
            & $say ('{"id":' + $idJson + ',"result":' + (ConvertTo-Json -InputObject $reply -Compress -Depth 10) + '}')
        }
        elseif ($file -and (Test-Path -LiteralPath $file)) {
            # the fixture's own text, the id put in front, as codex writes it
            $body = [IO.File]::ReadAllText($file, $utf8).Trim()
            & $say ('{"id":' + $idJson + ',' + $body.Substring(1).TrimStart())
        }
        elseif ($method -eq 'initialize') {
            $ch = ConvertTo-Json ([string]$env:CODEX_HOME) -Compress
            & $say ('{"id":' + $idJson + ',"result":{"userAgent":"chatq/' + $ver + ' (fake)","codexHome":' + $ch + ',"platformFamily":"windows","platformOs":"windows"}}')
            & $say '{"method":"remoteControl/status/changed","params":{"status":"disabled","serverName":"fake","installationId":"00000000-0000-4000-8000-000000000000","environmentId":null}}'
        }
        else {
            & $say ('{"error":{"code":-32603,"message":"fake app-server: no fixture for ' + $method + '"},"id":' + $idJson + '}')
        }
    }
    exit 0
}

# --version reads no stdin, as the real CLIs do: a caller that never closes
# it (an STA check's pass asking codex) would otherwise hang the run for good
$ms = New-Object System.IO.MemoryStream
if ($argv -notcontains '--version') { [Console]::OpenStandardInput().CopyTo($ms) }
$bytes = $ms.ToArray()
$prompt = $utf8.GetString($bytes)

if ($argv.Count -and $argv[0] -in 'archive', 'unarchive') {
    # codex archive / unarchive <id>: the rollout moves between sessions/ and
    # archived_sessions/ under CODEX_HOME, keeping its dated sub-path
    $home2 = $env:CODEX_HOME
    $from = if ($argv[0] -eq 'archive') { 'sessions' } else { 'archived_sessions' }
    $to = if ($argv[0] -eq 'archive') { 'archived_sessions' } else { 'sessions' }
    $root = Join-Path $home2 $from
    $f = @(Get-ChildItem -LiteralPath $root -Filter "*$($argv[1])*.jsonl" -File -Recurse -EA SilentlyContinue) | Select-Object -First 1
    if (-not $f -or $env:FAKE_ARCHIVE_FAIL) { Exit-Fake "Error: no session found for $($argv[1])" 1 }
    $rel = $f.FullName.Substring($root.Length).TrimStart('\', '/')
    $dest = Join-Path (Join-Path $home2 $to) $rel
    New-Item -ItemType Directory -Path (Split-Path $dest -Parent) -Force | Out-Null
    Move-Item -LiteralPath $f.FullName -Destination $dest -Force
    exit 0
}

if ($argv.Count -and $argv[0] -eq 'agents') {
    # claude agents --json: FAKE_AGENTS, or nobody live
    if ($env:FAKE_AGENTS_SEEN) { [IO.File]::AppendAllText($env:FAKE_AGENTS_SEEN, "agents`n", $utf8) }
    $said = if ($env:FAKE_AGENTS_FILE -and (Test-Path -LiteralPath $env:FAKE_AGENTS_FILE)) { [IO.File]::ReadAllText($env:FAKE_AGENTS_FILE, $utf8) }
    elseif ($env:FAKE_AGENTS) { $env:FAKE_AGENTS } else { '[]' }
    Exit-Fake $said 0
}

if ($env:FAKE_RECORD) {
    New-Item -ItemType Directory -Path $env:FAKE_RECORD -Force | Out-Null
    [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'pid.txt'), "$PID", $utf8)
    [IO.File]::WriteAllBytes((Join-Path $env:FAKE_RECORD 'stdin.bin'), $bytes)
    [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'argv.txt'), ($argv -join "`n"), $utf8)
    # and what a queued run is given for background work (Invoke-ChatqRun)
    $seen = @('ANTHROPIC_API_KEY', 'CLAUDECODE', 'CLAUDE_CODE_SESSION_ID', 'CLAUDE_CONFIG_DIR', 'CLAUDE_CODE_DISABLE_BACKGROUND_TASKS',
        'BASH_MAX_TIMEOUT_MS', 'BASH_DEFAULT_TIMEOUT_MS', 'CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS') | ForEach-Object {
        "$_=$([Environment]::GetEnvironmentVariable($_))"
    }
    $seen = @($seen) + "MCP_TOOL_TIMEOUT=$env:MCP_TOOL_TIMEOUT" + "CLAUDE_CODE_EFFORT_LEVEL=$env:CLAUDE_CODE_EFFORT_LEVEL"
    if ($argv -contains '--conversation') {
        $seen = @($seen) + "GEMINI_API_KEY=$env:GEMINI_API_KEY" + "GOOGLE_API_KEY=$env:GOOGLE_API_KEY"
        [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'cwd.txt'), (Get-Location).ProviderPath, $utf8)
    }
    [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'env.txt'), ($seen -join "`n"), $utf8)
    # the one --settings claude reads - the last given - as it stood at the
    # start: chatq removes a run's own when the run ends
    $setRec = Join-Path $env:FAKE_RECORD 'settings.json'
    $si = [Array]::LastIndexOf([string[]]$argv, '--settings')
    if ($si -ge 0 -and $si + 1 -lt $argv.Count -and (Test-Path -LiteralPath $argv[$si + 1])) { [IO.File]::WriteAllText($setRec, [IO.File]::ReadAllText($argv[$si + 1], $utf8), $utf8) }
    elseif (Test-Path -LiteralPath $setRec) { Remove-Item -LiteralPath $setRec -Force }
}

# the sidebar's store: agy is told its folder first (--app_data_dir=antigravity)
$agyApp = 'antigravity-cli'
if ($argv.Count -gt 1 -and $argv[0] -like '--app_data_dir=*' -and $argv[1] -eq 'conversations') {
    $agyApp = $argv[0].Substring('--app_data_dir='.Length)
    $argv = @($argv | Select-Object -Skip 1)
}
if ($argv.Count -and $argv[0] -eq 'conversations') {
    if ($env:FAKE_AGY_CLEAN_HANG) { Start-Sleep -Seconds ([int]$env:FAKE_AGY_CLEAN_HANG) }
    if ($argv.Count -ne 4 -or $argv[1] -ne 'clean' -or $argv[2] -ne '--yes' -or -not $argv[3].Trim()) { Exit-Fake 'error: unexpected arguments' 2 }
    $cid = $argv[3]
    if ($env:FAKE_AGY_CLEAN_EXIT) {
        $o = [Console]::OpenStandardOutput(); $ob = $utf8.GetBytes("$env:FAKE_AGY_CLEAN_ERR`n"); $o.Write($ob, 0, $ob.Length); $o.Flush()
        Exit-Fake "$env:FAKE_AGY_CLEAN_ERR" ([int]$env:FAKE_AGY_CLEAN_EXIT)
    }
    if ($env:FAKE_AGY_CLEAN_KEEP) { Exit-Fake "cleaned $cid" 0 }
    $agyHome = Join-Path (Join-Path $(if ($env:GEMINI_CLI_HOME) { $env:GEMINI_CLI_HOME } else { $HOME }) '.gemini') $agyApp
    $db = Join-Path (Join-Path $agyHome 'conversations') "$cid.db"
    if (-not (Test-Path -LiteralPath $db)) { Exit-Fake "error: conversation `"$cid`" not found" 1 }
    Remove-Item -LiteralPath $db -Force
    Remove-Item -LiteralPath (Join-Path (Join-Path $agyHome 'presence') "$cid.lock") -Force -EA SilentlyContinue
    Exit-Fake "cleaned $cid" 0
}

if ($argv -contains '--version') {
    # FAKE_VERSION stands in for another CLI's line - codex's 'codex-cli 0.159.2'
    $said = if ($env:FAKE_VERSION) { $env:FAKE_VERSION } else { '2.1.278 (Claude Code)' }
    Exit-Fake $said 0
}

if ($env:FAKE_STDERR) {
    $e = [Console]::OpenStandardError()
    $junk = $utf8.GetBytes(('x' * 1023) + "`n")
    for ($i = 0; $i -lt [int]$env:FAKE_STDERR / 1024; $i++) { $e.Write($junk, 0, $junk.Length) }
    $e.Flush()
}
if ($env:FAKE_SLEEP) { Start-Sleep -Seconds ([int]$env:FAKE_SLEEP) }

if ($argv -contains '--no-ask-user') {
    $sid = $null
    foreach ($a in $argv) { if ($a -like '--resume=*') { $sid = $a.Substring(9) } }
    $i = [Array]::IndexOf($argv, '--session-id')
    if ($i -ge 0 -and $i + 1 -lt $argv.Count) { $sid = $argv[$i + 1] }
    if ($env:FAKE_RECORD) {
        [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'cwd.txt'), (Get-Location).ProviderPath, $utf8)
        [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'copilot-env.txt'), "COPILOT_HOME=$env:COPILOT_HOME`nCOPILOT_AUTO_UPDATE=$env:COPILOT_AUTO_UPDATE", $utf8)
    }
    $how = if ($env:FAKE_COPILOT) { $env:FAKE_COPILOT } else { 'ok' }
    $err = [Console]::OpenStandardError()
    $fail = if ($how -eq 'noauth') { "Error: No authentication information found.`n" }
    elseif ($how -eq 'inuse') { "Error: Session '$sid' was found but could not be loaded.`nSessionInUseError: Session $sid is in use by another Copilot process.`n" }
    if ($fail) { $b = $utf8.GetBytes($fail); $err.Write($b, 0, $b.Length); $err.Flush(); exit 1 }
    $now = (Get-Date).ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss.fff'Z'")
    if ($env:COPILOT_HOME) {
        $dir = Join-Path (Join-Path $env:COPILOT_HOME 'session-state') $sid
        $events = Join-Path $dir 'events.jsonl'
        if (-not (Test-Path -LiteralPath $events)) {
            New-Item -ItemType Directory -Path $dir -Force | Out-Null
            $n = [Array]::IndexOf($argv, '-n')
            $name = if ($n -ge 0 -and $n + 1 -lt $argv.Count) { "name: $($argv[$n + 1])`nuser_named: true`n" } else { "user_named: false`n" }
            [IO.File]::WriteAllText((Join-Path $dir 'workspace.yaml'), "id: $sid`ncwd: $((Get-Location).ProviderPath)`n$($name)created_at: $now`n", $utf8)
        }
        $u = [ordered]@{ type = 'user.message'; data = [ordered]@{ content = $prompt }; id = [guid]::NewGuid().ToString(); timestamp = $now } | ConvertTo-Json -Compress -Depth 4
        [IO.File]::AppendAllText($events, $u + "`n", $utf8)
    }
    $said = [System.Collections.Generic.List[string]]::new()
    $said.Add('{"type":"session.start","data":{"sessionId":"{{SESSION}}","version":1,"producer":"copilot-agent","copilotVersion":"1.0.129","selectedModel":"gpt-4.1"}}')
    $said.Add('{"type":"assistant.turn_start","data":{"turnId":"0"}}')
    if ($how -eq 'limit') {
        $said.Add('{"type":"assistant.turn_end","data":{"turnId":"0"}}')
        $said.Add('{"type":"session.error","data":{"errorType":"rate_limit","providerErrorCode":"rate_limited","message":"429 You have reached your limit (stub)","statusCode":429,"turnId":"0"}}')
    }
    else {
        if ($how -eq 'denied') {
            $said.Add('{"type":"assistant.message","data":{"model":"gpt-4.1","content":""}}')
            $said.Add('{"type":"tool.execution_start","data":{"toolCallId":"call_a280aca4","toolName":"powershell","arguments":{"command":"New-Item -ItemType File made-by-tool.txt"}}}')
            $said.Add('{"type":"tool.execution_complete","data":{"toolCallId":"call_a280aca4","success":false,"error":{"message":"Permission denied because no interactive user response was available.","code":"denied"}}}')
            $said.Add('{"type":"assistant.turn_end","data":{"turnId":"0"}}')
            $said.Add('{"type":"assistant.turn_start","data":{"turnId":"1"}}')
        }
        $said.Add('{"type":"assistant.message","data":{"model":"gpt-4.1","content":"ok"}}')
        $said.Add('{"type":"assistant.turn_end","data":{"turnId":"0"}}')
    }
    $code = if ($how -eq 'limit') { 1 } else { 0 }
    $said.Add('{"type":"result","sessionId":"{{SESSION}}","exitCode":' + $code + ',"usage":{"premiumRequests":0,"totalApiDurationMs":324,"sessionDurationMs":1630}}')
    $o = [Console]::OpenStandardOutput()
    foreach ($l in $said) { $b = $utf8.GetBytes($l.Replace('{{SESSION}}', "$sid") + "`n"); $o.Write($b, 0, $b.Length) }
    $o.Flush()
    exit $code
}

$session = '00000000-0000-4000-8000-000000000000'
$i = [Array]::IndexOf($argv, '--resume')
if ($i -ge 0 -and $i + 1 -lt $argv.Count) { $session = $argv[$i + 1] }
$i = [Array]::IndexOf($argv, '--conversation')
if ($i -ge 0 -and $i + 1 -lt $argv.Count) { $session = $argv[$i + 1] }
# a new chat: claude -p --session-id <id> --name <name> makes it, as spike S25
# saw - its transcript under the config dir, in the folder named after the
# working directory, the name first and then the prompt
$i = [Array]::IndexOf($argv, '--session-id')
if ($i -ge 0 -and $i + 1 -lt $argv.Count) {
    $session = $argv[$i + 1]
    if ($env:FAKE_NEW_CHAT) {
        # an id already on disk is refused, as claude.exe 2.1.281 does
        $taken = @(Get-ChildItem -Path (Join-Path (Join-Path $env:CLAUDE_CONFIG_DIR 'projects') '*') -Filter "$session.jsonl" -File -EA SilentlyContinue)
        if ($taken) { Exit-Fake "Error: Session ID $session is already in use." 1 }
        $cwd = (Get-Location).Path
        # CLAUDE_CODE_PROJECT_DIR_NAME names the folder outright, as a path
        # over 200 characters gets a cut, hashed name: not the slug either way
        $folder = if ($env:CLAUDE_CODE_PROJECT_DIR_NAME) { $env:CLAUDE_CODE_PROJECT_DIR_NAME } else { $cwd.TrimEnd('\', '/') -replace '[^A-Za-z0-9]', '-' }
        $pdir = Join-Path (Join-Path $env:CLAUDE_CONFIG_DIR 'projects') $folder
        New-Item -ItemType Directory -Path $pdir -Force | Out-Null
        $n = [Array]::IndexOf($argv, '--name')
        $recs = @()
        if ($n -ge 0 -and $n + 1 -lt $argv.Count) { $recs += ([ordered]@{ type = 'custom-title'; customTitle = $argv[$n + 1]; sessionId = $session } | ConvertTo-Json -Compress) }
        $recs += ([ordered]@{
                type = 'user'; message = @{ role = 'user'; content = $prompt }; uuid = [guid]::NewGuid().ToString()
                timestamp = (Get-Date).ToUniversalTime().ToString('o'); sessionId = $session; cwd = $cwd; permissionMode = 'default'; entrypoint = 'sdk-cli'
            } | ConvertTo-Json -Compress -Depth 5)
        $env:FAKE_NEW_TRANSCRIPT = Join-Path $pdir "$session.jsonl"
        [IO.File]::WriteAllText($env:FAKE_NEW_TRANSCRIPT, ($recs -join "`n") + "`n", $utf8)
    }
}

if ($env:FAKE_REGISTER -and $env:FAKE_REGISTER_BODY) {
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $entry = $env:FAKE_REGISTER_BODY.Replace('{{NOW}}', "$now")
    [IO.File]::WriteAllText($env:FAKE_REGISTER, $entry, $utf8)
    if ($env:FAKE_AGENTS_FILE) { [IO.File]::WriteAllText($env:FAKE_AGENTS_FILE, "[$entry]", $utf8) }
}

if ($env:FAKE_LAND -and (Test-Path -LiteralPath $env:FAKE_LAND)) {
    $rec = [ordered]@{
        type = 'user'; message = @{ role = 'user'; content = $prompt }
        uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o')
        sessionId = $session
    } | ConvertTo-Json -Compress -Depth 5
    [IO.File]::AppendAllText($env:FAKE_LAND, $rec + "`n", $utf8)
}
# what the run itself wrote into the chat, as a real claude -p does after its
# prompt: the Ultracode notice when it changed, then its turn with the effort
# it ran at (Get-ChatqRunTook reads them back)
if ($env:FAKE_TOOK -and $env:FAKE_TOOK_INTO -and (Test-Path -LiteralPath $env:FAKE_TOOK_INTO)) {
    [IO.File]::AppendAllText($env:FAKE_TOOK_INTO, $env:FAKE_TOOK.Replace('{{SESSION}}', $session).TrimEnd("`n") + "`n", $utf8)
}

if (($env:FAKE_PERMIT -or $env:FAKE_PERMIT_SELF) -and $argv -contains '--permission-prompt-tool' -and $argv -contains '--mcp-config') {
    # claude -p with a permission prompt tool: start its MCP server, then ask
    # it about each call the way S35 saw claude do - the assistant's tool_use
    # line on stdout first, then tools/call, the run blocked on the answer
    $out = [Console]::OpenStandardOutput()
    $emit = { param($o) $b = $utf8.GetBytes((ConvertTo-Json $o -Compress -Depth 10) + "`n"); $out.Write($b, 0, $b.Length); $out.Flush() }
    $rec = { param($name, $text) if ($env:FAKE_RECORD) { [IO.File]::AppendAllText((Join-Path $env:FAKE_RECORD $name), $text + "`n", $utf8) } }
    $cfgPath = $argv[[Array]::IndexOf($argv, '--mcp-config') + 1]
    $srv = ([IO.File]::ReadAllText($cfgPath, $utf8) | ConvertFrom-Json).mcpServers.chatqpermit
    # launch.txt: the server's command and arguments as the config names them;
    # FAKE_PERMIT_GONE: its exe is taken away first, a bridge that cannot start
    & $rec 'launch.txt' ("$($srv.command)|$(@($srv.args) -join ' ')")
    if ($env:FAKE_PERMIT_GONE) { Remove-Item -LiteralPath ([string]$srv.command) -Force -EA SilentlyContinue }
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = [string]$srv.command
    $psi.Arguments = (@($srv.args) | ForEach-Object { if ([string]$_ -match '\s') { '"' + $_ + '"' } else { [string]$_ } }) -join ' '
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $utf8
    if ($srv.env) { foreach ($p in $srv.env.PSObject.Properties) { $psi.EnvironmentVariables[$p.Name] = [string]$p.Value } }
    $proc = $null
    $up = $false
    $t0 = Get-Date
    try { $proc = [System.Diagnostics.Process]::Start($psi) } catch { $proc = $null }
    $send = { param($s) $b = $utf8.GetBytes($s + "`n"); $proc.StandardInput.BaseStream.Write($b, 0, $b.Length); $proc.StandardInput.BaseStream.Flush() }
    # every answer read in order; one that is for another id waits its turn
    $early = @{}
    # a read left pending past a timeout is picked up by the next one
    $pend = @{ T = $null }
    $answer = {
        param($id, [int]$Sec)
        $until = (Get-Date).AddSeconds($Sec)
        while ((Get-Date) -lt $until) {
            if ($early.ContainsKey($id)) { $l = $early[$id]; $early.Remove($id); return $l }
            if (-not $pend.T) { $pend.T = $proc.StandardOutput.ReadLineAsync() }
            while (-not $pend.T.Wait(200)) { if ((Get-Date) -gt $until) { return $null } }
            $l = $pend.T.Result
            $pend.T = $null
            if ($null -eq $l) { return $null }
            $got = ([regex]::Match($l, '"id":("[^"]*"|\d+)')).Groups[1].Value
            if ($got -eq $id) { return $l }
            $early[$got] = $l
        }
        return $null
    }
    if ($proc) {
        if ($env:FAKE_RECORD) { [IO.File]::WriteAllText((Join-Path $env:FAKE_RECORD 'bridge.pid'), "$($proc.Id)", $utf8) }
        try {
            & $send '{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"fake-claude","version":"1"}}}'
            $init = & $answer '0' 30
            if ($init -and $init.StartsWith('{')) {
                & $send '{"jsonrpc":"2.0","method":"notifications/initialized"}'
                & $send '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
                $tl = & $answer '1' 10
                $up = [bool]($tl -and $tl -match '"name":"decide"')
            }
        }
        catch { $up = $false }
    }
    & $rec 'permit.jsonl' ('{"up":' + $(if ($up) { 'true' } else { 'false' }) + ',"ms":' + [int]((Get-Date) - $t0).TotalMilliseconds + '}')
    & $emit ([ordered]@{ type = 'system'; subtype = 'init'; session_id = $session; model = 'claude-fake-1'; permissionMode = 'default'; claude_code_version = '2.1.278'
            mcp_servers = @([ordered]@{ name = 'chatqpermit'; status = $(if ($up) { 'connected' } else { 'failed' }) }) })
    $calls = @()
    if ($env:FAKE_PERMIT) { $calls += @($env:FAKE_PERMIT | ConvertFrom-Json) }
    if ($env:FAKE_PERMIT_SELF) { $calls += [pscustomobject]@{ tool_name = 'Bash'; input = [pscustomobject]@{ command = 'echo made up' }; id = 'toolu_self'; self = $true } }
    $denials = @()
    $n = 10
    foreach ($c in $calls) {
        $self = [bool]($c.PSObject.Properties['self'] -and $c.self)
        if (-not $self) {
            & $emit ([ordered]@{ type = 'assistant'; message = [ordered]@{ model = 'claude-fake-1'; role = 'assistant'; content = @([ordered]@{ type = 'tool_use'; id = [string]$c.id; name = [string]$c.tool_name; input = $c.input }) }; session_id = $session })
        }
        if (-not $up) {
            # as claude.exe 2.1.283 ends a run whose prompt tool never came up
            Exit-Fake 'Error: MCP tool mcp__chatqpermit__decide (passed via --permission-prompt-tool) not found. Available MCP tools: none' 1
        }
        $n++
        $args0 = [ordered]@{ tool_name = [string]$c.tool_name; input = $c.input; tool_use_id = [string]$c.id }
        & $send ('{"jsonrpc":"2.0","id":' + $n + ',"method":"tools/call","params":{"name":"decide","arguments":' + (ConvertTo-Json $args0 -Compress -Depth 10) + '}}')
        $wait = if ($env:FAKE_PERMIT_WAIT) { [int]$env:FAKE_PERMIT_WAIT } else { 240 }
        $a = & $answer "$n" $wait
        & $rec 'permit.jsonl' $(if ($a) { $a } else { '{"none":true}' })
        $v = $null
        if ($a) { try { $v = (($a | ConvertFrom-Json).result.content[0].text) | ConvertFrom-Json } catch { $v = $null } }
        if ($v -and $v.behavior -eq 'allow') {
            & $emit ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'tool_result'; tool_use_id = [string]$c.id; content = 'ran' }) }; session_id = $session })
        }
        else {
            $msg = if ($v) { [string]$v.message } else { 'no answer' }
            & $emit ([ordered]@{ type = 'user'; message = [ordered]@{ role = 'user'; content = @([ordered]@{ type = 'tool_result'; tool_use_id = [string]$c.id; content = $msg; is_error = $true }) }; session_id = $session })
            if (-not $self) { $denials += [ordered]@{ tool_name = [string]$c.tool_name; tool_use_id = [string]$c.id; tool_input = $c.input } }
        }
    }
    if ($env:FAKE_PERMIT_HOLD) { Start-Sleep -Seconds ([int]$env:FAKE_PERMIT_HOLD) }
    if ($env:FAKE_PERMIT_FAIL) { Exit-Fake 'Error: MCP tool mcp__chatqpermit__decide (passed via --permission-prompt-tool) not found. Available MCP tools: none' 1 }
    try { $proc.StandardInput.Close() } catch {}
    $gone = $false
    try { $gone = $proc.WaitForExit(5000) } catch {}
    & $rec 'permit.jsonl' ('{"exited":' + $(if ($gone) { 'true' } else { 'false' }) + '}')
    & $emit ([ordered]@{ type = 'assistant'; message = [ordered]@{ model = 'claude-fake-1'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'ok' }) }; session_id = $session })
    & $emit ([ordered]@{ is_error = $false; num_turns = 2; subtype = 'success'; result = 'ok'; session_id = $session; permission_denials = @($denials); type = 'result' })
    exit 0
}

# agy usage --json: FAKE_AGY_USAGE is a file whose text it prints (one
# weekly bucket at 91% remaining without it), FAKE_SLEEP and FAKE_RECORD
# above are honoured. FAKE_AGY_USAGE_EXIT is its exit code, and
# FAKE_AGY_USAGE_ERR a line it then says on stderr - the fixed-words check
# of the overlay's log feeds both.
if ($argv.Count -ge 2 -and $argv[0] -eq 'usage' -and $argv[1] -eq '--json') {
    if ($env:FAKE_AGY_USAGE_ERR) { $e = [Console]::OpenStandardError(); $eb = $utf8.GetBytes("$env:FAKE_AGY_USAGE_ERR`n"); $e.Write($eb, 0, $eb.Length); $e.Flush() }
    $said = if ($env:FAKE_AGY_USAGE) { [IO.File]::ReadAllText($env:FAKE_AGY_USAGE, $utf8).TrimEnd() }
    else { '{"command":{"name":"usage","data":{"groups":[{"buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.9072815775871277,"reset_time":"2026-12-24T08:12:24Z"}]}]}},"status":"SUCCESS"}' }
    $o = [Console]::OpenStandardOutput(); $ob = $utf8.GetBytes("$said`n"); $o.Write($ob, 0, $ob.Length); $o.Flush()
    exit $(if ($env:FAKE_AGY_USAGE_EXIT) { [int]$env:FAKE_AGY_USAGE_EXIT } else { 0 })
}

# a new agy chat: no --conversation, so the run makes its own id and says it in
# the init line - the only place chatq learns it
$agyNew = [bool]$env:FAKE_AGY_NEW -and $argv -notcontains '--conversation' -and $argv -contains 'stream-json'
if ($agyNew) {
    $session = $env:FAKE_AGY_NEW
    $gem = Join-Path $(if ($env:GEMINI_CLI_HOME) { $env:GEMINI_CLI_HOME } else { $HOME }) '.gemini'
    $logs = Join-Path (Join-Path (Join-Path (Join-Path (Join-Path $gem 'antigravity-cli') 'brain') $session) '.system_generated') 'logs'
    New-Item -ItemType Directory -Path $logs -Force | Out-Null
    $pi = [Array]::IndexOf($argv, '-p')
    $said = if ($pi -ge 0 -and $pi + 1 -lt $argv.Count) { $argv[$pi + 1] } else { '' }
    $step = [ordered]@{ step_index = 0; source = 'USER_EXPLICIT'; type = 'USER_INPUT'; status = 'DONE'; created_at = (Get-Date).ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'")
        content = "<USER_REQUEST>`n$said`n</USER_REQUEST>`n<ADDITIONAL_METADATA>`nx`n</ADDITIONAL_METADATA>" } | ConvertTo-Json -Compress
    [IO.File]::WriteAllText((Join-Path $logs 'transcript.jsonl'), $step + "`n", $utf8)
}
$lines = if ($env:FAKE_SCENARIO) { [IO.File]::ReadAllLines($env:FAKE_SCENARIO, $utf8) } elseif ($agyNew -or $argv -contains '--conversation') {
    @(
        '{"event":"init","conversation_id":"{{SESSION}}","init":{"cwd":"C:\\proj","tools":[]}}'
        '{"event":"step_update","step_update":{"conversation_id":"{{SESSION}}","step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"ok"}}'
        '{"event":"result","result":{"conversation_id":"{{SESSION}}","status":"SUCCESS","response":"ok","duration_seconds":1.0,"num_turns":1}}'
    )
} else {
    @(
        '{"type":"system","subtype":"init","session_id":"{{SESSION}}","model":"claude-fake-1","permissionMode":"default","claude_code_version":"2.1.278"}'
        '{"type":"assistant","message":{"model":"claude-fake-1","role":"assistant","content":[{"type":"text","text":"ok"}]}}'
        '{"is_error":false,"num_turns":1,"subtype":"success","result":"ok","session_id":"{{SESSION}}","permission_denials":[],"type":"result"}'
    )
}
$resets = [DateTimeOffset]::UtcNow.AddHours(2).ToUnixTimeSeconds()
$out = [Console]::OpenStandardOutput()
# FAKE_HOLD: the chat's id as codex names it is the argument before the final -
$holdId = if ($argv -contains 'resume' -and $argv.Count -ge 2 -and $argv[-1] -eq '-') { $argv[-2] } else { $session }
$hold = $env:FAKE_HOLD -and $argv -notcontains '--no-session-persistence' -and $argv -notcontains '--ephemeral'
foreach ($l in $lines) {
    if (-not $l.Trim()) { continue }
    $t = $l.Replace('{{RESETS}}', "$resets").Replace('{{SESSION}}', $session)
    $b = $utf8.GetBytes($t + "`n")
    $out.Write($b, 0, $b.Length)
    if ($hold) {
        # the first line is out where the run's .jsonl takes it; the rest waits (300 s at most, for a harness that died)
        $hold = $false
        $out.Flush()
        $go = Join-Path $env:FAKE_HOLD "$holdId.go"
        $until = (Get-Date).AddSeconds(300)
        while (-not (Test-Path -LiteralPath $go) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 100 }
    }
}
$out.Flush()
# and a new chat that got its answer keeps it, as the real one would
if ($env:FAKE_NEW_TRANSCRIPT -and -not $env:FAKE_SCENARIO) {
    $a = [ordered]@{ type = 'assistant'; uuid = [guid]::NewGuid().ToString(); timestamp = (Get-Date).ToUniversalTime().ToString('o'); sessionId = $session
        message = [ordered]@{ model = 'claude-fake-1'; role = 'assistant'; content = @([ordered]@{ type = 'text'; text = 'ok' }); stop_reason = 'end_turn' } } | ConvertTo-Json -Compress -Depth 6
    [IO.File]::AppendAllText($env:FAKE_NEW_TRANSCRIPT, $a + "`n", $utf8)
}
exit 0
