# The phone board chatqd builds from a fresh data/overlay.json:
# Get-ChatqPhoneBoardAnswer over fixed files - the board, the handles it
# registers in data/replies.json and its header - at 2026-10-15T12:00:00Z in
# UTC, with each handle given back as the key it stands for. Loaded by
# tests\vectors.ps1.

$script:NvPhoneBoardMs = [long]1792065600000  # 2026-10-15T12:00:00Z
$script:NvPhoneBoardAt = '2026-10-15T12:00:00.0000000Z'

function Get-NvPhoneBoardStamp([int]$Minutes) {
    return ([datetime]::SpecifyKind([datetime]'2026-10-15T12:00:00', 'Utc')).AddMinutes($Minutes).ToString('o')
}

function Get-NvPhoneBoardFile([string]$Name, $Value) {
    # a case's file: text as it is, anything else as JSON
    $text = if ($Value -is [string]) { $Value } else { ConvertTo-NvJson $Value -Compress }
    return [ordered]@{ name = $Name; text = $text }
}

function Get-NvPhoneBoardRow([string]$Sid, [string]$Chat, $More) {
    $r = [ordered]@{ kind = 'session'; key = "s:$Sid"; sessionId = $Sid; chat = $Chat; status = $Chat; title = "chat $Sid"; cwd = '%ROOT%/work'; project = 'work'; where = 'vscode'; since = ($script:NvPhoneBoardMs - 60000) }
    if ($More) { foreach ($k in @($More.Keys)) { $r[$k] = $More[$k] } }
    return $r
}

function Get-NvPhoneBoardJob([int]$Seq, [string]$State, $More) {
    $j = [ordered]@{ id = ('20261015-100000-{0:d4}' -f $Seq); seq = $Seq; state = $State; kind = 'prompt'; provider = 'claude'; title = "job $Seq"; sessionId = 'idle-1'; cwd = '%ROOT%/work'; path = ''; createdAt = (Get-NvPhoneBoardStamp (-90)); attempts = 1; endedAt = $null; deferUntil = $null; mode = $null; modeAtQueue = $null; history = @() }
    if ($More) { foreach ($k in @($More.Keys)) { $j[$k] = $More[$k] } }
    return (Get-NvPhoneBoardFile "data/queue/$($j.id).json" $j)
}

function Get-NvPhoneBoardOverlay($Rows, $More) {
    $o = [ordered]@{ schema = 1; at = $script:NvPhoneBoardMs; rows = @($Rows); recent = @() }
    if ($More) { foreach ($k in @($More.Keys)) { $o[$k] = $More[$k] } }
    return (Get-NvPhoneBoardFile 'data/overlay.json' $o)
}

function New-NvPhoneBoardCase([string]$Name, $Files, $Dirs, $Config) {
    if (-not $Config) { $Config = [ordered]@{ reply = [ordered]@{ on = $true } } }
    $in = [ordered]@{ cid = 'klmnopqrst'; files = @(@($Files) + (Get-NvPhoneBoardFile 'data/config.json' $Config)); dirs = @(@('work') + @($Dirs) | Where-Object { $_ }) }
    return [ordered]@{ name = $Name; input = $in }
}

function ConvertTo-NvPhoneBoardAnswer($Value, [string]$Dir) {
    # the scratch folder as %ROOT%, every path with '/' (the runner does the
    # same, so the file reads alike off Windows)
    $t = ConvertTo-NvJson $Value -Compress
    $t = $t.Replace('\\', '/')
    $fwd = $Dir.Replace('\', '/')
    $t = $t -replace [regex]::Escape((Get-ChatSlug $Dir)), '%SLUG%'
    $t = $t -replace [regex]::Escape($fwd), '%ROOT%'
    return (Read-NvJson $t)
}

function Invoke-NvPhoneBoard($In) {
    $dir = Enter-NvData 'phone-board'
    $root = $dir.Replace('\', '/')
    $slug = Get-ChatSlug (Join-Path $dir 'work')
    $wasClaudeHome = $script:ChatClaudeHome
    $wasCache = $script:ChatqBoardCache
    $wasTidied = $script:ChatqAskTidiedAt
    $wasAlive = $script:ChatqAskAliveSeam
    # data/state.json is the lanes' view, as a watcher running keeps it: the
    # tool's own scan would read this PC's chats
    function Test-ChatqWatcherAlive { return $true }
    try {
        foreach ($d in @($In.dirs)) { $null = New-Item -ItemType Directory -Path (Join-Path $dir $d) -Force }
        foreach ($f in @($In.files)) {
            # data/ is the case's own folder itself
            $name = ([string]$f.name).Replace('%SLUG%', $slug) -replace '^data/', ''
            $path = Join-Path $dir $name
            New-ChatqDir (Split-Path -Parent $path)
            [System.IO.File]::WriteAllText($path, ([string]$f.text).Replace('%ROOT%', $root).Replace('%SLUG%', $slug), $script:NvUtf8)
        }
        $script:ChatClaudeHome = Join-Path $dir 'claude'
        $script:ChatqBoardCache = $null
        $script:ChatqAskTidiedAt = $null
        $script:ChatqAskAliveSeam = { param($Req) $true }
        $seeded = @{}
        $was = Read-ChatqJson $script:ChatqReplyPath
        if ($was -and $was.picks) { foreach ($p in $was.picks.PSObject.Properties) { $seeded[$p.Name] = $true } }
        $b = $null
        Use-NvTimeZone 'UTC' {
            Use-NvCulture 'en-US' {
                Use-NvClock $script:NvPhoneBoardAt {
                    $rc = Get-ChatqReplyConfig (Get-ChatqConfig)
                    $script:NvPhoneBoardGot = Get-ChatqPhoneBoardAnswer $rc ([string]$In.cid)
                }
            }
        }
        $b = $script:NvPhoneBoardGot
        if (-not $b.Body) { return (ConvertTo-NvPhoneBoardAnswer ([ordered]@{ error = $b.Error }) $dir) }
        $st = Read-ChatqJson $script:ChatqReplyPath
        $keys = @{}
        $picks = [ordered]@{}
        $byKey = @{}
        foreach ($p in @($st.picks.PSObject.Properties)) {
            # the ones this board registered: a seeded record's at is before now
            $at = ConvertTo-ChatqDate $p.Value.at
            if (-not $at -or ([datetimeoffset]$at).ToUnixTimeMilliseconds() -ne $script:NvPhoneBoardMs) { continue }
            $k = Get-ChatqPickKey $p.Value
            $keys[$p.Name] = $k
            $rec = [ordered]@{}
            foreach ($f in @($p.Value.PSObject.Properties)) {
                if ($f.Name -in 'at', 'expires') { continue }
                $rec[$f.Name] = $f.Value
            }
            $rec['until'] = [int](([datetimeoffset](ConvertTo-ChatqDate $p.Value.expires)).ToUnixTimeMilliseconds() / 1000 - $script:NvPhoneBoardMs / 1000)
            if ($seeded[$p.Name]) { $rec['handle'] = $p.Name }
            $byKey[$k] = $rec
        }
        $names = [string[]]@($byKey.Keys)
        [Array]::Sort($names, [StringComparer]::Ordinal)
        foreach ($k in $names) { $picks[$k] = $byKey[$k] }
        $body = $b.Body
        $swap = { param($row) if ($row -and $row.Contains('h')) { $row['h'] = $keys[[string]$row['h']] } }
        foreach ($part in 'open', 'cut', 'queue', 'recent', 'folders') {
            foreach ($row in @($body[$part])) {
                & $swap $row
                if ($row -and $row.Contains('jobs')) { foreach ($j in @($row['jobs'])) { & $swap $j } }
            }
        }
        $body['ts'] = 0
        $body['host'] = '%HOST%'
        return (ConvertTo-NvPhoneBoardAnswer ([ordered]@{ body = $body; picks = $picks }) $dir)
    }
    finally {
        $script:ChatClaudeHome = $wasClaudeHome
        $script:ChatqBoardCache = $wasCache
        $script:ChatqAskTidiedAt = $wasTidied
        $script:ChatqAskAliveSeam = $wasAlive
        $script:NvPhoneBoardGot = $null
        Exit-NvData
    }
}

Register-NvVector -Name 'phone-board' -About ('Get-ChatqPhoneBoardAnswer (src/phone-board.ps1) over a fresh data/overlay.json at ' +
    '2026-10-15T12:00:00Z in UTC, en-US. files are written under a scratch folder (%ROOT% in their text is that folder, %SLUG% ' +
    'the project slug of %ROOT%/work, data/x is its data folder) and dirs made there; claude/ is the chats'' config dir. The answer: ' +
    'body with each handle as the key it stands for, ts 0 and host %HOST%; picks, by key, each record registered without at and ' +
    'expires, until in seconds past now, and handle where data/replies.json had it already. Paths are written with /.') -Cases {

    $u = [ordered]@{ provider = 'claude'; at = ($script:NvPhoneBoardMs - 30000); status = 'ok'; windows = @(
            [ordered]@{ label = '5h'; percent = 42; resetsAt = ($script:NvPhoneBoardMs + 3600000); limited = $false; severity = 'normal' }
            [ordered]@{ label = 'week'; percent = 100.0; resetsAt = (Get-NvPhoneBoardStamp 600); limited = $true; severity = 'high' }) }
    $old = [ordered]@{ provider = 'codex'; at = ($script:NvPhoneBoardMs - 700000); stale = $false; windows = @() }
    $noAt = [ordered]@{ provider = 'antigravity'; stale = $true; status = 'no login'; windows = $null }
    $long = ('a very long title that goes on ' * 5) + [char]0xD55C
    $rows = @(
        (Get-NvPhoneBoardRow 'busy-1' 'busy' ([ordered]@{ title = $long; quiet = [ordered]@{ since = ($script:NvPhoneBoardMs - 300000) }; mode = 'bypassPermissions'; prompt = ("`n  run   the`ttests " + ('x' * 130)) }))
        (Get-NvPhoneBoardRow 'idle-1' 'idle' ([ordered]@{ unread = $true; mode = 'plan'; where = 'console' }))
        (Get-NvPhoneBoardRow 'wait-1' 'waiting' ([ordered]@{ detail = 'permission to run a command'; where = 'terminal' }))
        (Get-NvPhoneBoardRow 'abcdef12-3456-7890-abcd-ef1234567890' 'idle' ([ordered]@{ cwd = '%ROOT%/Work2'; project = 'Work2' }))
        (Get-NvPhoneBoardRow 'codex-1' 'idle' ([ordered]@{ provider = 'codex' }))
        (Get-NvPhoneBoardRow 'task-1' 'idle' ([ordered]@{ kind = 'task'; cwd = '%ROOT%/tasks' }))
        (Get-NvPhoneBoardRow 'cut-1' 'cutoff' ([ordered]@{ kind = 'cutoff'; status = 'cutoff'; detail = 'limit reached'; auto = [ordered]@{ cutWhy = 'limit'; long = 'continues at 13:00' }; path = '%ROOT%/claude/projects/x/cut-1.jsonl' }))
        (Get-NvPhoneBoardRow 'cut-2' 'cutoff' ([ordered]@{ kind = 'cutoff'; status = 'cutoff'; detail = '529 overloaded' }))
        [ordered]@{ kind = 'job'; key = 'j:20261015-100000-0002'; sessionId = 'idle-1'; quiet = [ordered]@{ since = ($script:NvPhoneBoardMs - 120000) }; cwd = '%ROOT%/work' }
    )
    $recent = @(
        [ordered]@{ kind = 'recent'; sessionId = 'rec-1'; title = 'an old chat'; cwd = '%ROOT%/work'; project = 'work'; since = ($script:NvPhoneBoardMs - 7200000); where = '' }
        [ordered]@{ kind = 'recent'; sessionId = 'rec-2'; title = ''; cwd = '%ROOT%/gone'; project = 'gone'; since = (Get-NvPhoneBoardStamp (-200)); mode = 'acceptEdits' }
    )
    $header = [ordered]@{ header = [ordered]@{ usage = @($u, $old, $noAt) }; recent = $recent; ui = [ordered]@{ windows = @(
                [ordered]@{ cwd = '%ROOT%/work/' }, [ordered]@{ cwd = '%ROOT%/Other' }, [ordered]@{ cwd = ' ' }) } }
    $mode = '{"type":"user","permissionMode":"acceptEdits","message":{"role":"user","content":"hi"}}' + "`n"
    $files = @(
        (Get-NvPhoneBoardOverlay $rows $header)
        (Get-NvPhoneBoardFile 'claude/projects/%SLUG%/rec-1.jsonl' $mode)
        (Get-NvPhoneBoardFile 'claude/projects/x/cut-1.jsonl' $mode)
        (Get-NvPhoneBoardJob 1 'queued' ([ordered]@{ deferUntil = (Get-NvPhoneBoardStamp 90); mode = 'bypassPermissions'; sessionId = 'idle-1' }))
        (Get-NvPhoneBoardJob 2 'running' ([ordered]@{ modeAtQueue = 'plan' }))
        (Get-NvPhoneBoardJob 3 'needs-input' ([ordered]@{ sessionId = 'busy-1' }))
        (Get-NvPhoneBoardJob 4 'failed' ([ordered]@{ endedAt = (Get-NvPhoneBoardStamp (-60)); sessionId = 'cut-1'; path = '%ROOT%/claude/projects/x/cut-1.jsonl' }))
        (Get-NvPhoneBoardJob 5 'failed' ([ordered]@{ endedAt = (Get-NvPhoneBoardStamp (-900)) }))
        (Get-NvPhoneBoardJob 6 'done' ([ordered]@{ endedAt = (Get-NvPhoneBoardStamp (-10)) }))
        (Get-NvPhoneBoardJob 7 'queued' ([ordered]@{ provider = 'codex'; sessionId = 'cx-1'; cwd = ''; path = '%ROOT%/claude/projects/x/cut-1.jsonl' }))
        (Get-NvPhoneBoardJob 8 'queued' ([ordered]@{ provider = 'codex'; sessionId = ''; sandbox = 'danger-full-access' }))
        (Get-NvPhoneBoardFile 'data/state.json' ([ordered]@{ blocked = [ordered]@{ codex = [ordered]@{ until = (Get-NvPhoneBoardStamp 200); type = 'limit'; source = 'probe' } } }))
        (Get-NvPhoneBoardFile 'data/console-state.json' ([ordered]@{ folders = @('%ROOT%/console/', '%ROOT%/nowhere', '%ROOT%/WORK', ('%ROOT%/' + [char]0xD55C + 'dir'), '\\nv-server\share\proj', '') }))
    )
    New-NvPhoneBoardCase 'every kind of row' $files @('Work2', 'console', ([string][char]0xD55C + 'dir'), 'tasks')

    New-NvPhoneBoardCase 'no rows at all' (Get-NvPhoneBoardOverlay @())

    $many = @(
        for ($i = 0; $i -lt 27; $i++) { Get-NvPhoneBoardRow "o-$i" 'idle' }
        for ($i = 0; $i -lt 12; $i++) { Get-NvPhoneBoardRow "c-$i" 'cutoff' ([ordered]@{ kind = 'cutoff'; status = 'cutoff'; detail = '' }) }
    )
    $rec = @(for ($i = 0; $i -lt 17; $i++) { [ordered]@{ kind = 'recent'; sessionId = "r-$i"; title = 't'; cwd = "%ROOT%/f/$i"; project = "$i"; since = $script:NvPhoneBoardMs } })
    $files = @((Get-NvPhoneBoardOverlay $many ([ordered]@{ recent = $rec }))) + @(for ($i = 1; $i -le 32; $i++) { Get-NvPhoneBoardJob $i 'queued' })
    New-NvPhoneBoardCase 'more than the lists hold' $files @(for ($i = 0; $i -lt 17; $i++) { "f/$i" })

    $tomb = "$(Get-NvPhoneBoardStamp (-1))`t%ROOT%/claude/projects/x/idle-1.jsonl`r`n$(Get-NvPhoneBoardStamp (-5))`t%ROOT%/claude/projects/x/idle-2.jsonl`r`n$(Get-NvPhoneBoardStamp 0)`t%ROOT%/claude/projects/x/rec-1.jsonl`r`n"
    $files = @(
        (Get-NvPhoneBoardOverlay @((Get-NvPhoneBoardRow 'idle-1' 'idle'), (Get-NvPhoneBoardRow 'idle-2' 'idle')) ([ordered]@{ recent = @([ordered]@{ kind = 'recent'; sessionId = 'rec-1'; cwd = '%ROOT%/work' }) }))
        (Get-NvPhoneBoardFile 'data/rewritten.txt' $tomb)
    )
    New-NvPhoneBoardCase 'chats just archived are off the board' $files

    $q = '[{"question":"Which colour should the button be in the dark theme?","header":"","multiSelect":false,"options":[{"label":"Red","description":"warm"},{"label":"Blue","description":"cool"}]}]'
    $pend = '{"type":"assistant","isSidechain":false,"uuid":"a1","timestamp":"2026-10-15T11:59:00.000Z","sessionId":"ask-1","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_abcdefghijklmnop","name":"AskUserQuestion","input":{"questions":' + $q + '}}]}}' + "`n"
    $req = [ordered]@{ rid = 'abcdefgh23'; session = 'ask-2'; until = (Get-NvPhoneBoardStamp 30); state = 'open'; questionsRaw = $q; toolUseId = 'toolu_abcdefghijklmnop' }
    $files = @(
        (Get-NvPhoneBoardOverlay @((Get-NvPhoneBoardRow 'ask-1' 'waiting' ([ordered]@{ detail = 'a question' })), (Get-NvPhoneBoardRow 'ask-2' 'busy' ([ordered]@{ quiet = [ordered]@{ since = $script:NvPhoneBoardMs } }))))
        (Get-NvPhoneBoardFile 'claude/projects/%SLUG%/ask-1.jsonl' $pend)
        (Get-NvPhoneBoardFile 'claude/projects/x/ask-2.jsonl' $pend.Replace('"ask-1"', '"ask-2"'))
        (Get-NvPhoneBoardFile 'data/ask/abcdefgh23.req.json' $req)
    )
    New-NvPhoneBoardCase 'a question a chat waits on' $files

    $expired = [ordered]@{ kind = 'chat'; sessionId = 'idle-2'; provider = 'claude'; cwd = '%ROOT%/work'; title = 'x'; at = (Get-NvPhoneBoardStamp (-900)); expires = (Get-NvPhoneBoardStamp (-1)) }
    $kept = [ordered]@{ kind = 'chat'; sessionId = 'IDLE-1'; provider = 'claude'; cwd = '%ROOT%/old'; title = 'old'; at = (Get-NvPhoneBoardStamp (-60)); expires = (Get-NvPhoneBoardStamp 60) }
    $folder = [ordered]@{ kind = 'folder'; cwd = '%ROOT%/WORK/'; title = 'WORK'; at = (Get-NvPhoneBoardStamp (-60)); expires = (Get-NvPhoneBoardStamp 60) }
    $state = [ordered]@{ lastId = 'MsG0'; alerts = [ordered]@{}; seen = [ordered]@{}; picks = [ordered]@{ keptaa = $kept; expire = $expired; folder = $folder }; compose = @()
        openUntil = (Get-NvPhoneBoardStamp 45); standing = $true; down = [ordered]@{ day = '2026-10-15'; full = 3; other = 5 } }
    $files = @(
        (Get-NvPhoneBoardOverlay @((Get-NvPhoneBoardRow 'idle-1' 'idle' ([ordered]@{ path = '%ROOT%/claude/projects/x/idle-1.jsonl' })), (Get-NvPhoneBoardRow 'idle-2' 'idle')))
        (Get-NvPhoneBoardFile 'claude/projects/%SLUG%/idle-1.jsonl' $mode)
        (Get-NvPhoneBoardFile 'data/replies.json' $state)
    )
    $cfg = [ordered]@{ reply = [ordered]@{ on = $true; listen = 'always'; tunnel = 'my-pc'; downPerDay = 20; hours = 2; compose = $false }; maxMode = 'auto'; newMode = 'bypassPermissions'; overlay = [ordered]@{ theme = 'Dark' } }
    New-NvPhoneBoardCase 'handles kept, expired and new, and the header' $files @() $cfg

    $theme = [ordered]@{ kind = 'hc-light'; colors = [ordered]@{ background = '#fff'; foreground = '#000000'; surface = 'red'; accent = '#12345678'; input = '#12345' } }
    $vs = [ordered]@{ reply = [ordered]@{ on = $true; tunnel = 'no/slash' } }
    foreach ($t in @(
            , @('a theme read from VS Code', $theme)
            , @('a theme with no foreground', ([ordered]@{ kind = 'vscode-dark'; colors = [ordered]@{ background = '#000' } }))
            , @('a theme file that is a list', '[{"kind":"light"}]')
            , @('a theme file that is not JSON', '{nope')
            , @('a theme file too big', ('{"kind":"light","x":"' + ('y' * 70000) + '"}')))) {
        New-NvPhoneBoardCase $t[0] @((Get-NvPhoneBoardOverlay @()), (Get-NvPhoneBoardFile 'data/vscode-theme.json' $t[1])) @() $vs
    }
    New-NvPhoneBoardCase 'an overlay setting that is no number leaves no look' (Get-NvPhoneBoardOverlay @()) @() ([ordered]@{ reply = [ordered]@{ on = $true }; overlay = [ordered]@{ width = 'wide' } })
} -Expect {
    param($In, $Name)
    return (Invoke-NvPhoneBoard $In)
}
