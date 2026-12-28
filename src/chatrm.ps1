# Cyberdeck Mk.5, src/chatrm.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region search and delete -----------------------------------------------------

function Get-ChatProjectScope {
    # What "this project" means to each tool. Claude names its project folder
    # after the whole path with every non-alphanumeric turned into a dash.
    # Codex records the whole folder too, as each rollout's cwd, and the index
    # keeps it as the row's Cwd. Copilot reaches the index as its workspace
    # folder's leaf name only, as does a Codex row indexed before Cwd was kept.
    param([string]$Path = $PWD.Path)
    $full = $Path.TrimEnd('\', '/')
    [pscustomobject]@{
        Slug   = Get-ChatSlug $full
        Leaf   = Split-Path $full -Leaf
        # from $Path, not $full: D: alone is the drive's current folder. In a
        # share $PWD.Path is 'Microsoft.PowerShell.Core\FileSystem::\\host\x',
        # which GetFullPath refuses - and a rollout's cwd is \\host\x
        Folder = Get-ChatqFolderKey ($Path -replace '^[^:]+::', '')
    }
}

# Deferred: DEFERRED.md "Copilot chats scoped by the folder's leaf name"
function Test-ChatInProject {
    # Exact, never a prefix. Sibling repos nest - the slug for D:\src\app is a
    # prefix of the one for D:\src\app-Mobile - so -like or StartsWith
    # would quietly drag the neighbour in, which is the bug this exists to fix.
    # -eq, not -ceq: the drive letter's case varies between tools.
    # The leaf is the loosest test - D:\a\app and D:\b\app share it - so a
    # Codex, Gemini CLI or Antigravity row is held to its whole folder whenever the index has it.
    param($Row, $Scope)
    if (-not $Row.Group) { return $false }
    if ($Row.Provider -eq 'claude') { return $Row.Group -eq $Scope.Slug }
    $cwd = Get-ChatField $Row 'Cwd'
    if ($Row.Provider -in 'codex', 'gemini', 'antigravity', 'copilotcli' -and $cwd) { return (Get-ChatqFolderKey $cwd) -eq $Scope.Folder }
    return $Row.Group -eq $Scope.Leaf
}

function Select-ChatInProject {
    # Narrow rows to the project being stood in. Returns them untouched when
    # this directory is not a project any tool knows - otherwise running from
    # anywhere else would match nothing at all.
    # -Cwd for the background watcher, whose own folder is your home folder,
    # not the job's
    param([object[]]$Rows, [switch]$AllProjects, [string]$Cwd = $PWD.Path)
    if ($AllProjects -or -not $Rows) { return $Rows }
    $scope = Get-ChatProjectScope $Cwd
    $mine = @($Rows | Where-Object { Test-ChatInProject $_ $scope })
    if ($mine) { return $mine }
    return $Rows
}

function Find-ChatSessions {
    param(
        [string]$Needle,
        [string[]]$Provider,
        [switch]$Deep,
        [switch]$All,
        [switch]$AllProjects,
        [switch]$TitleOnly
    )
    # match against the index; only matches are turned back into file objects
    $rows = Select-ChatInProject @(Sync-ChatIndex -Provider $Provider) -AllProjects:$AllProjects
    foreach ($row in $rows) {
        if ($row.Hidden -and -not $All) { continue }
        $hit = if ($Deep) {
            Select-String -Path $row.Path -SimpleMatch -Pattern $Needle -Quiet -EA SilentlyContinue
        }
        elseif ($TitleOnly) {
            # literal, not -like: a completed title may contain [ ] ? or *
            $row.Title.IndexOf($Needle, [StringComparison]::OrdinalIgnoreCase) -ge 0
        }
        else {
            ($row.Title -like "*$Needle*") -or
            [bool](@($row.First) + @($row.Last) | Where-Object { $_ -like "*$Needle*" })
        }
        if (-not $hit) { continue }
        $file = try { Get-Item -LiteralPath $row.Path -EA Stop } catch { continue }
        [pscustomobject]@{
            Provider = $row.Provider
            File     = $file
            Record   = [pscustomobject]@{
                Id          = $row.Id
                Title       = $row.Title
                TitleSource = $row.Titled
                Group       = $row.Group
                Hidden      = $row.Hidden
                When        = [datetime]::Parse($row.When, [System.Globalization.CultureInfo]::InvariantCulture,
                    [System.Globalization.DateTimeStyles]::RoundtripKind)
                First       = @($row.First)
                Last        = @($row.Last)
            }
        }
    }
}

function chatfind {
    <#
    .SYNOPSIS
    Find local AI chat transcripts by title or message text.
    .DESCRIPTION
    Searches Claude Code, Copilot Chat, Codex, Gemini CLI and Antigravity CLI transcripts on this machine and
    returns one object per match, so results can be piped. Also refreshes the
    index that makes chatrm's tab completion instant.
    .PARAMETER Text
    Text to look for in the chat title and the first/last user messages.
    .PARAMETER Provider
    Limit the search: claude, copilot, codex, gemini, antigravity, copilotcli. Defaults to all of them.
    .PARAMETER Deep
    Match anywhere in the transcript rather than title and previews. Slower.
    .PARAMETER All
    Include subagent / workflow transcripts, which are hidden by default.
    .PARAMETER AllProjects
    Search every project rather than the one this directory belongs to.
    .EXAMPLE
    chatfind "brownout"
    .EXAMPLE
    chatfind gitignore -Provider copilot | Select-Object Title, Id, Age
    .LINK
    chatrm
    #>
    param(
        [Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Text,
        [string[]]$Provider,
        [switch]$Deep,
        [switch]$All,
        [switch]$AllProjects
    )
    Set-StrictMode -Off

    $needle = $Text -join ' '
    if (-not $needle) { Write-Error 'usage: chatfind "text" [-Provider claude,copilot,codex,gemini,antigravity,copilotcli] [-Deep] [-All] [-AllProjects]'; return }
    # emits objects, not formatted text, so results stay pipeable
    Find-ChatSessions -Needle $needle -Provider $Provider -Deep:$Deep -All:$All -AllProjects:$AllProjects | ForEach-Object {
        $r = $_.Record
        [pscustomobject]@{
            Title    = $r.Title
            Titled   = $r.TitleSource
            Provider = $_.Provider
            Id       = $r.Id
            Group    = $r.Group
            Age      = Get-ChatAge $r.When
            LastAt   = $r.When.ToString('yyyy-MM-dd HH:mm')
            Touched  = Get-ChatAge $_.File.LastWriteTime   # mtime, as the GUIs show it
            MB       = [math]::Round($_.File.Length / 1MB, 2)
            First    = Format-ChatMessages $r.First
            Recent   = if (($r.First -join "`n") -eq ($r.Last -join "`n")) { '(same)' } else { Format-ChatMessages $r.Last }
        }
    }
}

function ConvertTo-ChatDigestSince {
    # -Since as a time: 12h, 1d, 90m (a bare number is minutes), or a clock
    # time like 09:00 - today's, or yesterday's while it is still ahead.
    # $null when it is none of those or reaches back no time at all.
    # ConvertFrom-ChatqWhen looks forward, so its answer is turned round:
    # -In by the span, -At by the day it rolled to (today ahead, tomorrow once
    # past). Pure but for the clock.
    param([string]$Text)
    try {
        $t = ([string]$Text).Trim()
        if ($t -match '^\d{1,2}:\d{2}$') { return (ConvertFrom-ChatqWhen -At $t).AddDays(-1) }
        $span = (ConvertFrom-ChatqWhen -In $t) - (Get-Date)
        if ($span.TotalSeconds -lt 1) { return $null }
        return (Get-Date) - $span
    }
    catch { return $null }
}

function Get-ChatDigestJobs {
    # What data/logs/jobs.log says of each job that moved since -Since: one
    # record per job, with the last state it reached, when, and the chat it
    # was for. A number is reused once its job is gone, so a "queued (kind)"
    # line, which Register-ChatqJob writes once per job, opens a new record;
    # a watcher's requeue ("queued - limited mid-run, ...") always has a why
    # and stays in the record it was. Only the log's last 256 KB is read - a day of lines
    # is a few KB, and a log past 1 MB is rolled to jobs.log.1. A line names
    # the job by number and title; the job's file, while it is there, says
    # which chat (Sid), else the title stands for it.
    param([datetime]$Since)
    $log = Join-Path $script:ChatqLogDir 'jobs.log'
    if (-not (Test-Path -LiteralPath $log)) { return @() }
    $text = try {
        $fs = Open-ChatRead $log
        try {
            $n = [int][Math]::Min($fs.Length, 262144)
            $t = Read-ChatTextAt $fs (-$n) $n ([System.IO.SeekOrigin]::End)
            # a tail begins in the middle of a line
            if ($fs.Length -gt $n) { $t = $t.Substring([Math]::Max(0, $t.IndexOf("`n") + 1)) }
            $t
        }
        finally { $fs.Dispose() }
    }
    catch { return @() }
    $dot = [regex]::Escape($script:ChatqDot)
    $rx = [regex]"^(\S+)  #(\d+) (queued|running|done|failed|needs-input|skipped)(?: \([^)]*\))?(?: - (.*?))? $dot (.*)$"
    $open = @{}
    $out = [System.Collections.Generic.List[object]]::new()
    foreach ($line in ($text -split "`n")) {
        $m = $rx.Match($line.TrimEnd("`r"))
        if (-not $m.Success) { continue }
        $at = ConvertTo-ChatqDate $m.Groups[1].Value
        if (-not $at) { continue }
        $key = "$([int]$m.Groups[2].Value)|$($m.Groups[5].Value)"
        $ev = $open[$key]
        if (-not $ev -or ($m.Groups[3].Value -eq 'queued' -and -not $m.Groups[4].Success)) {
            $ev = [pscustomobject]@{ Seq = [int]$m.Groups[2].Value; Title = $m.Groups[5].Value; State = ''; Why = ''; At = $at; Sid = $null }
            $open[$key] = $ev
            $out.Add($ev)
        }
        $ev.State = $m.Groups[3].Value
        $ev.Why = $m.Groups[4].Value
        $ev.At = $at
    }
    $recent = @($out | Where-Object { $_.At -ge $Since })
    if (-not $recent) { return @() }
    $sid = @{}
    foreach ($j in @(Get-ChatqJobs)) { $sid["$([int]$j.seq)|$($j.title)"] = [string]$j.sessionId }
    foreach ($ev in $recent) { $ev.Sid = $sid["$($ev.Seq)|$($ev.Title)"] }
    return $recent
}

function Get-ChatDigestLeaf {
    # The folder name a chat is shown under. A Codex row keeps its folder; a
    # Claude one only the slug, which cannot give a name back (every dash is
    # a dash or a separator), so its transcript's last 64 KB names the cwd it
    # was filed under; Copilot's group already is a folder name.
    param($Row)
    $cwd = [string](Get-ChatField $Row 'Cwd')
    if (-not $cwd -and $Row.Provider -eq 'claude') {
        try {
            $fs = Open-ChatRead $Row.Path
            try {
                $n = [int][Math]::Min($fs.Length, 65536)
                $tail = Read-ChatTextAt $fs (-$n) $n ([System.IO.SeekOrigin]::End)
            }
            finally { $fs.Dispose() }
            # d:\ and D:\ both turn up for one folder; the one whose slug is
            # the group's is the one Claude filed the chat under
            $all = @(Get-ChatCwds $tail)
            $pick = @($all | Where-Object { (Get-ChatSlug $_) -eq $Row.Group })
            if (-not $pick) { $pick = $all }
            $cwd = [string]($pick | Select-Object -Last 1)
        }
        catch {}
    }
    if ($cwd) { return (Split-Path $cwd.TrimEnd('\', '/') -Leaf) }
    return [string]$Row.Group
}

function Get-ChatDigest {
    # The chats that did anything since -Since, newest first, at most -Max of
    # them with their detail; Total counts them all. A chat's last prompt
    # comes from the index (the previews it keeps of each transcript's tail),
    # so only a chat shown is opened, for its folder. -Live: the sessions
    # Get-ChatqLiveSessions gives, for tests; left out, the registry's.
    param([datetime]$Since, [string[]]$Provider, [switch]$AllProjects, [int]$Max = 8, $Live)
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $rows = @(Select-ChatInProject @(Sync-ChatIndex -Provider $Provider) -AllProjects:$AllProjects)
    # When is the last record's time, not the file's: Claude also writes a
    # transcript as a chat is merely opened, which did nothing
    $hits = @(@(foreach ($r in $rows) {
                if ($r.Hidden) { continue }
                $w = [datetime]::Parse($r.When, $inv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
                if ($w -ge $Since) { [pscustomobject]@{ Row = $r; When = $w } }
            }) | Sort-Object When -Descending)
    if (-not $PSBoundParameters.ContainsKey('Live')) { $Live = try { @(Get-ChatqLiveSessions $script:ChatClaudeHome -RegistryOnly) } catch { @() } }
    $status = @{}
    foreach ($e in @($Live)) { if ($e.SessionId) { $status[[string]$e.SessionId] = [string]$e.Status } }
    $jobs = @(Get-ChatDigestJobs $Since)
    $items = foreach ($h in @($hits | Select-Object -First $Max)) {
        $r = $h.Row
        $mine = @($jobs | Where-Object { ($_.Sid -and $_.Sid -eq $r.Id) -or (-not $_.Sid -and $_.Title -eq $r.Title) } | Sort-Object At)
        $queue = foreach ($ev in $mine) {
            $at = if ($ev.At.Date -eq (Get-Date).Date) { $ev.At.ToString('HH:mm') } else { $ev.At.ToString('MM-dd HH:mm') }
            $why = if ($ev.Why -and $ev.State -in 'failed', 'needs-input', 'skipped') { " ($(Format-ChatTitle $ev.Why 40))" }
            "#$($ev.Seq) $($ev.State) $at$why"
        }
        [pscustomobject]@{
            Provider = $r.Provider
            Id       = $r.Id
            Title    = $r.Title
            Leaf     = Get-ChatDigestLeaf $r
            When     = $h.When
            State    = switch ($status[[string]$r.Id]) { 'busy' { 'working' } 'waiting' { 'waits on you' } default { 'idle' } }
            Prompt   = [string]@($r.Last)[-1]
            Queue    = @($queue)
        }
    }
    return [pscustomobject]@{ Total = $hits.Count; Items = @($items) }
}

function chatdigest {
    <#
    .SYNOPSIS
    What each chat did since a time, in one screen.
    .DESCRIPTION
    Lists the chats that did anything since then, newest first: how long ago,
    the project, the title and whether it is working, waits on you or is
    idle; under it the last prompt typed, and - for a chat the queue sent
    to - what data/logs/jobs.log says its jobs did. Reads each transcript's
    tail only, through the index.
    .PARAMETER Since
    How far back: 12h, 1d (the default), 90m, or a time of day like 09:00 -
    today's, or yesterday's while it is still ahead.
    .PARAMETER Provider
    Limit it: claude, copilot, codex, gemini, antigravity, copilotcli. Defaults to all of them.
    .PARAMETER AllProjects
    Every project rather than the one this directory belongs to.
    .EXAMPLE
    chatdigest
    .EXAMPLE
    chatdigest -Since 12h -AllProjects
    .LINK
    chatfind
    #>
    param(
        [Parameter(Position = 0)][string]$Since = '1d',
        [string[]]$Provider,
        [switch]$AllProjects
    )
    Set-StrictMode -Off

    $from = ConvertTo-ChatDigestSince $Since
    if (-not $from) { Write-Host "  -Since '$Since': use 1d, 12h, 90m or a time like 09:00" -ForegroundColor Yellow; return }
    $max = 8   # one screen: three lines each
    $d = Get-ChatDigest -Since $from -Provider $Provider -AllProjects:$AllProjects -Max $max
    $at = if ($from.Date -eq (Get-Date).Date) { $from.ToString('HH:mm') } else { $from.ToString('MM-dd HH:mm') }
    Write-Host ''
    Write-Host "  since $at  $($script:ChatqDot)  $($d.Total) chat$(if ($d.Total -ne 1) { 's' })" -ForegroundColor Cyan
    $width = try { [Math]::Max(40, $Host.UI.RawUI.WindowSize.Width - 1) } catch { 100 }
    $pad = '        '
    foreach ($c in $d.Items) {
        # 2 + age 4 + 2 + folder 16 + 2 + title + 2 + state 12
        $title = Format-ChatCell $c.Title ($width - 40)
        Write-Host ('  {0,-4}  ' -f (Get-ChatAge $c.When)) -NoNewline -ForegroundColor DarkGray
        Write-Host "$(Format-ChatCell $c.Leaf 16)  $title  " -NoNewline
        $tone = switch ($c.State) { 'working' { 'Green' } 'waits on you' { 'Yellow' } default { 'DarkGray' } }
        Write-Host $c.State -ForegroundColor $tone
        if ($c.Prompt) { Write-Host "$($pad)last prompt: $(Format-ChatCell $c.Prompt ($width - $pad.Length - 13) -NoPad)" -ForegroundColor DarkGray }
        if ($c.Queue.Count) { Write-Host "$($pad)queue: $(Format-ChatCell ($c.Queue -join ', ') ($width - $pad.Length - 7) -NoPad)" -ForegroundColor DarkGray }
    }
    if ($d.Total -gt $d.Items.Count) { Write-Host "  + $($d.Total - $d.Items.Count) older - a shorter -Since shows fewer" -ForegroundColor DarkGray }
    Write-Host ''
}

function Get-ChatUsageHistory {
    # What the Claude transcripts say was spent, one row per local day - or per
    # project folder with -ByProject - in the last -Days days, today included:
    # Key, Input, Output, CacheWrite, CacheRead, Turns. Every assistant record
    # carries message.usage. Claude Code writes one message more than once (a
    # record per content block, a resumed chat's replay), so a message counts
    # once, the first time its message.id + requestId is met; one with neither
    # has nothing to match and counts as it stands. A turn is one such message;
    # the synthetic ones (limit and overload notices) spent nothing and are
    # left out. Subagent transcripts (<chat>/subagents/*.jsonl, isSidechain)
    # are real spend and are read, unlike in the chat list, which hides them.
    # Only files written since the window began are opened, a line at a time,
    # and a line dated well before it is dropped unparsed. Scoped as chatfind
    # is (Select-ChatInProject): this directory's project, or all of them when
    # this is none Claude knows. -Root, -Cwd and -Now are for the tests.
    param(
        [int]$Days = 7,
        [switch]$ByProject,
        [switch]$AllProjects,
        [string]$Cwd = $PWD.Path,
        [string]$Root = (Join-Path $script:ChatClaudeHome 'projects'),
        [datetime]$Now = (Get-Date)
    )
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $start = $Now.Date.AddDays(1 - [Math]::Max(1, $Days))
    # a record's UTC date can trail its local day by up to a day
    $floor = $start.AddDays(-1).ToString('yyyy-MM-dd', $inv)
    $dirs = @(Get-ChildItem -LiteralPath $Root -Directory -EA SilentlyContinue)
    if (-not $AllProjects -and $dirs) {
        $slug = (Get-ChatProjectScope $Cwd).Slug
        $mine = @($dirs | Where-Object { $_.Name -eq $slug })
        if ($mine) { $dirs = $mine }
    }
    $seen = [System.Collections.Generic.HashSet[string]]::new()
    $rows = @{}
    $leaves = @{}
    foreach ($dir in $dirs) {
        $leaf = $null
        foreach ($file in @(Get-ChildItem -LiteralPath $dir.FullName -Filter *.jsonl -File -Recurse -EA SilentlyContinue |
                    Where-Object { $_.LastWriteTime -ge $start })) {
            try {
                $fs = Open-ChatRead $file.FullName
                $sr = [System.IO.StreamReader]::new($fs, [System.Text.Encoding]::UTF8)
            }
            catch { continue }   # can vanish mid-scan
            try {
                while ($null -ne ($line = $sr.ReadLine())) {
                    if (-not $leaf -and $ByProject) {
                        # the slug cannot give the folder's name back; a record's cwd does
                        $cm = [regex]::Match($line, '"cwd":"((?:[^"\\]|\\.)*)"')
                        if ($cm.Success) { $leaf = Split-Path ($cm.Groups[1].Value.Replace('\\', '\').TrimEnd('\', '/')) -Leaf }
                    }
                    if (-not $line.Contains('"usage"') -or -not $line.Contains('"assistant"')) { continue }
                    $tm = [regex]::Match($line, '"timestamp":"(\d{4}-\d\d-\d\d)')
                    if ($tm.Success -and [string]::CompareOrdinal($tm.Groups[1].Value, $floor) -lt 0) { continue }
                    $o = try { $line | ConvertFrom-Json } catch { $null }
                    if (-not $o -and $line.Contains('"type":"assistant"')) {
                        # 5.1's parser throws on a tool input with keys that differ only by case;
                        # the record still spent tokens, so the figures are read off the text
                        $rx = { param($p) $m = [regex]::Matches($line, $p); if ($m.Count) { $m[$m.Count - 1].Groups[1].Value } }
                        $u = [pscustomobject]@{
                            input_tokens                = & $rx '"input_tokens":(\d+)'
                            output_tokens               = & $rx '"output_tokens":(\d+)'
                            cache_creation_input_tokens = & $rx '"cache_creation_input_tokens":(\d+)'
                            cache_read_input_tokens     = & $rx '"cache_read_input_tokens":(\d+)'
                        }
                        $o = [pscustomobject]@{ type = 'assistant'; requestId = & $rx '"requestId":"([^"]*)"'; timestamp = & $rx '"timestamp":"([^"]*)"'
                            message = [pscustomobject]@{ id = & $rx '"id":"(msg_[^"]*)"'; model = & $rx '"model":"([^"]*)"'; usage = $u } }
                    }
                    if (-not $o -or [string]$o.type -ne 'assistant' -or -not $o.message -or -not $o.message.usage) { continue }
                    if ([string]$o.message.model -eq '<synthetic>') { continue }
                    $ts = $o.timestamp
                    # 5.1 leaves an ISO stamp a string, pwsh makes it a date
                    $at = if ($ts -is [datetime]) { $ts.ToLocalTime() }
                    else { $d = [datetime]::MinValue; if ([datetime]::TryParse([string]$ts, $inv, [System.Globalization.DateTimeStyles]::RoundtripKind, [ref]$d)) { $d.ToLocalTime() } else { continue } }
                    if ($at -lt $start -or $at -ge $Now.Date.AddDays(1)) { continue }
                    $mid = [string]$o.message.id
                    $rid = [string]$o.requestId
                    if ($mid -or $rid) { if (-not $seen.Add("$mid|$rid")) { continue } }
                    $key = if ($ByProject) { $dir.Name } else { $at.ToString('yyyy-MM-dd', $inv) }
                    $row = $rows[$key]
                    if (-not $row) {
                        $row = [pscustomobject]@{ Key = $key; Input = [int64]0; Output = [int64]0; CacheWrite = [int64]0; CacheRead = [int64]0; Turns = 0 }
                        $rows[$key] = $row
                    }
                    $u = $o.message.usage
                    $row.Input += [int64]$u.input_tokens
                    $row.Output += [int64]$u.output_tokens
                    $row.CacheWrite += [int64]$u.cache_creation_input_tokens
                    $row.CacheRead += [int64]$u.cache_read_input_tokens
                    $row.Turns++
                }
            }
            finally { $sr.Dispose(); $fs.Dispose() }
        }
        $leaves[$dir.Name] = $leaf
    }
    if ($ByProject) {
        # kept by slug until now; two slugs of one folder name (D:\a\app and
        # D:\b\app) show as one line
        $by = @{}
        foreach ($r in @($rows.Values)) {
            $k = if ($leaves[$r.Key]) { $leaves[$r.Key] } else { $r.Key }
            $m = $by[$k]
            if (-not $m) { $r.Key = $k; $by[$k] = $r; continue }
            $m.Input += $r.Input; $m.Output += $r.Output; $m.CacheWrite += $r.CacheWrite; $m.CacheRead += $r.CacheRead; $m.Turns += $r.Turns
        }
        $rows = $by
    }
    $all = @($rows.Values)
    if ($ByProject) { return @($all | Sort-Object { $_.Input + $_.Output + $_.CacheWrite + $_.CacheRead } -Descending) }
    return @($all | Sort-Object Key)
}

function Format-ChatUsageCount {
    # 950, 12.3k, 123k, 4.1M: a count as it fits a column
    param([int64]$N)
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    if ($N -lt 1000) { return $N.ToString($inv) }
    if ($N -lt 99950) { return ($N / 1000.0).ToString('0.0', $inv) + 'k' }
    if ($N -lt 999500) { return ($N / 1000.0).ToString('0', $inv) + 'k' }
    if ($N -lt 99950000) { return ($N / 1000000.0).ToString('0.0', $inv) + 'M' }
    return ($N / 1000000.0).ToString('0', $inv) + 'M'
}

function chatusage {
    <#
    .SYNOPSIS
    Tokens and turns per day or per project, read from the transcripts.
    .DESCRIPTION
    Adds up what Claude Code's transcripts record for each reply - input and
    output tokens, the cache written and the cache read, and the turns (one
    per reply) - for each of the last days, with a total line. The way
    ccusage does, but from the transcripts this tool already reads. Subagent
    work is counted: it is real spend. A reply Claude Code wrote twice counts
    once. Days are your local days.
    There is no dollar cost: prices change, and a figure that was right when
    this was written is wrong a month on. Multiply by the price you pay.
    Claude only for now: Codex rollouts carry token counts too, but this
    does not read them yet.
    .PARAMETER Days
    How many days back, today included. 7 by default.
    .PARAMETER ByProject
    One line per project folder instead of per day - most useful with
    -AllProjects.
    .PARAMETER AllProjects
    Every project rather than the one this directory belongs to.
    .PARAMETER Provider
    claude (the default) or codex; codex has no figures yet and says so.
    .EXAMPLE
    chatusage
    .EXAMPLE
    chatusage -Days 30 -ByProject -AllProjects
    .LINK
    chatdigest
    #>
    param(
        [ValidateRange(1, 3650)][int]$Days = 7,
        [switch]$ByProject,
        [switch]$AllProjects,
        [ValidateSet('claude', 'codex')][string[]]$Provider
    )
    Set-StrictMode -Off

    Write-Host ''
    if ($Provider -and $Provider -notcontains 'claude') {
        Write-Host '  Codex rollouts are not read for token counts yet; only Claude is' -ForegroundColor Yellow
        Write-Host ''
        return
    }
    $rows = @(Get-ChatUsageHistory -Days $Days -ByProject:$ByProject -AllProjects:$AllProjects)
    $what = if ($ByProject) { 'project' } else { 'date' }
    Write-Host "  last $Days day$(if ($Days -ne 1) { 's' })  $($script:ChatqDot)  Claude  $($script:ChatqDot)  tokens, no cost" -ForegroundColor Cyan
    if (-not $rows) {
        Write-Host '  nothing recorded in that time' -ForegroundColor DarkGray
        Write-Host ''
        return
    }
    $w = if ($ByProject) { [Math]::Min(30, [Math]::Max(7, ($rows | ForEach-Object { $_.Key.Length } | Measure-Object -Maximum).Maximum)) } else { 10 }
    $line = { param($k, $i, $o, $cw, $cr, $t) '  {0}  {1,8}  {2,8}  {3,10}  {4,10}  {5,6}' -f $k, $i, $o, $cw, $cr, $t }
    Write-Host (& $line $what.PadRight($w) 'input' 'output' 'cache write' 'cache read' 'turns') -ForegroundColor DarkGray
    $sum = [pscustomobject]@{ Input = [int64]0; Output = [int64]0; CacheWrite = [int64]0; CacheRead = [int64]0; Turns = 0 }
    foreach ($r in $rows) {
        Write-Host (& $line (Format-ChatCell $r.Key $w) (Format-ChatUsageCount $r.Input) (Format-ChatUsageCount $r.Output) `
            (Format-ChatUsageCount $r.CacheWrite) (Format-ChatUsageCount $r.CacheRead) $r.Turns)
        $sum.Input += $r.Input; $sum.Output += $r.Output; $sum.CacheWrite += $r.CacheWrite; $sum.CacheRead += $r.CacheRead; $sum.Turns += $r.Turns
    }
    Write-Host (& $line 'total'.PadRight($w) (Format-ChatUsageCount $sum.Input) (Format-ChatUsageCount $sum.Output) `
        (Format-ChatUsageCount $sum.CacheWrite) (Format-ChatUsageCount $sum.CacheRead) $sum.Turns) -ForegroundColor Cyan
    Write-Host ''
}

function Read-ChatCacheUsage {
    # What a Claude transcript says about its prompt cache: the time and token
    # counts of its last reply, when the request that brought that reply was
    # sent (Sent; the reply's own time when the tail holds no record of it),
    # and whether any reply in the tail wrote the
    # 1 h cache - a chat that did keeps that TTL while later replies only
    # read it, however many tool calls come after. Only the last 512 KB is
    # read. $null when that holds no
    # reply. The synthetic ones (limit and overload notices) and a subagent's
    # are left out: neither touched this chat's cache.
    param([string]$Path)
    Set-StrictMode -Off
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    try {
        $fs = Open-ChatRead $Path
        try {
            $n = [int][Math]::Min($fs.Length, 524288)
            $whole = ($n -ge $fs.Length)
            $text = Read-ChatTextAt $fs (-$n) $n ([System.IO.SeekOrigin]::End)
        }
        finally { $fs.Dispose() }
    }
    catch { return $null }   # can vanish mid-scan
    $lines = @($text -split "`n")
    # the first line of a tail starts mid-record
    if (-not $whole) { $lines = if ($lines.Count -gt 1) { @($lines[1..($lines.Count - 1)]) } else { @() } }
    $last = $null
    $sent = $null
    $metSent = $false
    $wrote1h = $false
    for ($i = $lines.Count - 1; $i -ge 0; $i--) {
        $line = $lines[$i]
        if ($last -and -not $metSent -and $line.Contains('"type":"user"') -and -not $line.Contains('"role":"assistant"') -and
            -not $line.Contains('"isSidechain":true')) {
            # the prompt or tool result just before the last reply sent its
            # request, and the cache was read then, not when the reply was
            # written - a long answer is minutes later. A retry after an error
            # sent it later still, so this errs toward cold. Over 5006 replies
            # of real chats the request went out 4 s before the reply's record
            # at the median, 14 s at the 90th percentile, over a minute for
            # 0.7%
            $metSent = $true
            $m = [regex]::Match($line, '"timestamp":"([^"]*)"')
            $d = [datetime]::MinValue
            if ($m.Success -and [datetime]::TryParse($m.Groups[1].Value, $inv, [System.Globalization.DateTimeStyles]::RoundtripKind, [ref]$d)) { $sent = $d.ToLocalTime() }
            if ($wrote1h) { break }
            continue
        }
        if (-not $line.Contains('"usage"') -or -not $line.Contains('"type":"assistant"')) { continue }
        if ($line.Contains('"isSidechain":true') -or $line.Contains('"model":"<synthetic>"')) { continue }
        if ($last) {
            # the rest of the tail only answers whether the 1 h cache was written;
            # a text match, so a long run of replies is not parsed one by one
            if ($line -match '"ephemeral_1h_input_tokens":\s*[1-9]') { $wrote1h = $true; if ($metSent) { break } }
            continue
        }
        $o = try { $line | ConvertFrom-Json } catch { $null }
        $at = $null
        if ($o -and $o.message -and $o.message.usage) {
            $u = $o.message.usage
            $ts = $o.timestamp
            # 5.1 leaves an ISO stamp a string, pwsh makes it a date
            if ($ts -is [datetime]) { $at = $ts.ToLocalTime() }
            else { $d = [datetime]::MinValue; if ([datetime]::TryParse([string]$ts, $inv, [System.Globalization.DateTimeStyles]::RoundtripKind, [ref]$d)) { $at = $d.ToLocalTime() } }
            $made = [int64]$u.cache_creation_input_tokens
            $read = [int64]$u.cache_read_input_tokens
            $h1 = if ($u.cache_creation) { [int64]$u.cache_creation.ephemeral_1h_input_tokens } else { [int64]0 }
        }
        elseif (-not $o) {
            # 5.1's parser throws on a tool input with keys that differ only by
            # case; the figures are read off the text, the last of each
            $rx = { param($p) $m = [regex]::Matches($line, $p); if ($m.Count) { $m[$m.Count - 1].Groups[1].Value } else { '0' } }
            $ts = & $rx '"timestamp":"([^"]*)"'
            $d = [datetime]::MinValue
            if ([datetime]::TryParse($ts, $inv, [System.Globalization.DateTimeStyles]::RoundtripKind, [ref]$d)) { $at = $d.ToLocalTime() }
            $made = [int64](& $rx '"cache_creation_input_tokens":(\d+)')
            $read = [int64](& $rx '"cache_read_input_tokens":(\d+)')
            $h1 = [int64](& $rx '"ephemeral_1h_input_tokens":(\d+)')
        }
        if (-not $at) { continue }
        if ($h1 -gt 0) { $wrote1h = $true }
        # the first reply met going backwards is the last one written
        $last = [pscustomobject]@{ At = $at; Read = $read; Written = $made }
    }
    if (-not $last) { return $null }
    $last | Add-Member -NotePropertyName Sent -NotePropertyValue $(if ($sent) { $sent } else { $last.At })
    $last | Add-Member -NotePropertyName Wrote1h -NotePropertyValue $wrote1h -PassThru
}

function Get-ChatCacheState {
    # Where each recent Claude chat stands with its prompt cache, soonest to
    # expire first: working now (State busy), then warm, then cold. The cache
    # runs out its TTL after the request that brought the last reply - 1 h
    # when that reply or a recent one wrote the 1 h cache, 5 min otherwise -
    # and every request that reads it starts the clock again, so a chat at
    # work is never counted down. State
    # is busy, warm or cold. CachedTokens is what the last reply read plus
    # wrote, i.e. what a cold resume sends again (a chat cold for over an
    # hour is not opened: $null). Chats of the last -Hours hours, this
    # project's unless -AllProjects, scoped as chatfind is. The time is
    # Get-ChatqNow. -Live: the sessions Get-ChatqLiveSessions gives, for the
    # tests; left out, the registry's. For chatcache, and a GUI later.
    param([switch]$AllProjects, [string]$Cwd = $PWD.Path, [int]$Hours = 24, $Live)
    Set-StrictMode -Off
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $now = Get-ChatqNow
    $rows = @(Select-ChatInProject @(Sync-ChatIndex -Provider 'claude') -AllProjects:$AllProjects -Cwd $Cwd)
    if (-not $PSBoundParameters.ContainsKey('Live')) { $Live = try { @(Get-ChatqLiveSessions $script:ChatClaudeHome -RegistryOnly) } catch { @() } }
    $busy = @{}
    foreach ($e in @($Live)) { if ($e.SessionId -and [string]$e.Status -eq 'busy') { $busy[[string]$e.SessionId] = $true } }
    $all = foreach ($r in $rows) {
        if ($r.Hidden -or -not $r.When) { continue }
        # When is the last record's time, which is never before the last reply's
        $wd = [datetime]::MinValue
        if (-not [datetime]::TryParse([string]$r.When, $inv, [System.Globalization.DateTimeStyles]::RoundtripKind, [ref]$wd)) { continue }
        $when = $wd.ToLocalTime()
        $isBusy = $busy.ContainsKey([string]$r.Id)
        if (-not $isBusy -and $when -lt $now.AddHours(-$Hours)) { continue }
        $u = if ($isBusy -or $when -ge $now.AddHours(-1)) { Read-ChatCacheUsage $r.Path } else { $null }
        $ttl = $null; $exp = $null; $left = [TimeSpan]::Zero; $tokens = $null; $at = $when
        if ($u) {
            $at = $u.At
            $ttl = [TimeSpan]::FromMinutes($(if ($u.Wrote1h) { 60 } else { 5 }))
            $exp = $u.Sent + $ttl
            $left = if ($exp -gt $now) { $exp - $now } else { [TimeSpan]::Zero }
            $tokens = $u.Read + $u.Written
        }
        # nothing cached at all is no cache to run out
        $state = if ($isBusy) { 'busy' } elseif ($u -and $tokens -gt 0 -and $left -gt [TimeSpan]::Zero) { 'warm' } else { 'cold' }
        [pscustomobject]@{
            Provider = 'claude'; Id = [string]$r.Id; Title = [string]$r.Title; Group = [string]$r.Group; Path = [string]$r.Path
            State = $state; LastAt = $at; CacheKind = $(if ($ttl) { if ($ttl.TotalMinutes -ge 60) { '1h' } else { '5m' } } else { $null })
            Ttl = $ttl; ExpiresAt = $exp; Remaining = $left; CachedTokens = $tokens
        }
    }
    $all = @($all)
    # Title then Id break a tie, as Sort-Object alone is not stable on 5.1
    return @(@($all | Where-Object { $_.State -eq 'busy' } | Sort-Object @{ Expression = 'LastAt'; Descending = $true }, 'Title', 'Id') +
        @($all | Where-Object { $_.State -eq 'warm' } | Sort-Object Remaining, Title, Id) +
        @($all | Where-Object { $_.State -eq 'cold' } | Sort-Object @{ Expression = 'LastAt'; Descending = $true }, 'Title', 'Id'))
}

function chatcache {
    <#
    .SYNOPSIS
    Which chats' prompt cache is still warm, and for how long.
    .DESCRIPTION
    Claude keeps a chat's prompt cached for 5 minutes from the request that
    brought its last reply, or 1 hour when that chat writes the longer
    cache; each request that reads it starts the time again. Resume a chat while it is warm and the prompt
    comes back cheap; once it is cold the whole prompt is paid for again.
    Lists the chats of the last 24 hours whose cache is warm, soonest to
    expire first: the time left, which cache it is, and how many tokens sit
    in it - what a cold resume would send again - then how many are cold.
    A chat at work right now is shown as that, with no countdown: it keeps
    its cache warm itself. Read only. Claude only; Codex is not covered.
    .PARAMETER AllProjects
    Every project rather than the one this directory belongs to.
    .PARAMETER Provider
    claude (the default) or codex; codex is not covered and says so.
    .EXAMPLE
    chatcache
    .EXAMPLE
    chatcache -AllProjects
    .LINK
    chatusage
    #>
    param(
        [switch]$AllProjects,
        [ValidateSet('claude', 'codex')][string[]]$Provider
    )
    Set-StrictMode -Off

    Write-Host ''
    if ($Provider -and $Provider -notcontains 'claude') {
        Write-Host '  Codex is not covered by the prompt cache check; only Claude is' -ForegroundColor Yellow
        Write-Host ''
        return
    }
    $chats = @(Get-ChatCacheState -AllProjects:$AllProjects)
    $live = @($chats | Where-Object { $_.State -ne 'cold' })
    $cold = @($chats | Where-Object { $_.State -eq 'cold' })
    Write-Host "  prompt cache  $($script:ChatqDot)  Claude only, Codex is not covered  $($script:ChatqDot)  last 24 hours" -ForegroundColor Cyan
    if (-not $chats) {
        Write-Host '  no Claude chats in that time' -ForegroundColor DarkGray
        Write-Host ''
        return
    }
    $width = try { [Math]::Max(40, $Host.UI.RawUI.WindowSize.Width - 1) } catch { 100 }
    $leaf = if ($AllProjects) { 16 } else { 0 }
    if ($live) {
        # 2 + status 26 + 2 + tokens 7 + 2 + leaf + title
        $titleWidth = $width - 39 - $(if ($leaf) { $leaf + 2 } else { 0 })
        Write-Host ('  {0,-26}  {1,7}  {2}' -f 'status', 'cached', 'chat') -ForegroundColor DarkGray
        foreach ($c in $live) {
            $secs = [int][Math]::Floor($c.Remaining.TotalSeconds)
            $left = if ($secs -lt 60) { "$($secs)s" } else { "$([int][Math]::Floor($secs / 60))m" }
            $kind = if ($c.CacheKind) { " ($($c.CacheKind) cache)" } else { '' }
            $status = if ($c.State -eq 'busy') { "at work now$kind" } else { "warm $left left$kind" }
            $tone = if ($c.State -eq 'busy') { 'Green' } elseif ($secs -lt 120) { 'Yellow' } else { 'Gray' }
            $tok = if ($null -ne $c.CachedTokens) { Format-ChatUsageCount $c.CachedTokens } else { '?' }
            $where = if ($leaf) { (Format-ChatCell (Get-ChatDigestLeaf $c) $leaf) + '  ' } else { '' }
            Write-Host ('  {0,-26}  {1,7}  ' -f $status, $tok) -NoNewline -ForegroundColor $tone
            Write-Host "$where$(Format-ChatCell $c.Title $titleWidth -NoPad)"
        }
    }
    else {
        Write-Host '  no chat has a warm cache' -ForegroundColor DarkGray
    }
    if ($cold) { Write-Host "  $($cold.Count) cold - a resume sends the whole prompt again" -ForegroundColor DarkGray }
    Write-Host ''
}

function Get-ChatTurnRoot {
    # The folder a Claude chat belongs to: the cwd in its first 64 KB whose
    # slug is the folder the transcript is filed in (d:\ and D:\ both turn up,
    # and a Bash cd moves the cwd), else the first one; '' when it names none.
    # Past the first 64 KB only when a big first record hid it there
    param([string]$Path)
    try {
        $fs = Open-ChatRead $Path
        try {
            $n = [int][Math]::Min($fs.Length, 65536)
            $head = Read-ChatTextAt $fs 0 $n
            $all = @(Get-ChatCwds $head)
            $slug = Split-Path (Split-Path $Path -Parent) -Leaf
            $pick = @($all | Where-Object { (Get-ChatSlug $_) -eq $slug })
            if (-not $pick -and $fs.Length -gt $n) {
                # a big first record (a pasted prompt) can push the cwd past
                # the head: go on line by line, up to 2000 of them
                $null = $fs.Seek(0, [System.IO.SeekOrigin]::Begin)
                $sr = [System.IO.StreamReader]::new($fs, [System.Text.Encoding]::UTF8)
                $seenLines = 0
                while (-not $pick -and $seenLines -lt 2000 -and $null -ne ($line = $sr.ReadLine())) {
                    $seenLines++
                    if (-not $line.Contains('"cwd"')) { continue }
                    $found = @(Get-ChatCwds $line)
                    if (-not $all) { $all = $found }
                    $pick = @($found | Where-Object { (Get-ChatSlug $_) -eq $slug })
                }
            }
        }
        finally { $fs.Dispose() }
        if (-not $pick) { $pick = $all }
        return [string]($pick | Select-Object -First 1)
    }
    catch { return '' }
}

function Read-ChatTurnFile {
    # What one Claude transcript says of the files its tools changed: every
    # Edit, MultiEdit, Write and NotebookEdit call (File, N edits, At), which
    # calls the tool then said failed or created a file, and - with -Main, the
    # chat's own file; a subagent's first "prompt" is its task, not a turn -
    # the prompts typed (At, Text, the whole of it). A call counts once, by
    # its tool_use id: -Seen is the set of ids met so far, shared across the
    # chat's files, since Claude Code writes a replayed message twice. Lines
    # are tested as text and only the few that matter are parsed.
    param([string]$Path, [switch]$Main, $Seen)
    $prompts = [System.Collections.Generic.List[object]]::new()
    $edits = [System.Collections.Generic.List[object]]::new()
    $created = [System.Collections.Generic.HashSet[string]]::new()
    $failed = [System.Collections.Generic.HashSet[string]]::new()
    $out = [pscustomobject]@{ Prompts = $prompts; Edits = $edits; Created = $created; Failed = $failed }
    $names = 'Edit', 'MultiEdit', 'Write', 'NotebookEdit'
    $rxName = '"name":"(?:Edit|MultiEdit|Write|NotebookEdit)"'
    # the same read off the text, for a record 5.1's parser throws on (a tool
    # input with keys that differ only by case)
    $rxLite = '"type":"tool_use","id":"([^"]+)","name":"(Edit|MultiEdit|Write|NotebookEdit)","input":\{.*?"(?:file_path|notebook_path)":"((?:[^"\\]|\\.)*)"'
    try {
        $fs = Open-ChatRead $Path
        $sr = [System.IO.StreamReader]::new($fs, [System.Text.Encoding]::UTF8)
    }
    catch { return $out }   # can vanish mid-scan
    try {
        while ($null -ne ($line = $sr.ReadLine())) {
            if ($line.Contains('"tool_result"')) {
                $bad = $line.Contains('"is_error":true')
                if (-not $bad -and -not $line.Contains('File created successfully')) { continue }
                $o = try { $line | ConvertFrom-Json } catch { $null }
                if ($o -and $o.message -and $o.message.content -isnot [string]) {
                    foreach ($b in @($o.message.content)) {
                        if ([string]$b.type -ne 'tool_result' -or -not $b.tool_use_id) { continue }
                        if ($b.is_error -eq $true) { [void]$failed.Add([string]$b.tool_use_id); continue }
                        $t = if ($b.content -is [string]) { $b.content } else { (@($b.content) | ForEach-Object { $_.text }) -join '' }
                        if (([string]$t).StartsWith('File created successfully')) { [void]$created.Add([string]$b.tool_use_id) }
                    }
                }
                else {
                    foreach ($m in [regex]::Matches($line, '"tool_use_id":"([^"]+)"')) {
                        if ($bad) { [void]$failed.Add($m.Groups[1].Value) } else { [void]$created.Add($m.Groups[1].Value) }
                    }
                }
                continue
            }
            if ($line.Contains('"type":"tool_use"') -and $line.Contains('"type":"assistant"') -and [regex]::IsMatch($line, $rxName) -and
                -not $line.StartsWith('{"type":"api-request-shape"')) {
                $o = try { $line | ConvertFrom-Json } catch { $null }
                if ($o) {
                    if ([string]$o.type -ne 'assistant' -or -not $o.message -or $o.message.content -is [string]) { continue }
                    $at = ConvertTo-ChatqDate $o.timestamp
                    if (-not $at) { continue }
                    foreach ($b in @($o.message.content)) {
                        if ([string]$b.type -ne 'tool_use' -or [string]$b.name -notin $names) { continue }
                        $file = if ($b.input.file_path) { [string]$b.input.file_path } else { [string]$b.input.notebook_path }
                        if (-not $file -or -not $b.id -or -not $Seen.Add([string]$b.id)) { continue }
                        $n = 1
                        if ([string]$b.name -eq 'MultiEdit') { $n = [Math]::Max(1, @($b.input.edits).Count) }
                        $edits.Add([pscustomobject]@{ Id = [string]$b.id; At = $at; File = $file; N = $n; Tool = [string]$b.name })
                    }
                }
                else {
                    $tm = [regex]::Matches($line, '"timestamp":"([^"]*)"')
                    $at = if ($tm.Count) { ConvertTo-ChatqDate $tm[$tm.Count - 1].Groups[1].Value }
                    if (-not $at) { continue }
                    $ms = @([regex]::Matches($line, $rxLite))
                    for ($j = 0; $j -lt $ms.Count; $j++) {
                        $m = $ms[$j]
                        if (-not $Seen.Add($m.Groups[1].Value)) { continue }
                        $n = 1
                        if ($m.Groups[2].Value -eq 'MultiEdit') {
                            # each of its edits has an old_string, up to the next call
                            $stop = if ($j + 1 -lt $ms.Count) { $ms[$j + 1].Index } else { $line.Length }
                            $n = [Math]::Max(1, [regex]::Matches($line.Substring($m.Index, $stop - $m.Index), '"old_string"\s*:').Count)
                        }
                        $edits.Add([pscustomobject]@{ Id = $m.Groups[1].Value; At = $at; File = (Convert-ChatJsonEscaped $m.Groups[3].Value); N = $n; Tool = $m.Groups[2].Value })
                    }
                }
                continue
            }
            if ($Main -and $line.Contains('"type":"user"')) {
                if ($line.Contains('"isMeta":true') -or $line.Contains('"isCompactSummary":true') -or $line.Contains('"isSidechain":true')) { continue }
                $o = try { $line | ConvertFrom-Json } catch { $null }
                if ($o) {
                    if ([string]$o.type -ne 'user' -or -not $o.message) { continue }
                    $c = $o.message.content
                    $parts = if ($c -is [string]) { @($c) } else { @(@($c) | Where-Object { [string]$_.type -eq 'text' } | ForEach-Object { [string]$_.text }) }
                    $at = ConvertTo-ChatqDate $o.timestamp
                }
                else {
                    # a record the parser throws on (5.1 stops at 2 MB: a big
                    # paste): the start of each text in it, read off the line
                    $parts = @([regex]::Matches($line, '"(?:content|text)":"((?:[^"\\]|\\.){1,2000})') | ForEach-Object { Convert-ChatJsonEscaped $_.Groups[1].Value })
                    $tm = [regex]::Matches($line, '"timestamp":"([^"]*)"')
                    $at = if ($tm.Count) { ConvertTo-ChatqDate $tm[$tm.Count - 1].Groups[1].Value }
                }
                # a block of its own that is machinery (a reminder, a command's
                # echo) is left out, the prompt beside it is not
                $text = (@($parts | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not (Test-ChatNoise $_) }) -join "`n")
                if ($text -and $at) { $prompts.Add([pscustomobject]@{ At = $at; Text = $text }) }
            }
        }
    }
    finally { $sr.Dispose(); $fs.Dispose() }
    return $out
}

function Get-ChatTurnChanges {
    <#
    The files each user turn of a Claude chat changed, oldest first: one
    object per turn that changed any - Turn (its number among all the chat's
    turns), At, Prompt (the first line of what was typed), Edits (the calls
    in all) and Files, each with Path (relative to the project folder, with
    forward slashes; the whole path where it lies outside), FullPath, Edits
    (calls on it), Created (a Write made it) and ByAgent (how many of those
    calls a subagent made). A change is an Edit, MultiEdit (each of its edits
    counts), Write or NotebookEdit the tool did not refuse. Subagent
    transcripts (<chat>/subagents, workflows too) are read: a subagent's call
    lands in the turn that was current at its own time stamp, which for a
    background agent that outlives its turn is a later one. -Turns keeps the
    last N of them; -Since counts only the calls made from then on, so a turn
    prompted before it that went on past it is listed with just those calls;
    0 and none keep all. -Root is
    the project folder, read from the transcript when left out; -NoAgents
    leaves the subagents out. Claude transcripts only: Codex rollouts name
    their files in apply_patch calls, which nothing here reads yet.
    #>
    param(
        [Parameter(Mandatory)][string]$Path,
        [string]$Root,
        [int]$Turns = 0,
        [datetime]$Since = [datetime]::MinValue,
        [switch]$NoAgents
    )
    Set-StrictMode -Off
    if (-not $PSBoundParameters.ContainsKey('Root')) { $Root = Get-ChatTurnRoot $Path }
    $rootN = if ($Root) { $Root.Replace('/', '\').TrimEnd('\') } else { '' }
    $seen = [System.Collections.Generic.HashSet[string]]::new()
    $main = Read-ChatTurnFile $Path -Main -Seen $seen
    $edits = [System.Collections.Generic.List[object]]::new()
    foreach ($e in $main.Edits) { $edits.Add([pscustomobject]@{ Id = $e.Id; At = $e.At; File = $e.File; N = $e.N; Agent = $false; Seq = $edits.Count }) }
    $created = [System.Collections.Generic.HashSet[string]]::new($main.Created)
    $failed = [System.Collections.Generic.HashSet[string]]::new($main.Failed)
    if (-not $NoAgents) {
        $dir = Join-Path (Split-Path $Path -Parent) ([System.IO.Path]::GetFileNameWithoutExtension($Path))
        foreach ($f in @(Get-ChildItem -LiteralPath $dir -Filter 'agent-*.jsonl' -File -Recurse -EA SilentlyContinue)) {
            $r = Read-ChatTurnFile $f.FullName -Seen $seen
            foreach ($e in $r.Edits) { $edits.Add([pscustomobject]@{ Id = $e.Id; At = $e.At; File = $e.File; N = $e.N; Agent = $true; Seq = $edits.Count }) }
            $created.UnionWith($r.Created)
            $failed.UnionWith($r.Failed)
        }
    }

    $turnList = @($main.Prompts | Sort-Object At)
    $built = [System.Collections.Generic.List[object]]::new()
    $byFile = @{}
    for ($i = 0; $i -lt $turnList.Count; $i++) {
        $first = @($turnList[$i].Text -split '\r?\n' | ForEach-Object { $_.Trim() } | Where-Object { $_ })[0]
        $t = [pscustomobject]@{ Turn = $i + 1; At = $turnList[$i].At; Prompt = ([string]$first -replace '\s+', ' '); Edits = 0; Files = [System.Collections.Generic.List[object]]::new() }
        $built.Add($t)
        $byFile[$i] = @{}
    }
    foreach ($e in @($edits | Sort-Object At, Seq)) {
        if ($failed.Contains($e.Id) -or $e.At -lt $Since) { continue }
        $k = $built.Count - 1
        while ($k -ge 0 -and $built[$k].At -gt $e.At) { $k-- }
        if ($k -lt 0) { continue }
        $full = $e.File.Replace('/', '\')
        $rel = if ($rootN -and $full.StartsWith($rootN + '\', [StringComparison]::OrdinalIgnoreCase)) { $full.Substring($rootN.Length + 1).Replace('\', '/') } else { $full.Replace('\', '/') }
        $key = $full.ToLowerInvariant()
        $fo = $byFile[$k][$key]
        if (-not $fo) {
            $fo = [pscustomobject]@{ Path = $rel; FullPath = $full; Edits = 0; Created = $false; ByAgent = 0 }
            $byFile[$k][$key] = $fo
            $built[$k].Files.Add($fo)
        }
        $fo.Edits += $e.N
        if ($created.Contains($e.Id)) { $fo.Created = $true }
        if ($e.Agent) { $fo.ByAgent += $e.N }
        $built[$k].Edits += $e.N
    }
    $kept = @($built | Where-Object { $_.Files.Count })
    if ($Turns -gt 0 -and $kept.Count -gt $Turns) { $kept = @($kept | Select-Object -Last $Turns) }
    foreach ($t in $kept) { $t.Files = @($t.Files) }
    return $kept
}

function chatchanges {
    <#
    .SYNOPSIS
    The files each turn of a chat changed.
    .DESCRIPTION
    For a chat, lists its last turns that changed files, newest last: the
    time and the first line of the prompt, then each file the turn edited,
    with how many edits it took and whether a Write created it. Paths are
    relative to the chat's project folder. Read-only; it reads the
    transcript's Edit, MultiEdit, Write and NotebookEdit calls, so a file
    changed by a command (a Bash sed, a formatter, git) is not on it.

    The chat is picked as chatq picks one: an id, a title or part of one;
    with none given, the newest Claude chat of this project. Tab fills in
    the title.

    Subagents' edits are counted, in the turn that was current when the
    subagent made them - a background agent that outlives its turn lands in
    a later one. Claude chats only: Codex chats are not read yet, and the
    command says so.
    .PARAMETER Target
    A chat id (a prefix is fine) or title. Left out: this project's newest
    Claude chat.
    .PARAMETER Turns
    How many turns, counting the ones that changed files: 5 by default. The
    turns that only talked are not listed.
    .PARAMETER Since
    Only edits made from then on: 12h, 1d, 90m, or a time of day like 09:00.
    A turn prompted earlier that was still editing then is listed, with just
    those edits. With it and no -Turns, every turn since then is listed.
    .PARAMETER AllProjects
    Look for the title in every project, not only this one's first.
    .EXAMPLE
    chatchanges
    .EXAMPLE
    chatchanges "Parser rewrite" -Turns 10
    .EXAMPLE
    chatchanges -Since 09:00
    .LINK
    chatdigest
    #>
    param(
        [Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Target,
        [ValidateRange(1, 1000)][int]$Turns = 5,
        [string]$Since,
        [switch]$AllProjects
    )
    Set-StrictMode -Off

    $from = [datetime]::MinValue
    if ($Since) {
        $from = ConvertTo-ChatDigestSince $Since
        if (-not $from) { Write-Host "  -Since '$Since': use 1d, 12h, 90m or a time like 09:00" -ForegroundColor Yellow; return }
    }
    $typed = (@($Target) -join ' ').Trim()
    if ($typed) {
        $res = Resolve-ChatqTarget -Target $typed -AllProjects:$AllProjects
        if ($res.Error) { Write-Host "  $($res.Error)" -ForegroundColor Yellow; return }
        $row = $res.Row
    }
    else {
        # a Claude chat only: it is the one this can read
        $scope = Get-ChatProjectScope
        $row = @(Sync-ChatIndex -Provider claude | Where-Object { -not $_.Hidden -and $_.Title -ne '(empty)' -and (Test-ChatInProject $_ $scope) } |
                Sort-Object { ConvertTo-ChatqDate $_.When } -Descending) | Select-Object -First 1
        if (-not $row) { Write-Host '  no Claude chat in this project - name one: chatchanges "title"' -ForegroundColor Yellow; return }
    }
    if ($row.Provider -ne 'claude') {
        Write-Host "  '$($row.Title)' is a $($row.Provider) chat - Codex chats not yet; chatchanges reads Claude transcripts only" -ForegroundColor Yellow
        return
    }
    # -Since alone asks for everything since then; -Turns, or neither, a count
    $cap = if ($Since -and -not $PSBoundParameters.ContainsKey('Turns')) { 0 } else { $Turns }
    $all = @(Get-ChatTurnChanges -Path $row.Path -Since $from)
    $shown = @(if ($cap -gt 0 -and $all.Count -gt $cap) { $all | Select-Object -Last $cap } else { $all })
    $width = try { [Math]::Max(40, $Host.UI.RawUI.WindowSize.Width - 1) } catch { 100 }
    Write-Host ''
    Write-Host "  $(Format-ChatCell $row.Title ($width - 30) -NoPad)  $($script:ChatqDot)  $($shown.Count) turn$(if ($shown.Count -ne 1) { 's' }) with file changes" -ForegroundColor Cyan
    if (-not $shown.Count) {
        Write-Host '  no file changes recorded in that time' -ForegroundColor DarkGray
        Write-Host ''
        return
    }
    foreach ($t in $shown) {
        Write-Host ('  {0}  {1}' -f $t.At.ToString('MM-dd HH:mm'), (Format-ChatCell $t.Prompt ($width - 15) -NoPad))
        $pw = [Math]::Min(($t.Files | ForEach-Object { $_.Path.Length } | Measure-Object -Maximum).Maximum, [Math]::Max(20, $width - 40))
        foreach ($f in $t.Files) {
            $what = @()
            if ($f.Created) { $what += 'created' }
            $more = if ($f.Created) { $f.Edits - 1 } else { $f.Edits }
            if ($more -gt 0) { $what += "$more edit$(if ($more -ne 1) { 's' })" }
            $line = $what -join ', '
            if ($f.ByAgent) { $line += " ($($f.ByAgent) by subagent)" }
            Write-Host "      $(Format-ChatCell $f.Path $pw)  $line" -ForegroundColor DarkGray
        }
    }
    if ($all.Count -gt $shown.Count) {
        Write-Host "  + $($all.Count - $shown.Count) earlier turn$(if ($all.Count - $shown.Count -ne 1) { 's' }) changed files - a larger -Turns shows them" -ForegroundColor DarkGray
    }
    Write-Host ''
}

function Get-ChatProviderForPath {
    param([string]$Path)
    foreach ($e in $script:ChatProviders.GetEnumerator()) {
        if ($e.Value.Root -and $Path.StartsWith($e.Value.Root, [StringComparison]::OrdinalIgnoreCase)) {
            return $e.Key
        }
    }
    return $null
}

function Add-ChatTombstone {
    # Remember what was deleted, because the window will write some of it back
    param([string]$Path)
    New-ChatqDir (Split-Path $script:ChatTombPath -Parent)
    Add-Content -LiteralPath $script:ChatTombPath -Value ("{0}`t{1}" -f (Get-Date).ToString('o'), $Path)
    Start-ChatGhostWatch
}

# Test-ChatGhostWatch, Start-ChatGhostWatch and Stop-ChatGhostWatch are in
# shell.ps1: a lazy shell starts the watch before the tool loads.

function Clear-ChatTombstones {
    # The window does not write a deleted session back straight away - it
    # flushes session state when it reloads or closes, minutes later, and the
    # file reappears with a brand new creation time.
    #
    # Start-ChatGhostWatch catches that write as it happens, but only while a
    # shell that loaded this file is open. This is the backstop for the rest:
    # the deletion is remembered, and taken again the next time any of these
    # commands runs, in whatever shell.
    #
    # Only ever removes a file that is still a stub, so resuming one of these
    # sessions for real makes it stop being a tombstone's business.
    if (-not (Test-Path -LiteralPath $script:ChatTombPath)) { return }
    $keep = [System.Collections.Generic.List[string]]::new()
    $took = 0
    $cutoff = (Get-Date).AddDays(-7)
    foreach ($line in @(Get-Content -LiteralPath $script:ChatTombPath -EA SilentlyContinue)) {
        $parts = $line -split "`t", 2
        if ($parts.Count -ne 2) { continue }
        $when = try {
            [datetime]::Parse($parts[0], [System.Globalization.CultureInfo]::InvariantCulture,
                [System.Globalization.DateTimeStyles]::RoundtripKind)
        }
        catch { continue }
        if ($when -lt $cutoff) { continue }        # long gone, stop watching it
        $path = $parts[1]
        if (Test-Path -LiteralPath $path) {
            $file = Get-Item -LiteralPath $path -EA SilentlyContinue
            $name = Get-ChatProviderForPath $path
            $prov = if ($name) { $script:ChatProviders[$name] } else { $null }
            if ($file -and $prov -and $prov.IsEmpty -and (& $prov.IsEmpty $file)) {
                Remove-Item -LiteralPath $path -Force -EA SilentlyContinue
                if (-not (Test-Path -LiteralPath $path)) { $took++ }
            }
            elseif ($file) { continue }            # it has real content now - leave it, drop it
        }
        $keep.Add($line)
    }
    if ($keep.Count) {
        Set-Content -LiteralPath $script:ChatTombPath -Value $keep.ToArray()
        Start-ChatGhostWatch          # a new shell picks the watch back up
    }
    else {
        Remove-Item -LiteralPath $script:ChatTombPath -Force -EA SilentlyContinue
        Stop-ChatGhostWatch           # nothing left to watch for
    }
    if ($took) {
        Write-Host "  took back $took chat$(if ($took -ne 1) { 's' }) the window had rewritten" -ForegroundColor DarkGray
    }
}

function Test-ChatJobsHold {
    # $true when a prompt queued by chatq holds this chat and it must stay.
    # Deleting it would leave a job that resumes a transcript no longer there -
    # and a claude -p still running into it would write it straight back as a
    # fragment. -DropJobs drops them first, and waits out a running one.
    param($Hit, [switch]$DropJobs)
    $mine = { @(Get-ChatqJobs | Where-Object { $_.sessionId -eq $Hit.Record.Id }) }
    # a continue auto-continue queued is no reason to keep a chat you are
    # deleting or archiving: it goes, and says so (src/auto-continue.ps1)
    foreach ($a in @(& $mine | Where-Object { $_.state -eq 'queued' -and (Get-ChatField $_ 'auto') })) {
        if (Remove-ChatqJob $a 'chatrm') { Write-Host "           dropped #$($a.seq), its auto-continue" -ForegroundColor DarkGray }
    }
    $held = @(& $mine | Where-Object { $_.state -in 'queued', 'running' })
    if (-not $held) { return $false }
    $nums = ($held | ForEach-Object { "#$($_.seq)" }) -join ' '
    if (-not $DropJobs) {
        Write-Host "  KEPT     $($Hit.Record.Title)" -ForegroundColor Yellow
        Write-Host "           $nums queued for it - -DropJobs drops them first" -ForegroundColor DarkGray
        return $true
    }
    foreach ($j in $held) { chatqrm $j.seq -Force }
    # a cancel is only read by the watcher, every few seconds
    $until = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $until -and @(& $mine | Where-Object { $_.state -eq 'running' })) {
        Start-Sleep -Milliseconds 500
    }
    if (@(& $mine | Where-Object { $_.state -eq 'running' })) {
        Write-Host "  KEPT     $($Hit.Record.Title)" -ForegroundColor Yellow
        Write-Host '           its run has not stopped yet - try again in a moment' -ForegroundColor DarkGray
        return $true
    }
    # a cancelled run ends as a failed job; nothing is left to send, so it goes
    foreach ($j in @(& $mine)) { chatqrm $j.seq -Force }
    return $false
}

# How long agy conversations clean may take before it is given up on
$script:ChatAgyCleanSeconds = 30

function Get-ChatAgyChatDirs {
    <#
    Where an Antigravity chat's files are, from its transcript's path: {Home,
    Brain, Db} - the CLI home, its brain\<id> folder and conversations\<id>.db
    - or $null where anything is not exactly what agy lays out. Strict on
    purpose, since the folder is deleted recursively: the id is a GUID (an
    empty one never gets as far as agy), the transcript is
    brain\<id>\.system_generated\logs\transcript.jsonl by name and case, the
    home beside brain holds a conversations folder, and brain\<id> is a plain
    folder, never a link.
    #>
    param([string]$Path, [string]$Id)
    if ($Id -notmatch '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\z' -or -not $Path) { return $null }
    # the shared brain\<id> check says where; this one adds the case of every name
    $store = Get-ChatAgyStore $Path
    if (-not $store -or $store.Id -cne $Id) { return $null }
    $agyHome = $store.Home
    if (($Path.Substring($agyHome.Length + 1) -replace '/', '\') -cne "brain\$Id\.system_generated\logs\transcript.jsonl") { return $null }
    $dir = Join-Path (Join-Path $agyHome 'brain') $Id
    if (-not (Test-Path -LiteralPath (Join-Path $agyHome 'conversations') -PathType Container)) { return $null }
    $item = Get-Item -LiteralPath $dir -Force -EA SilentlyContinue
    if (-not $item -or -not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) { return $null }
    return [pscustomobject]@{ Home = $agyHome; Brain = $dir; Db = (Join-Path (Join-Path $agyHome 'conversations') "$Id.db") }
}

function Clear-ChatReadOnlyTree {
    # Clears ReadOnly on the files and folders under (and in) a folder, never
    # entering a link: Remove-ChatAgySession deletes the folder after it
    param([string]$Dir)
    try { $entries = @(([IO.DirectoryInfo]$Dir).GetFileSystemInfos()) } catch { return }
    foreach ($e in $entries) {
        if ($e.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if ($e.Attributes -band [IO.FileAttributes]::ReadOnly) {
            try { $e.Attributes = [IO.FileAttributes]($e.Attributes -bxor [IO.FileAttributes]::ReadOnly) } catch {}
        }
        if ($e -is [IO.DirectoryInfo]) { Clear-ChatReadOnlyTree $e.FullName }
    }
}

function Remove-ChatAgySession {
    <#
    chatrm for one Antigravity chat, through agy: agy conversations clean
    --yes <id> deletes conversations\<id>.db and presence\<id>.lock and leaves
    brain\<id>, the folder chatq lists the chat from (seen 2026-12-18, agy
    1.6.0) - so that folder is deleted here once agy has let go of the chat.
    A chat of the sidebar's store gets agy's --app_data_dir before it; while
    that sidebar's hub runs it is deleted through the hub instead
    (DeleteCascadeTrajectory, src/agyhub.ps1), which needs no agy.
    Kept, with its reason, where agy has the chat open or the look cannot
    tell, where there is no agy, or where it fails. Never agy's own words: they
    can hold a path, a name or an email, so only its exit code is said.
    "not found" is a chat already cleaned in agy, and goes on to the folder.
    #>
    param($Hit)
    $title = $Hit.Record.Title
    $id = [string]$Hit.Record.Id
    $keep = {
        param([string]$Why)
        Write-Host "  KEPT     $title" -ForegroundColor Yellow
        Write-Host "           $Why" -ForegroundColor DarkGray
        return $false
    }
    $path = if ($Hit.File) { $Hit.File.FullName } else { [string]$Hit.Record.Path }
    $dirs = Get-ChatAgyChatDirs $path $id
    if (-not $dirs) { return (& $keep 'not in a folder agy keeps its chats in - nothing deleted') }
    # the presence lock agy holds while it has the chat open (Test-ChatqAgyPresence).
    # Off Windows a no-sharing open is no lock agy would respect: unsure
    $lock = Get-ChatqAgyLockPath ([pscustomobject]@{ sessionId = $id; path = $path })
    $presence = if ($script:ChatqIsWindows) { Test-ChatqAgyPresence $lock } else { 'unsure' }
    if ($presence -eq 'held') { return (& $keep 'open in agy - close it there first') }
    if ($presence -ne 'free') { return (& $keep 'could not tell whether agy has it open - nothing deleted') }
    # a chat of the sidebar's store, while its hub runs, is deleted through the hub
    $store = Get-ChatAgyStore $path
    $hub = if ($store -and $store.AppDataDir) { Get-ChatAgyHub $store.Home }
    if ($hub) {
        try { $null = Invoke-ChatAgyHub $hub 'DeleteCascadeTrajectory' @{ cascadeId = $id } }
        catch { return (& $keep 'the Antigravity sidebar did not delete it - nothing deleted') }
    }
    else {
        $exe = Find-ChatqExe 'antigravity'
        if (-not $exe -or -not (Test-Path -LiteralPath $exe)) { return (& $keep 'no agy CLI found - only agy can delete an Antigravity chat') }
        $said = [System.Collections.Generic.List[string]]::new()
        $ran = $null
        # the sidebar's own folder is named to agy, the CLI's is its default
        $agyArgs = @('conversations', 'clean', '--yes', $id)
        if ($store -and $store.AppDataDir) { $agyArgs = @("--app_data_dir=$($store.AppDataDir)") + $agyArgs }
        try {
            # stdin empty and closed, no window; a hang is killed with its children
            $ran = Invoke-ChatqProcess -Exe $exe -ArgList $agyArgs -StdIn '' -TimeoutSec $script:ChatAgyCleanSeconds -OnLine { param($l) $said.Add($l) }
        }
        catch { return (& $keep 'agy did not start - nothing deleted') }
        if ($ran.Stopped) { return (& $keep "agy gave no answer in $($script:ChatAgyCleanSeconds) s - nothing deleted") }
        # exit 1 and "not found": agy has no such chat, so it was cleaned there already
        $cleaned = $ran.ExitCode -eq 1 -and (($said -join "`n") + "`n" + $ran.StdErr) -match '(?i)not found'
        if ($ran.ExitCode -ne 0 -and -not $cleaned) { return (& $keep "agy exited $($ran.ExitCode) - nothing deleted") }
    }
    if (Test-Path -LiteralPath $dirs.Db) { return (& $keep 'agy still keeps it - nothing deleted') }
    # Directory.Delete does not follow a link inside the folder, which Remove-Item
    # -Recurse does under 5.1. It does throw on a read-only file under .NET
    # Framework (5.1), which is no process holding it: the flag is cleared first
    Clear-ChatReadOnlyTree $dirs.Brain
    try { [IO.Directory]::Delete($dirs.Brain, $true) } catch {}
    if (Test-Path -LiteralPath $dirs.Brain) {
        Write-Host "  LOCKED   $title" -ForegroundColor Yellow
        Write-Host '           still on disk - another process has it open' -ForegroundColor DarkGray
        return $false
    }
    Add-ChatTombstone $path
    Remove-ChatIndexRow $path
    Write-Host "  deleted  $title" -ForegroundColor DarkGray
    return $true
}

function Get-ChatRecycleExe {
    # the overlay's exe of the version that is running, as Get-ChatIndexExe
    # looks for it, or '' for none
    if (-not $script:ChatqIsWindows) { return '' }
    $exe = [System.IO.Path]::Combine($script:ChatRoot, 'bin', $script:ChatVersion, 'x86_64-pc-windows-msvc', 'chatq-overlay.exe')
    if ([System.IO.File]::Exists($exe)) { return $exe }
    return ''
}

function Invoke-ChatRecycle {
    # $Path into the Recycle Bin, by the exe (--recycle,
    # native/overlay/src/recyclecli.rs). 'gone'; 'held' for one still there,
    # which is not to be removed another way; '' where no exe answered, and
    # the caller deletes as it did before there was a bin
    param([string[]]$Path)
    $exe = Get-ChatRecycleExe
    if (-not $exe -or -not $Path) { return '' }
    try { $r = Invoke-ChatqProcess -Exe $exe -ArgList (@('--recycle') + $Path) -TimeoutSec 60 -OnLine { } }
    catch { return '' }
    if ($r.Stopped) { return 'held' }
    if ($r.ExitCode -eq 0) { return 'gone' }
    if ($r.ExitCode -eq 1) { return 'held' }
    return ''
}

function Remove-ChatSession {
    # Returns $true only if the transcript is actually gone. Windows refuses to
    # delete a file another process holds open, and Remove-Item reports that as
    # a non-terminating error - so without the check afterwards this printed
    # "deleted" for a chat that was still sitting there.
    param($Hit)
    # agy owns its chats' files: only agy deletes its .db and its summaries row
    if ($Hit.Provider -eq 'antigravity') { return (Remove-ChatAgySession $Hit) }
    # nothing under Copilot CLI's home is ever written by us: it deletes its own
    if ($Hit.Provider -eq 'copilotcli') {
        Write-Host "  KEPT     $($Hit.Record.Title)" -ForegroundColor Yellow
        Write-Host '           delete it in Copilot CLI with /session delete' -ForegroundColor DarkGray
        return $false
    }
    $path = $Hit.File.FullName
    # What the chat leaves beside it, worked out while the transcript is still
    # there to read (a plan file is found by the slug inside it), and removed
    # only once the transcript is really gone: a chat a live window still holds
    # keeps its leftovers along with itself.
    $extras = @(& $script:ChatProviders[$Hit.Provider].Extras $Hit.File $Hit.Record)
    $bin = Invoke-ChatRecycle $path
    if (-not $bin) { Remove-Item -LiteralPath $path -Force -EA SilentlyContinue }
    if (Test-Path -LiteralPath $path) {
        Write-Host "  LOCKED   $($Hit.Record.Title)" -ForegroundColor Yellow
        Write-Host '           still on disk - another process has it open' -ForegroundColor DarkGray
        return $false
    }
    if ($bin -eq 'gone') { $null = Invoke-ChatRecycle @($extras | Where-Object { $_ -and (Test-Path -LiteralPath $_) }) }
    foreach ($p in $extras) {
        if ($p -and (Test-Path -LiteralPath $p)) { Remove-Item -LiteralPath $p -Recurse -Force -EA SilentlyContinue }
    }
    Add-ChatTombstone $path
    # the index is what Tab completes from, so a row left behind offers a title
    # whose transcript is already gone
    Remove-ChatIndexRow $path
    # the title, not the full row: the row is wider than a narrow panel and wraps
    Write-Host "  deleted  $($Hit.Record.Title)" -ForegroundColor DarkGray
    return $true
}

# Deferred: DEFERRED.md "A deleted chat's tab: the ones left open"
function Remove-ChatSessionById {
    <#
    chatrm for one Claude chat by its id, asked by a button rather than
    typed - the overlay's delete chip. No prompt, since the button asked
    twice; nothing waited on; and the answer is one sentence to show, not
    console lines: Done, and Say. -Live is the registry as the caller has
    it: a chat at work, or open in a terminal, is kept - cut from under its
    process, it loses the turn or is written straight back. A chat a queued
    prompt holds is kept too, as chatrm keeps it without -DropJobs. Gone, it
    leaves the same reload request chatrm does while VS Code runs, with busy
    judged from -Live for the chat's folder, and the windows that had it as
    a tab asked to close it (Get-ChatCloseTabs).
    -Archive puts the chat away instead (Save-ChatArchive, as chatarchive
    does), the same refusals in the same order, "archive" in their words. An
    idle chat open in a VS Code window is archived too, once a window names
    its tab: the tab is asked to close with the reload request (kind
    archived), as a delete's is. With no window naming it, the chat is kept,
    since its tab cannot be closed and the window would write it back.
    #>
    param([string]$SessionId, [string]$Cwd, [string]$Title, [string]$ConfigDir = $script:ChatClaudeHome, [object[]]$Live = @(), [switch]$Archive)
    $t = '"' + (Format-ChatTitle $Title 40) + '"'
    $say = { param($done, $text, $warn = $false) [pscustomobject]@{ Done = $done; Say = $text; Warn = $warn } }
    $verb = if ($Archive) { 'archive' } else { 'delete' }
    $mine = @($Live | Where-Object { $_ -and [string](Get-ChatField $_ 'SessionId') -eq $SessionId })
    # a print-mode claude stamps itself sdk-*: a queued prompt, or someone's
    # claude -p - which Claude Code 2.1.283 registers as interactive, so it
    # would read as a terminal below
    if (@($mine | Where-Object { [string](Get-ChatField $_ 'Entrypoint') -cin $script:ChatSdkEntrypoints }).Count) {
        return (& $say $false "$t has a queued prompt running in it - $verb it once that ends.")
    }
    if (@($mine | Where-Object { [string](Get-ChatField $_ 'Status') -in 'busy', 'waiting' }).Count -or (Test-ChatPrintLive $mine $SessionId)) {
        return (& $say $false "$t is working - $verb it once it finishes.")
    }
    if (@($mine | Where-Object { $ep = [string](Get-ChatField $_ 'Entrypoint'); $ep -and $ep -ne 'claude-vscode' }).Count) {
        return (& $say $false "$t is open in a terminal - end it there first.")
    }
    # its folder's slug first, then any project: a chat moved with its folder
    $p = Find-ChatOverlayTranscript $ConfigDir $Cwd $SessionId
    $file = if ($p) { Get-Item -LiteralPath $p -EA SilentlyContinue } else { $null }
    if (-not $file) { return (& $say $false "$t is not on disk any more.") }
    $rec = & $script:ChatProviders['claude'].Describe $file
    # a chat with no prompt in it yet has nothing to describe, and goes all the same
    if (-not $rec) { $rec = [pscustomobject]@{ Id = $SessionId; Title = (Format-ChatTitle $Title); Group = $file.Directory.Name } }
    $hit = [pscustomobject]@{ Provider = 'claude'; File = $file; Record = $rec }
    if (Test-ChatJobsHold $hit 6>$null) {
        $nums = @(Get-ChatqJobs | Where-Object { $_.sessionId -eq $SessionId -and $_.state -in 'queued', 'running' } | ForEach-Object { "#$($_.seq)" }) -join ' '
        $drop = if ($Archive) { 'chatarchive' } else { 'chatrm' }
        return (& $say $false "$t has $nums queued for it - kept. $drop -DropJobs drops them first.")
    }
    $tabs = @(Get-ChatCloseTabs $hit -ConfigHome $ConfigDir)
    if ($Archive) {
        # an open chat in a window that names no tab: its tab cannot be asked
        # to close, and the window would write the chat back
        if ($mine.Count -and -not $tabs.Count) {
            return (& $say $false "$t is open in a VS Code window where its tab cannot be told apart - close it there, then archive it.")
        }
    }
    # no window lists the chat: ask those showing a tab of its label, while
    # the transcript is still there
    $left = if (-not $tabs.Count) { @(Request-ChatTabClose $hit -ConfigHome $ConfigDir -Archive:$Archive) } else { @() }
    if ($Archive) {
        if (-not (Save-ChatArchive $hit -Live $Live -Closing:([bool]$tabs.Count) 6>$null)) {
            return (& $say $false "$t could not be archived - another process holds it, or it is archived already.")
        }
    }
    elseif (-not (Remove-ChatSession $hit 6>$null)) {
        return (& $say $false "$t is held open by another process - nothing deleted.")
    }
    $procs = if ($script:ChatIsMac) { @('Electron', 'Code Helper*') } else { @('Code') }
    if (@(Get-Process -Name $procs -EA SilentlyContinue).Count) {
        $key = if ($Cwd) { $Cwd.TrimEnd('\', '/') } else { '' }
        $busy = [bool]@($Live | Where-Object {
                $_ -and [string](Get-ChatField $_ 'SessionId') -ne $SessionId -and [string](Get-ChatField $_ 'Status') -in 'busy', 'waiting' -and
                ([string](Get-ChatField $_ 'Cwd')).TrimEnd('\', '/') -eq $key
            }).Count
        Write-ChatReloadRequest -Title $rec.Title -Cwd $Cwd -Kind $(if ($Archive) { 'archived' } else { 'deleted' }) -Busy $busy -CloseTabs $tabs
    }
    $did = if ($Archive) { 'Archived' } else { 'Deleted' }
    if ($left.Count) {
        return (& $say $true "$did $t - its tab in $($left -join ' and ') may still be open (its label is shared with another chat). Close it there." $true)
    }
    return (& $say $true "$did $t.")
}

#region archive and restore ---------------------------------------------------
# chatarchive puts a chat out of the way without losing it: a Claude chat
# and its leftovers move into data/archive/claude/<id>/ with a manifest of where
# each came from, a Codex thread goes through codex archive (Codex keeps thread
# state in its own databases, so only its CLI can archive one properly). The
# panel's list is left to forget it the same way it forgets a deleted chat.

$script:ChatArchiveDir = Join-Path (Join-Path $script:ChatRoot 'data') 'archive'

function Move-ChatItem {
    # Move-Item, else copy-then-delete: a folder cannot be moved across drives,
    # and nothing says data/ sits on the drive ~/.claude does
    param([string]$From, [string]$To)
    New-ChatqDir (Split-Path $To -Parent)
    try { Move-Item -LiteralPath $From -Destination $To -Force -EA Stop; return $true } catch {}
    try {
        Copy-Item -LiteralPath $From -Destination $To -Recurse -Force -EA Stop
        Remove-Item -LiteralPath $From -Recurse -Force -EA Stop
        return $true
    }
    catch { return $false }
}

function Save-ChatArchive {
    # $true when the chat was archived. -Live is the registry as the caller
    # has it, else it is asked (Get-ChatqLiveSessions, which can take
    # seconds). -Closing: the caller has asked the windows holding the chat
    # to close its tab, so an idle chat open in a VS Code window goes too;
    # one working, or open in a terminal, is kept all the same.
    param($Hit, [object[]]$Live, [switch]$Closing)
    $title = $Hit.Record.Title
    if ($Hit.Provider -eq 'copilot') {
        Write-Host "  KEPT     $title" -ForegroundColor Yellow
        Write-Host '           VS Code archives Copilot chats itself - from the chat list there' -ForegroundColor DarkGray
        return $false
    }
    if ($Hit.Provider -eq 'gemini') {
        Write-Host "  KEPT     $title" -ForegroundColor Yellow
        Write-Host '           Gemini CLI chats are not archived yet - chatrm deletes one' -ForegroundColor DarkGray
        return $false
    }
    if ($Hit.Provider -eq 'antigravity') {
        Write-Host "  KEPT     $title" -ForegroundColor Yellow
        Write-Host '           Antigravity chats are not archived - chatrm deletes one, through agy' -ForegroundColor DarkGray
        return $false
    }
    if ($Hit.Provider -eq 'copilotcli') {
        Write-Host "  KEPT     $title" -ForegroundColor Yellow
        Write-Host '           Copilot CLI chats are not archived - delete it in Copilot CLI with /session delete' -ForegroundColor DarkGray
        return $false
    }
    if ($Hit.Provider -eq 'codex') { return (Save-ChatCodexArchive $Hit) }
    $id = $Hit.Record.Id
    # A chat still open in a window goes on writing to the path it came from,
    # which would leave half of it here and half in the archive.
    $reg = if ($PSBoundParameters.ContainsKey('Live')) { @($Live) } else { @(Get-ChatqLiveSessions $env:CLAUDE_CONFIG_DIR) }
    $open = @($reg | Where-Object { $_ -and [string](Get-ChatField $_ 'SessionId') -eq $id })
    $idle = -not @($open | Where-Object {
            [string](Get-ChatField $_ 'Status') -in 'busy', 'waiting' -or
            ([string](Get-ChatField $_ 'Entrypoint') -and [string](Get-ChatField $_ 'Entrypoint') -ne 'claude-vscode')
        }).Count -and -not (Test-ChatPrintLive $open $id)
    if ($open.Count -and -not ($Closing -and $idle)) {
        Write-Host "  KEPT     $title" -ForegroundColor Yellow
        Write-Host '           open in a VS Code window - close it there, or reload the window, then archive' -ForegroundColor DarkGray
        return $false
    }
    $dest = Join-Path (Join-Path $script:ChatArchiveDir 'claude') $id
    if (Test-Path -LiteralPath $dest) {
        Write-Host "  KEPT     $title" -ForegroundColor Yellow
        Write-Host '           an archived copy of this chat is already there - chatrestore it first' -ForegroundColor DarkGray
        return $false
    }
    $extras = @(Get-ClaudeLeftovers $Hit.File | Where-Object { Test-Path -LiteralPath $_ })
    $items = [System.Collections.Generic.List[object]]::new()
    # the transcript first: when that will not move, nothing else does
    $rel = "files\0-$($Hit.File.Name)"
    if (-not (Move-ChatItem $Hit.File.FullName (Join-Path $dest $rel))) {
        Remove-Item -LiteralPath $dest -Recurse -Force -EA SilentlyContinue
        Write-Host "  LOCKED   $title" -ForegroundColor Yellow
        Write-Host '           another process has it open' -ForegroundColor DarkGray
        return $false
    }
    $items.Add([ordered]@{ from = $Hit.File.FullName; stored = $rel; transcript = $true })
    $n = 0
    foreach ($p in $extras) {
        $n++
        $r = "files\$n-$(Split-Path $p -Leaf)"
        if (Move-ChatItem $p (Join-Path $dest $r)) { $items.Add([ordered]@{ from = $p; stored = $r; transcript = $false }) }
    }
    Save-ChatqJson (Join-Path $dest 'manifest.json') ([ordered]@{
            v = 1; provider = 'claude'; id = $id; title = $title; group = $Hit.Record.Group
            archivedAt = (Get-Date).ToUniversalTime().ToString('o'); items = @($items)
        })
    # the window writes a listed chat back as a stub when it reloads, exactly
    # as it does a deleted one - the same tombstone takes that back
    Add-ChatTombstone $Hit.File.FullName
    Remove-ChatIndexRow $Hit.File.FullName
    Write-Host "  archived $title" -ForegroundColor DarkGray
    return $true
}

# a turn whose rollout has not been written for this long is taken for one
# whose codex was killed part way, never for one still going: else a crash
# would keep its thread out of the archive for good
$script:ChatCodexTurnStaleHours = 12

function Get-ChatCodexBusy {
    <#
    Whether a Codex rollout is at work, read from the file alone: $null when
    not, else @{ Why; At }.
      writing  a record was written in the last -Seconds (Test-ChatWrittenSince:
               the records' own timestamps, so a file only touched is not)
      turn     the last task_started in the tail has no task_complete or
               turn_aborted after it - a turn waiting on an approval, or
               inside a long command, writes nothing for minutes - and a
               codex still holds the rollout open to write. At is when it
               started
    No signal says a thread is merely open in the panel - thread/loaded/list
    is per app-server process and reads notLoaded from outside - so an open,
    idle thread is not busy here. An open turn in a rollout not written for
    ChatCodexTurnStaleHours is a dead one, held open or not: the panel holds
    a thread it has loaded, its turn alive or not. Only the last -Size bytes
    are read: a start further back than that is missed, and the written check
    is what is left. The event lines are picked by their unescaped
    "type":"..." first, so a mention inside a message's text never counts.
    #>
    param([string]$Path, [datetime]$Now = (Get-Date), [int]$Seconds = $script:ChatIdleSeconds, [int]$Size = 1048576)
    $wrote = try { (Get-Item -LiteralPath $Path -EA Stop).LastWriteTime } catch { return $null }
    if (Test-ChatWrittenSince $Path $wrote $Now.AddSeconds(-$Seconds)) {
        return [pscustomobject]@{ Why = 'writing'; At = (Get-ChatLastWritten $Path $wrote) }
    }
    if ($wrote -lt $Now.AddHours(-$script:ChatCodexTurnStaleHours)) { return $null }
    $text = $null
    $split = $false
    try {
        $fs = Open-ChatRead $Path
        try {
            $n = [int][Math]::Min([int64]$Size, $fs.Length)
            $split = $fs.Length -gt $n
            $text = Read-ChatTextAt $fs (-$n) $n End
        }
        finally { $fs.Dispose() }
    }
    catch { return $null }
    $lines = @($text -split "`r?`n")
    # a tail that starts part way through a line: that piece is no record
    if ($split -and $lines.Count) { $lines = @($lines | Select-Object -Skip 1) }
    # Codex runs one turn at a time in a thread, so only the last start can
    # be open: a start ends whatever was open before it - a turn killed part
    # way writes no end of its own, and held a later, finished turn busy -
    # and any end, whichever turn it names, closes it.
    $open = $false
    $at = $null
    foreach ($l in $lines) {
        if ($l -notmatch '"type"\s*:\s*"(task_started|task_complete|turn_aborted)"') { continue }
        $o = try { $l.TrimStart([char]0xFEFF) | ConvertFrom-Json } catch { $null }
        if (-not $o -or [string](Get-ChatField $o 'type') -ne 'event_msg') { continue }
        $kind = [string](Get-ChatField (Get-ChatField $o 'payload') 'type')
        if ($kind -eq 'task_started') { $open = $true; $at = ConvertTo-ChatqDate (Get-ChatField $o 'timestamp') }
        elseif ($kind -in 'task_complete', 'turn_aborted') { $open = $false }
    }
    if (-not $open) { return $null }
    # A killed codex - a job stopped with taskkill, a window reloaded mid-turn
    # - writes no end either. Codex holds a rollout open to write for as long
    # as its process lives (Open-ChatRead), so a rollout that opens with no
    # writer allowed has none left, and its turn is dead. Windows only: on
    # macOS and Linux the share mode binds nothing outside .NET, and every
    # open would get through.
    if ($script:ChatqIsWindows) {
        $held = $true
        try { ([System.IO.FileStream]::new($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::Read)).Dispose(); $held = $false } catch {}
        if (-not $held) { return $null }
    }
    return [pscustomobject]@{ Why = 'turn'; At = $at }
}

function Get-ChatCodexHomeOf {
    # The Codex home a rollout lives under - the folder that holds its
    # sessions/ or archived_sessions/ - or $null for a path under neither.
    # Pure: the path is read, not the disk.
    param([string]$Path)
    if (-not $Path) { return $null }
    $d = Split-Path $Path -Parent
    while ($d) {
        $leaf = Split-Path $d -Leaf
        if ($leaf -in 'sessions', 'archived_sessions') {
            $up = Split-Path $d -Parent
            if ($up) { return $up }
            return $null
        }
        $next = Split-Path $d -Parent
        if ($next -eq $d) { break }
        $d = $next
    }
    return $null
}

function Save-ChatCodexArchive {
    <#
    codex archive, for one thread. -CodexHome is the home codex archive is
    told to look in; left out, the one the rollout itself is under
    (Get-ChatCodexHomeOf). Not $env:CODEX_HOME: a shell's variable, set or
    changed since chatq loaded, can name another account's home, and there
    codex answers "no session found" for a thread chatq listed from this
    one. The manifest keeps the home, so chatrestore asks the same one.
    #>
    param($Hit, [string]$CodexHome)
    $title = $Hit.Record.Title
    if (-not $CodexHome) { $CodexHome = Get-ChatCodexHomeOf $Hit.File.FullName }
    if (-not $CodexHome) { $CodexHome = $script:ChatCodexHome }
    # A thread mid-turn goes on being written by its codex: archived now, the
    # rest of the turn would land in a rollout Codex has moved, or bring it
    # back. Claude's branch asks the live registry; Codex keeps none another
    # process can read, so the rollout is what says (Get-ChatCodexBusy).
    $busy = Get-ChatCodexBusy $Hit.File.FullName
    if ($busy) {
        $at = if ($busy.At) { " ($($busy.At.ToString('HH:mm')))" } else { '' }
        Write-Host "  KEPT     $title" -ForegroundColor Yellow
        if ($busy.Why -eq 'writing') {
            Write-Host "           Codex is writing to it$at - archive it once the turn ends" -ForegroundColor DarkGray
        }
        else {
            Write-Host "           a Codex turn started in it$at has not ended - wait for it, or stop it in the panel, then archive" -ForegroundColor DarkGray
        }
        return $false
    }
    $exe = Find-ChatqExe codex
    if (-not $exe) {
        Write-Host "  KEPT     $title" -ForegroundColor Yellow
        Write-Host '           no codex CLI found - only codex archive can archive a Codex thread' -ForegroundColor DarkGray
        return $false
    }
    # stdin empty and closed: a CLI that waits on it would hang here
    $p = Invoke-ChatqProcess -Exe $exe -ArgList @('archive', $Hit.Record.Id) -StdIn '' -TimeoutSec 60 -SetEnv @{ CODEX_HOME = $CodexHome }
    if ($p.ExitCode -ne 0 -or $p.Stopped) {
        $err = ("$($p.StdErr)" -replace '\s+', ' ').Trim()
        if ($err.Length -gt 160) { $err = $err.Substring($err.Length - 160) }
        Write-Host "  KEPT     $title" -ForegroundColor Yellow
        Write-Host "           codex archive failed: $err" -ForegroundColor DarkGray
        return $false
    }
    # Codex has no command that lists what it archived, so this is the record
    # chatrestore lists it from
    Save-ChatqJson (Join-Path (Join-Path (Join-Path $script:ChatArchiveDir 'codex') $Hit.Record.Id) 'manifest.json') ([ordered]@{
            v = 1; provider = 'codex'; id = $Hit.Record.Id; title = $title; group = $Hit.Record.Group; home = $CodexHome
            archivedAt = (Get-Date).ToUniversalTime().ToString('o'); items = @([ordered]@{ from = $Hit.File.FullName })
        })
    Remove-ChatIndexRow $Hit.File.FullName
    Write-Host "  archived $title" -ForegroundColor DarkGray
    return $true
}

function Remove-ChatTombstone {
    # One path's line out of rewritten.txt - before a restored chat moves back,
    # or a ghost watch in some open shell takes it for a stub and deletes it
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $script:ChatTombPath)) { return }
    $keep = @(Get-Content -LiteralPath $script:ChatTombPath -EA SilentlyContinue | Where-Object {
            $parts = $_ -split "`t", 2
            $parts.Count -ne 2 -or $parts[1] -ne $Path
        })
    if ($keep) { Set-Content -LiteralPath $script:ChatTombPath -Value $keep }
    else { Remove-Item -LiteralPath $script:ChatTombPath -Force -EA SilentlyContinue; Stop-ChatGhostWatch }
}

function Get-ChatArchive {
    # What chatrestore can bring back: every chat chatarchive put away, plus any
    # thread under -CodexHome's archived_sessions folder, if it keeps one
    # there. A Codex row carries the home it is to be unarchived in: its
    # manifest's, else -CodexHome - an archive from before the manifest
    # kept one was made in the home chatq ran on, which is this default.
    param([string]$CodexHome = $script:ChatCodexHome)
    $rows = [System.Collections.Generic.List[object]]::new()
    $seen = @{}
    if (Test-Path -LiteralPath $script:ChatArchiveDir) {
        foreach ($f in @(Get-ChildItem -LiteralPath $script:ChatArchiveDir -Filter manifest.json -File -Recurse -EA SilentlyContinue)) {
            $m = Read-ChatqJson $f.FullName
            if (-not $m -or -not $m.id) { continue }
            $seen[[string]$m.id] = $true
            $mh = [string](Get-ChatField $m 'home')
            $rows.Add([pscustomobject]@{
                    Provider = $m.provider; Id = [string]$m.id; Title = [string]$m.title; Group = $m.group
                    When = ConvertTo-ChatqDate $m.archivedAt; Dir = $f.DirectoryName; Manifest = $m
                    CodexHome = $(if ($m.provider -ne 'codex') { $null } elseif ($mh) { $mh } else { $CodexHome })
                })
        }
    }
    $cx = Join-Path $CodexHome 'archived_sessions'
    if (Test-Path -LiteralPath $cx) {
        $names = Get-CodexThreadNames
        foreach ($f in @(Get-ChildItem -LiteralPath $cx -Filter 'rollout-*.jsonl' -File -Recurse -EA SilentlyContinue)) {
            $id = if ($f.BaseName -match '([0-9a-fA-F-]{36})$') { $Matches[1] } else { continue }
            if ($seen[$id]) { continue }
            $t = if ($names[$id]) { $names[$id] } else { $id }
            # when it was last at work, as the index has a chat's When
            $rows.Add([pscustomobject]@{ Provider = 'codex'; Id = $id; Title = $t; Group = $null; When = (Get-ChatLastWritten $f.FullName $f.LastWriteTime); Dir = $null; Manifest = $null; CodexHome = $CodexHome })
        }
    }
    return @($rows | Sort-Object When -Descending)
}

function Restore-ChatArchive {
    # $true when the chat is back where it was. A Codex thread is unarchived
    # in -CodexHome, else the home its row carries (Get-ChatArchive), else
    # the one chatq runs on - never whatever $env:CODEX_HOME says by now.
    param($Row, [string]$CodexHome)
    if ($Row.Provider -eq 'codex') {
        if (-not $CodexHome) { $CodexHome = [string](Get-ChatField $Row 'CodexHome') }
        if (-not $CodexHome) { $CodexHome = $script:ChatCodexHome }
        $exe = Find-ChatqExe codex
        if (-not $exe) { Write-Host '  no codex CLI found - codex unarchive is the only way back' -ForegroundColor Yellow; return $false }
        $p = Invoke-ChatqProcess -Exe $exe -ArgList @('unarchive', $Row.Id) -StdIn '' -TimeoutSec 60 -SetEnv @{ CODEX_HOME = $CodexHome }
        if ($p.ExitCode -ne 0 -or $p.Stopped) {
            Write-Host "  codex unarchive failed: $(("$($p.StdErr)" -replace '\s+', ' ').Trim())" -ForegroundColor Yellow
            return $false
        }
        if ($Row.Dir) { Remove-Item -LiteralPath $Row.Dir -Recurse -Force -EA SilentlyContinue }
        $null = Sync-ChatIndex -Provider codex
        Write-Host "  restored $($Row.Title)" -ForegroundColor Green
        return $true
    }
    $items = @($Row.Manifest.items)
    $main = @($items | Where-Object { $_.transcript }) | Select-Object -First 1
    if (-not $main) { Write-Host '  this archive has no transcript in it' -ForegroundColor Yellow; return $false }
    if (Test-Path -LiteralPath $main.from) {
        # the window's stub, written back after the archive - that may go; a
        # real chat written since may not, and nothing is moved over it
        $f = Get-Item -LiteralPath $main.from -EA SilentlyContinue
        if ($f -and (& $script:ChatProviders['claude'].IsEmpty $f)) { Remove-Item -LiteralPath $main.from -Force -EA SilentlyContinue }
        else {
            Write-Host "  KEPT IN ARCHIVE  $($Row.Title)" -ForegroundColor Yellow
            Write-Host "                   a chat with messages is at $($main.from) now - move it away first" -ForegroundColor DarkGray
            return $false
        }
    }
    # the tombstone before anything moves, or a ghost watch takes the file back
    Remove-ChatTombstone $main.from
    foreach ($it in $items) {
        $src = Join-Path $Row.Dir $it.stored
        if (-not (Test-Path -LiteralPath $src)) { continue }
        # a leftover recreated since - a newer file-history, say - wins
        if (-not $it.transcript -and (Test-Path -LiteralPath $it.from)) { continue }
        if (-not (Move-ChatItem $src $it.from)) {
            Write-Host "  could not move $src back to $($it.from)" -ForegroundColor Yellow
            if ($it.transcript) { return $false }
        }
    }
    Remove-Item -LiteralPath $Row.Dir -Recurse -Force -EA SilentlyContinue
    $null = Sync-ChatIndex -Provider claude
    Write-Host "  restored $($Row.Title)" -ForegroundColor Green
    return $true
}

function chatrestore {
    <#
    .SYNOPSIS
    Bring back a chat that chatarchive put away. With nothing typed, list
    the archive.
    .DESCRIPTION
    A Claude chat moves back to where it was, leftovers and all, and shows up in
    the panel after a window reload. A Codex thread goes through codex
    unarchive. Tab completes the archived titles.
    .EXAMPLE
    chatrestore
    .EXAMPLE
    chatrestore 'Parser rewrite'
    .LINK
    chatarchive
    #>
    param([Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Target)
    Set-StrictMode -Off
    $all = @(Get-ChatArchive)
    $t = ((@($Target) -join ' ').Trim()).Trim("'", '"').Trim()
    if (-not $t) {
        if (-not $all) { Write-Host '  nothing archived - chatarchive <title> puts a chat here' -ForegroundColor DarkGray; return }
        Write-Host ''
        foreach ($r in $all) {
            $age = if ($r.When) { Get-ChatAge $r.When } else { '?' }
            Write-Host ('  {0,-7} {1,5}  {2}' -f $r.Provider, $age, $r.Title) -ForegroundColor Cyan
        }
        Write-Host '  chatrestore <title|id> brings one back' -ForegroundColor DarkGray
        Write-Host ''
        return
    }
    $hits = if ($t -match '^[0-9a-fA-F]{6,}(-[0-9a-fA-F-]*)?$') { @($all | Where-Object { $_.Id -like "$t*" }) } else { @() }
    if (-not $hits) { $hits = @($all | Where-Object { $_.Title.Equals($t, [StringComparison]::OrdinalIgnoreCase) }) }
    if (-not $hits) { $hits = @($all | Where-Object { $_.Title.IndexOf($t, [StringComparison]::OrdinalIgnoreCase) -ge 0 }) }
    if (-not $hits) { Write-Host "  nothing archived is titled like '$t' - chatrestore lists them" -ForegroundColor Yellow; return }
    if ($hits.Count -gt 1) {
        Write-Host "  '$t' matches $($hits.Count) archived chats - type more of the title, or its id:" -ForegroundColor Yellow
        foreach ($r in $hits) { Write-Host "    $($r.Id.Substring(0, [Math]::Min(8, $r.Id.Length)))  $($r.Title)" -ForegroundColor DarkGray }
        return
    }
    if (Restore-ChatArchive $hits[0]) {
        Write-Host '  reload the VS Code window to see it in the chat list' -ForegroundColor DarkGray
    }
}

Register-ArgumentCompleter -CommandName chatrestore -ParameterName Target -ScriptBlock {
    param($cmd, $param, $word)
    Set-StrictMode -Off
    $w = ([string]$word).Trim('"', "'")
    @(Get-ChatArchive) | Where-Object { -not $w -or $_.Title.IndexOf($w, [StringComparison]::OrdinalIgnoreCase) -ge 0 } |
        Select-Object -First 25 | ForEach-Object {
            $q = "'" + [System.Management.Automation.Language.CodeGeneration]::EscapeSingleQuotedStringContent($_.Title) + "'"
            [System.Management.Automation.CompletionResult]::new($q, "$($_.Title) [$($_.Provider)]", 'ParameterValue', $_.Title)
        }
}

#endregion

$script:ChatIdleSeconds = 60

function Get-ChatProjectFiles {
    # The folders this project's chats live in, not the index rows themselves.
    # A chat started since the index was built is missing from the rows, and
    # that is precisely the chat most likely to be running.
    param([switch]$AllProjects, [string]$Cwd = $PWD.Path)
    $rows = Select-ChatInProject @(Get-ChatIndex) -AllProjects:$AllProjects -Cwd $Cwd
    if (-not $rows) { return @() }
    $dirs = @($rows | ForEach-Object { Split-Path $_.Path -Parent })
    # and the folder Claude Code writes this one's chats to now: a renamed
    # project's transcripts are moved there, while the index names the old
    # folder, gone, until Sync-ChatIndex runs again
    if (-not $AllProjects) { $dirs += Join-Path (Join-Path $script:ChatClaudeHome 'projects') (Get-ChatSlug $Cwd) }
    $dirs = @($dirs | Sort-Object -Unique)
    $out = [System.Collections.Generic.List[object]]::new()
    foreach ($d in $dirs) {
        if (-not (Test-Path -LiteralPath $d)) { continue }
        foreach ($f in @(Get-ChildItem -LiteralPath $d -File -EA SilentlyContinue)) { $out.Add($f) }
    }
    return $out
}

function Get-ChatLastWritten {
    <#
    When a transcript was last written by a chat at work: its tail's newest
    record's timestamp (Get-ChatLastStamp), not the file's LastWriteTime.
    Claude writes an idle chat's file with no turn in it as its process
    starts or ends, so every tab a reload brought back read as written for a
    minute, and the reload a delete asked for next said those idle chats
    would be stopped. Only the last -Size bytes are read. -Wrote: the file's
    LastWriteTime, when the caller has it - also the answer when the tail
    holds no timestamp (an old format, a file that could not be read), and
    never exceeded.
    #>
    param([string]$Path, $Wrote = $null, [int]$Size = 65536)
    if ($null -eq $Wrote) { try { $Wrote = (Get-Item -LiteralPath $Path -EA Stop).LastWriteTime } catch { return $null } }
    $text = try { Read-ChatqTail $Path $Size } catch { return $Wrote }
    $at = Get-ChatLastStamp $text $Wrote
    if ($at) { return $at }
    return $Wrote
}

function Test-ChatTranscriptBusy {
    # Whether a transcript is parked mid-turn. $true mid-turn, $false finished,
    # $null cannot tell.
    #
    # This exists because mtime is blind to the two states that matter most: a
    # session waiting on a permission prompt, and one sitting inside a long tool
    # call. Neither writes anything, so both look finished after a minute - and
    # reloading either one throws away the pending prompt or the answer.
    # The last record carrying a message says where the turn actually got to.
    param([string]$Path)
    if ($Path -notlike '*.jsonl') { return $null }   # Claude's format only
    $c = Read-ChatChunk -Path $Path -Size 32768
    if (-not $c) { return $null }
    $text = if ($c.Split) { $c.Tail } else { $c.Head }
    # TrimStart the BOM: a chunk taken from the head of a file carries it into
    # the first line, and U+FEFF is not whitespace, so Trim leaves it there and
    # ConvertFrom-Json rejects the line
    $lines = @($text -split "`r?`n" |
        ForEach-Object { $_.TrimStart([char]0xFEFF).Trim() } |
        Where-Object { $_ })
    for ($i = $lines.Count - 1; $i -ge 0; $i--) {
        $o = try { $lines[$i] | ConvertFrom-Json } catch { $null }
        # ai-title, mode and atis-latch trail a turn and say nothing about it,
        # so walk back past them to the last real message
        if (-not $o -or -not $o.message) { continue }
        if ($o.type -eq 'assistant') {
            # tool_use is the agent waiting on a tool - which includes waiting
            # on you to allow one, or to answer a question it asked
            return ($o.message.stop_reason -eq 'tool_use')
        }
        if ($o.type -eq 'user') { return $true }     # a reply is owed
        return $null
    }
    return $null
}

# Deferred: DEFERRED.md "A cheaper look at a window's chats"
function Get-ChatBackgroundTasks {
    # The workflows and background agents a Claude chat started that have not
    # reported back: their task ids. The turn that starts one ends at once, so
    # the transcript reads as finished and Claude calls the chat idle while the
    # work goes on - its agents write only under <id>/subagents/. A reload
    # kills all of it along with the chat's process.
    #
    # A start is a tool result whose toolUseResult is 'async_launched', with a
    # taskId (a workflow) or an agentId (an agent); SendMessage waking a
    # stopped agent is a resumedAgentId. An end is a <task-notification>
    # naming the same task id - completed, failed, stopped - or TaskStop's
    # result naming it, which leaves no notification. A workflow can end with
    # neither: through Claude Code 2.1.283 an interrupt of the turn that
    # started it killed it, silently, and only its run record says so
    # (Step-ChatBackgroundLine). 2.1.291 lets it run on past the interrupt.
    #
    # Only starts after $Since count: the work dies with the process that ran
    # it, so one from before the chat was last opened is gone whether or not
    # it ever reported. A background shell is left out on purpose - as often a
    # server that never ends, which would hold the chat busy for good. The
    # overlay, which only shows, counts one (Select-ChatBackgroundOpen -Shells),
    # and so does a queued run's wait, for 20 minutes at most
    # (Resolve-ChatqLiveAction).
    # -SkipPrint leaves out the starts a print-mode run wrote: claude -p stamps
    # every record entrypoint sdk-cli - chatq's queued runs among them - where
    # a window's says claude-vscode and a terminal's cli. That run has ended,
    # and its work died with it. Only the caller can tell it has ended - no
    # print-mode process of the chat still alive (Test-ChatPrintLive) - and a
    # start the chat's own window made stays counted whenever it was made.
    param([string]$Path, [datetime]$Since = [datetime]::MinValue, [switch]$SkipPrint)
    $open = Read-ChatBackgroundOpen $Path
    if ($null -eq $open) { return }
    return @(Select-ChatBackgroundOpen $open $Since -SkipPrint:$SkipPrint -SessionDir (Get-ChatSessionDir $Path) | ForEach-Object { $_.Id })
}

function Read-ChatBackgroundOpen {
    # A transcript read whole through Step-ChatBackgroundLine: every start it
    # holds that nothing in it ended, for Select-ChatBackgroundOpen to judge.
    # $null when it cannot be opened - it can vanish mid-scan.
    param([string]$Path)
    $open = [ordered]@{}
    try { $fs = Open-ChatRead $Path } catch { return $null }
    try {
        $sr = [System.IO.StreamReader]::new($fs, [System.Text.Encoding]::UTF8)
        try {
            while ($null -ne ($line = $sr.ReadLine())) { Step-ChatBackgroundLine $open $line }
        }
        finally { $sr.Dispose() }
    }
    finally { $fs.Dispose() }
    return $open
}

# the words a transcript line needs for Step-ChatBackgroundLine to have
# anything to do with it: a start, a TaskStop's result, a notification
$script:ChatBackgroundWords = @('"async_launched"', '"resumedAgentId"', '"backgroundTaskId"', '"task_type"', '<task-id>')

function Step-ChatBackgroundLine {
    <#
    One transcript line's part in the background work a chat has out
    (Get-ChatBackgroundTasks): a start puts its task id in -Open, an end
    takes it out. -Open is an ordered dictionary, id to @{ Id; At; Print;
    Kind; Run; Note }: At the start's time ($null when it names none), Print
    whether a print-mode run wrote it (entrypoint sdk-cli), Kind workflow,
    agent, shell - a Bash command sent to the background, by the model or
    by its timeout - or task for a start of none of these, Run a
    workflow's run id, and Note what it is in words, where the start says
    (an agent's description, a workflow's name). A later start of the same id - SendMessage waking the
    agent - stands in for the earlier: the work runs in the process that
    woke it. The ends a line can hold: a <task-notification> naming the id
    (its copies in queued_command and queue-operation records too), and a
    TaskStop result, which stops a task and writes no notification. Which
    starts count - since when, whose, shells or not - and a workflow's run
    record are Select-ChatBackgroundOpen's to judge, so one reading serves
    every caller, the overlay's across its passes. -Cut: the notice Claude
    Code writes as it opens a chat again, for work that "didn't finish
    before the previous session ended", is no end - the cut-off look asks
    what the window took with it (Get-ChatRestartCutOffs).
    #>
    param([System.Collections.Specialized.OrderedDictionary]$Open, [string]$Line, [switch]$Cut)
    # a cheap look first: most lines are none of these, and parsing each one
    # would be the whole cost of a long chat
    $start = $Line.IndexOf('"async_launched"', [StringComparison]::Ordinal) -ge 0 -or
        $Line.IndexOf('"resumedAgentId"', [StringComparison]::Ordinal) -ge 0 -or
        $Line.IndexOf('"backgroundTaskId"', [StringComparison]::Ordinal) -ge 0
    $stop = $Open.Count -and $Line.IndexOf('"task_type"', [StringComparison]::Ordinal) -ge 0
    if ($start -or $stop) {
        $o = try { $Line.TrimStart([char]0xFEFF) | ConvertFrom-Json } catch { $null }
        $r = if ($o -and $o.PSObject.Properties['toolUseResult']) { $o.toolUseResult } else { $null }
        if ($r -isnot [System.Management.Automation.PSCustomObject]) { $r = $null }
        $id = $null
        $kind = 'task'
        $run = $null
        if ($r -and $r.PSObject.Properties['status'] -and $r.status -eq 'async_launched') {
            if ($r.PSObject.Properties['taskId'] -and $r.taskId) {
                $id = $r.taskId
                if (($r.PSObject.Properties['taskType'] -and [string]$r.taskType -eq 'local_workflow') -or $r.PSObject.Properties['workflowName']) { $kind = 'workflow' }
                if ($r.PSObject.Properties['runId'] -and $r.runId) { $run = [string]$r.runId }
            }
            elseif ($r.PSObject.Properties['agentId']) { $id = $r.agentId; $kind = 'agent' }
        }
        elseif ($r -and $r.PSObject.Properties['resumedAgentId']) { $id = $r.resumedAgentId; $kind = 'agent' }
        elseif ($r -and $r.PSObject.Properties['backgroundTaskId'] -and $r.backgroundTaskId) { $id = $r.backgroundTaskId; $kind = 'shell' }
        elseif ($r -and $r.PSObject.Properties['task_id'] -and $r.PSObject.Properties['task_type']) {
            # TaskStop's result: that task is over
            $t = [string]$r.task_id
            if ($Open.Contains($t)) { $Open.Remove($t) }
            return
        }
        if ($id) {
            $id = [string]$id
            $print = [bool]($o.PSObject.Properties['entrypoint'] -and [string]$o.entrypoint -eq 'sdk-cli')
            $at = if ($o.PSObject.Properties['timestamp']) { ConvertTo-ChatqDate $o.timestamp } else { $null }
            # what it is, in words, where the start names it: an agent's
            # description, a workflow's name - a shell's command is only in
            # the call before its result, so none
            $note = $null
            foreach ($n in 'description', 'workflowName', 'command') {
                if ($r.PSObject.Properties[$n] -and $r.$n) { $note = [string]$r.$n; break }
            }
            if ($Open.Contains($id)) { $Open.Remove($id) }
            $Open[$id] = @{ Id = $id; At = $at; Print = $print; Kind = $kind; Run = $run; Note = $note }
            return
        }
    }
    if ($Open.Count -and $Line.IndexOf('<task-id>', [StringComparison]::Ordinal) -ge 0 -and
        -not ($Cut -and $Line.IndexOf('finish before the previous session ended</summary>', [StringComparison]::Ordinal) -ge 0)) {
        foreach ($t in @($Open.Keys)) {
            if ($Line.IndexOf("<task-id>$t</task-id>", [StringComparison]::Ordinal) -ge 0) { $Open.Remove($t) }
        }
    }
}

function Get-ChatSessionDir {
    # The folder Claude Code keeps beside a chat's transcript, named by its
    # id: subagents/, workflows/, tool-results/. Pure.
    param([string]$Path)
    if (-not $Path) { return $null }
    return (Join-Path (Split-Path $Path -Parent) ([System.IO.Path]::GetFileNameWithoutExtension($Path)))
}

# How much of a transcript Get-ChatSessionSettings reads, from the end,
# before it gives up: a switch can sit at the chat's first turn, but a queued
# run must not wait on a 20 MB chat that never had one.
$script:ChatSessionScanBudget = 16777216
# the levels claude --effort takes - a session-only level is carried only as
# one of these
$script:ChatEffortLevels = @('low', 'medium', 'high', 'xhigh', 'max')
# the patterns Read-ChatEffortSay and Get-ChatSessionSettings build on their
# first call
$script:ChatSayRx = $null
$script:ChatSessionRx = $null

function Read-ChatEffortSay {
    <#
    What one /effort printed, in Claude Code's words (Get-ChatSessionSettings):
    @{ Ultracode = $true|$false|$null; Level = $true when it set the level;
    Effort = that level when it was for this session only, else $null }.
    -Version is the record's: what goes unsaid depends on it, and one that is
    not x.y.z is on neither side of 2.1.284.
    2.1.284: Ultracode is a switch of its own - "Ultracode on (this session
    only): ... Effort stays X." and "Ultracode off. Effort stays X." leave the
    level; "Set effort level to X (this session only)" is session-only,
    "(saved as your default ...)" and "(saved, though your organization ...)"
    come back by themselves; a cap names the level it set instead; auto, or a
    level CLAUDE_CODE_EFFORT_LEVEL holds, leaves nothing of the session's; a
    level set over a remote transport ends " . Ultracode off"; a status ends
    " . Ultracode on" when it is on, and without it says off.
    2.1.283 tied Ultracode to xhigh: "Set effort level to ultracode (this
    session only)" set both, its status named it as the level, and any other
    level or auto set switched it off unsaid.
    The patterns are JavaScript's, as extension.js reads the same words: \w
    and \d ASCII, \s and trim JavaScript's whitespace, case kept. Pure.
    #>
    param([string]$Text, [string]$Version)
    $x = $script:ChatSayRx
    if (-not $x) {
        # JavaScript's whitespace, what its trim takes off and its \s matches
        $space = [char[]](@(9, 10, 11, 12, 13, 32, 0xA0, 0x1680) + @(0x2000..0x200A) + @(0x2028, 0x2029, 0x202F, 0x205F, 0x3000, 0xFEFF))
        $w = -join @($space | ForEach-Object { '\u{0:x4}' -f [int]$_ })
        $s = "[$w]"
        $ns = "[^$w]"
        $b = '(?![A-Za-z0-9_])'
        $x = @{
            Space = $space
            On = [regex]('\AUltracode on' + $b)
            Off = [regex]('\AUltracode off' + $b)
            Both = [regex]('\ASet effort level to ultracode' + $b)
            Set = [regex]'\ASet effort level to ([A-Za-z0-9_]+)( \(this session only\))?'
            Cap = [regex]'\AEffort ''[^'']*'' exceeds the cap for [^;]*; set to ''([A-Za-z0-9_]+)'' instead( \(this session only\))?'
            Auto = [regex]('\AEffort level set to auto' + $b)
            Env = [regex]('\A(?:Effort set to auto|Cleared effort from settings|CLAUDE_CODE_EFFORT_LEVEL=' + $ns + '* overrides|Not applied: CLAUDE_CODE_EFFORT_LEVEL=)')
            Status = [regex]('\A(?:Current effort level: |Effort level: auto' + $b + ')')
            StatusBoth = [regex]('\ACurrent effort level: ultracode' + $b)
            OnEnd = [regex]('Ultracode on' + $s + '*\z')
            OffEnd = [regex]('Ultracode off' + $s + '*\z')
            Version = [regex]'\A([0-9]+)\.([0-9]+)\.([0-9]+)'
        }
        $script:ChatSayRx = $x
    }
    $r = @{ Ultracode = $null; Level = $false; Effort = $null }
    # 2.1.284 or later: $true, $false, or $null for a version that is not x.y.z
    $newer = $null
    $vm = $x.Version.Match([string]$Version)
    if ($vm.Success) {
        $v = @(foreach ($gi in 1, 2, 3) { $d = $vm.Groups[$gi].Value.TrimStart([char]'0'); if ($d.Length -gt 300) { [double]::PositiveInfinity } else { [double]('0' + $d) } })
        $newer = if ($v[0] -ne 2) { $v[0] -gt 2 } elseif ($v[1] -ne 1) { $v[1] -gt 1 } else { $v[2] -ge 284 }
    }
    $t = ([string]$Text).Trim($x.Space)
    if ($x.On.IsMatch($t)) { $r.Ultracode = $true; return $r }
    if ($x.Off.IsMatch($t)) { $r.Ultracode = $false; return $r }
    if ($x.Both.IsMatch($t)) { $r.Ultracode = $true; $r.Level = $true; return $r }
    # a level set, or auto: which, in 2.1.283, switched Ultracode off unsaid
    $implied = $false
    $m = $x.Set.Match($t)
    if (-not $m.Success) { $m = $x.Cap.Match($t) }
    if ($m.Success) {
        $lvl = $m.Groups[1].Value.ToLowerInvariant()
        if ($lvl -ceq 'med') { $lvl = 'medium' }
        $r.Level = $true
        if ($m.Groups[2].Success -and $script:ChatEffortLevels -ccontains $lvl) { $r.Effort = $lvl }
        $implied = $true
    }
    elseif ($x.Auto.IsMatch($t)) { $r.Level = $true; $implied = $true }
    elseif ($x.Env.IsMatch($t)) { $r.Level = $true }
    elseif ($x.Status.IsMatch($t)) {
        if ($x.OnEnd.IsMatch($t) -or $x.StatusBoth.IsMatch($t)) { $r.Ultracode = $true }
        elseif ($newer -eq $true) { $r.Ultracode = $false }
        return $r
    }
    else { return $r }
    if ($x.OffEnd.IsMatch($t)) { $r.Ultracode = $false }
    elseif ($implied -and $newer -eq $false) { $r.Ultracode = $false }
    return $r
}

function Get-ChatSessionSettings {
    <#
    What a Claude chat set for its session only, which a new process for it -
    a tab closed and opened again, a queued run - starts without:
    @{ Ultracode = $true|$false|$null; Effort = a level|$null }, $null where
    nothing says. Claude Code never saves Ultracode, nor max, nor a level
    /effort set "(this session only)"; a level from the tab's menu, or one
    /effort saved, comes back by itself and is none of this.
    The records (Get-ChatSessionRecord) are the chat's own: a print-mode
    entrypoint's (sdk-cli, sdk-ts, sdk-py) is a claude -p run's, chatq's
    among them; a subagent's is its own; a tool's result is no one's. Read
    from the end, as far as each answer needs.
    Ultracode: an /effort that said on or off, or a notice of the chat's
    (ultra_effort_enter / ultra_effort_exit), after its last prompt says it.
    Else the prompt came with no notice, and Claude Code writes one with a
    prompt only when the state changed - an enter when on and the last notice
    it can see is not one, an exit when off and it is an enter - so the
    prompt had what the nearest notice before it says. Any process's notice:
    that look back ignores the entrypoint, so a run's exit is what the chat's
    next prompt was judged against. A compaction ends what it can see, so a
    compact_boundary met first is off - but for the first, when the prompt
    came under 5 s after it: one queued while /compact ran was judged on the
    chat from before, where one typed after the compaction comes 8 s or more
    after. Neither, the file read whole: off, as every chat starts.
    Effort: max, when the latest turn a prompt of the user's started ran at
    it - the level on the turn's first assistant record, the one it started
    at - as max is never saved. Else the last /effort that set a level: its
    level, when for this session only and the latest such turn since, if
    any, ran at it. Assistant records after another user record - a task's
    notification, an interruption - are that record's turn.
    Records by their shape, never the words of a tool's output nor structure
    in a tool's input. The file is read backwards -Chunk bytes at a time, a
    line longer than that joined whole, and each line judged that can matter
    to what is still open; every line that begins in the last -Budget bytes
    (0: all), and what is not found by then is $null. Read as Latin-1, one
    char a byte, so an index in the text is one in the block; what is looked
    for is ASCII, and a string taken is decoded as UTF-8. Never throws.
    #>
    param([string]$Path, [int64]$Budget = $script:ChatSessionScanBudget, [int]$Chunk = 1048576)
    $none = @{ Ultracode = $null; Effort = $null }
    if (-not $Path -or $Budget -lt 0) { return $none }
    if ($Chunk -lt 1) { $Chunk = 1048576 }
    $x = Get-ChatSessionRx
    try { $fs = Open-ChatRead $Path } catch { return $none }
    try {
        $size = $fs.Length
        $from = [int64]0
        if ($Budget -gt 0 -and $size -gt $Budget) { $from = $size - $Budget }
        # nothing before the byte ahead of $from, which shows whether a line
        # begins at it
        $floor = [int64]0
        if ($from -gt 0) { $floor = $from - 1 }
        $latin = [System.Text.Encoding]::GetEncoding(28591)
        $ord = [StringComparison]::Ordinal
        $sdk = $script:ChatSdkEntrypoints
        # Ultracode: settled, and the last prompt ($hFound, its time), and a
        # boundary passed over. The level: settled, the level after the prompt
        # being come to ($pend), the latest turn's ($turn)
        $uc = $null; $ucDone = $false; $hFound = $false; $hTs = $null; $passedB = $false
        $ef = $null; $efDone = $false; $pend = $null; $turn = $null
        # what a line that can matter now holds, by what is still open
        $lits = $null; $sig = -1
        # a line longer than a chunk, its pieces in order. Joined with -join,
        # and never a block handed to a .NET method: pwsh 7 shows each string
        # argument of one to the antimalware scan (AMSI), some 20 ms a MB, so
        # a pattern gets a line, its head or its tail
        $carry = @()
        # the file's last piece: maybe half written, so parsed in full
        $lastOpen = $true
        $buf = $null
        $pos = $size
        :walk while ($pos -gt $floor) {
            $n = [int][Math]::Min([int64]$Chunk, $pos - $floor)
            if ($null -eq $buf -or $buf.Length -lt $n) { $buf = [byte[]]::new($n) }
            $start = $pos - $n
            [void]$fs.Seek($start, [System.IO.SeekOrigin]::Begin)
            $got = 0
            while ($got -lt $n) { $r = $fs.Read($buf, $got, $n - $got); if ($r -le 0) { break }; $got += $r }
            if ($got -lt $n) { return $none }   # cut short under us
            $pos = $start
            $text = $latin.GetString($buf, 0, $n)
            $first = $text.IndexOf([char]10)
            $end = $start -eq $floor
            if ($first -lt 0 -and -not $end) { $carry = @($text) + $carry; continue }
            $lastNl = $text.LastIndexOf([char]10)
            $cache = @{}
            $lo = $first + 1
            $hi = $lastNl
            # the chunk's lines, last first: the piece after its last newline,
            # with what was carried; the lines inside, where one can matter;
            # the piece before its first, carried on, or the file's first line
            $step = 0
            while ($step -lt 3) {
                $s2 = [int]$ucDone + 2 * [int]$hFound + 4 * [int]$efDone + 8 * [int]($null -ne $turn)
                if ($s2 -ne $sig) {
                    $sig = $s2
                    $l = [System.Collections.Generic.List[string]]::new()
                    if (-not $ucDone) {
                        $l.Add('"ultra_effort_e')
                        if ($hFound) { $l.Add('"compact_boundary"') } else { $l.Add('"local_command"') }
                    }
                    if (-not $efDone) {
                        if (-not $l.Contains('"local_command"')) { $l.Add('"local_command"') }
                        if ($null -eq $turn) { $l.Add('"effort":"'); $l.Add('"type":"user"') }
                    }
                    if (-not $ucDone -and -not $hFound -and -not $l.Contains('"type":"user"')) { $l.Add('"kind":"human"') }
                    $lits = $l.ToArray()
                }
                $last = $false
                $need = $true
                if ($step -eq 0) {
                    $step = 1
                    if ($first -lt 0) { continue }
                    if ($carry.Count) {
                        $T = $text.Substring($lastNl + 1) + (-join $carry)
                        $carry = @()
                        $ls = 0
                        $le = $T.Length
                    }
                    else { $T = $text; $ls = $lastNl + 1; $le = $n }
                    $last = $lastOpen
                    $lastOpen = $false
                    if ($le -le $ls) { continue }
                }
                elseif ($step -eq 1) {
                    $best = -1
                    if ($hi -gt $lo) {
                        foreach ($w in $lits) {
                            $c = $cache[$w]
                            if ($null -eq $c -or $c -ge $hi) { $c = $text.LastIndexOf($w, $hi - 1, $hi - $lo, $ord); $cache[$w] = $c }
                            if ($c -gt $best) { $best = $c }
                        }
                    }
                    if ($best -lt 0) { $step = 2; continue }
                    $T = $text
                    $ls = $text.LastIndexOf([char]10, $best) + 1
                    $le = $text.IndexOf([char]10, $best)
                    $hi = $ls
                    $need = $false
                }
                else {
                    $step = 3
                    if (-not $end) {
                        if ($first -ge 0) { $carry = @($text.Substring(0, $first)) + $carry }
                        continue
                    }
                    if ($from -gt 0) { continue }   # begun before the budget
                    if ($first -ge 0) { $T = $text; $ls = 0; $le = $first }
                    else {
                        $T = $text + (-join $carry)
                        $carry = @()
                        $ls = 0
                        $le = $T.Length
                        $last = $lastOpen
                    }
                    if ($le -le $ls) { continue }
                }
                if ($need) {
                    $hit = $false
                    foreach ($w in $lits) { if ($T.IndexOf($w, $ls, $le - $ls, $ord) -ge 0) { $hit = $true; break } }
                    if (-not $hit) { continue }
                }
                # the line's kind: most by their first and last keys, as
                # Claude Code orders them - a tool's result, a turn - the rest
                # parsed as far as they need
                $k = $null
                $full = $true
                if (-not $last) {
                    $hm = $x.Head.Match($T.Substring($ls, [Math]::Min($le - $ls, 4096)))
                    if (-not $hm.Success) { $full = $false }
                    else {
                        $hg = $hm.Groups
                        $ty = $hg['ty']
                        if ($ty.Success) {
                            $tv = $ty.Value
                            if ($tv -cne '"user"' -and $tv -cne '"assistant"' -and $tv -cne '"system"' -and $tv -cne '"attachment"') { $full = $false }
                            elseif ($tv -ceq '"user"' -and $hg['tr'].Success -and $hg['nk'].Value -ceq '"message"') { $full = $false }
                        }
                        elseif ($hg['nk'].Value -ceq '"message"') {
                            # a turn: its own keys follow its type, past the
                            # message and every tool's input; one named in
                            # neither end may sit between, parsed then in full
                            $p = $T.LastIndexOf('"type":"assistant"', $le - 1, $le - $ls, $ord)
                            if ($p -gt $ls -and ($T[$p - 1] -eq [char]',' -or $T[$p - 1] -eq [char]'{') -and $T.IndexOf('{"parentUuid":', $ls + 1, $p - $ls - 1, $ord) -lt 0) {
                                $tm = $x.Tail.Match($T.Substring($p, $le - $p))
                                if ($tm.Success) {
                                    $tg = $tm.Groups
                                    $mid = $ls + $hg['nk'].Index
                                    $vs = $null; $ve = $null; $vf = $null; $full = $false
                                    if ($tg['sc'].Success) { $vs = $tg['sc'].Value } elseif ($hg['sc'].Success) { $vs = $hg['sc'].Value }
                                    elseif ($T.IndexOf('"isSidechain":', $mid, $p - $mid, $ord) -ge 0) { $full = $true }
                                    if ($tg['ep'].Success) { $ve = $tg['ep'].Value } elseif ($hg['ep'].Success) { $ve = $hg['ep'].Value }
                                    elseif ($T.IndexOf('"entrypoint":', $mid, $p - $mid, $ord) -ge 0) { $full = $true }
                                    if ($tg['ef'].Success) { $vf = $tg['ef'].Value } elseif ($hg['ef'].Success) { $vf = $hg['ef'].Value }
                                    elseif ($T.IndexOf('"effort":', $mid, $p - $mid, $ord) -ge 0) { $full = $true }
                                    if (-not $full -and $vs -cne 'true' -and $vf) {
                                        $e = Read-ChatJsonText $vf
                                        if ($e -and -not ($ve -and ([Array]::IndexOf($sdk, [string](Read-ChatJsonText $ve)) -ge 0))) { $k = @{ K = 'A'; Effort = $e } }
                                    }
                                }
                            }
                        }
                    }
                }
                if ($full) { $k = Get-ChatSessionRecord ($T.Substring($ls, $le - $ls)) }
                if (-not $k) { continue }
                $kk = $k.K
                if (-not $ucDone) {
                    if (-not $hFound) {
                        if ($kk -ceq 'N' -and $k.Own) { $uc = $k.On; $ucDone = $true }
                        elseif ($kk -ceq 'S' -and $null -ne $k.S.Ultracode) { $uc = $k.S.Ultracode; $ucDone = $true }
                        elseif ($kk -ceq 'H') { $hFound = $true; $hTs = $k.Ts }
                    }
                    elseif ($kk -ceq 'N') { $uc = $k.On; $ucDone = $true }
                    elseif ($kk -ceq 'B') {
                        $d = $null
                        if ($null -ne $hTs -and $null -ne $k.Ts) { $d = $hTs - $k.Ts }
                        if (-not $passedB -and $null -ne $d -and $d -ge 0 -and $d -lt 5000) { $passedB = $true }
                        else { $uc = $false; $ucDone = $true }
                    }
                }
                if (-not $efDone) {
                    if ($kk -ceq 'A') { $pend = $k.Effort }
                    elseif ($kk -ceq 'F') { $pend = $null }
                    elseif ($kk -ceq 'H') {
                        if ($null -ne $pend -and $null -eq $turn) {
                            $turn = $pend
                            if ([string]::Equals($pend, 'max')) { $ef = 'max'; $efDone = $true }
                        }
                        $pend = $null
                    }
                    elseif ($kk -ceq 'S' -and $k.S.Level) {
                        if ($null -eq $turn) { $ef = $k.S.Effort }
                        elseif ($k.S.Effort -and [string]::Equals($k.S.Effort, $turn)) { $ef = $turn }
                        $efDone = $true
                    }
                }
                if ($ucDone -and $efDone) { break walk }
            }
        }
        if (-not $ucDone -and $from -eq 0 -and $hFound) { $uc = $false }
        return @{ Ultracode = $uc; Effort = $ef }
    }
    catch { return $none }
    finally { $fs.Dispose() }
}

function Get-ChatSessionRx {
    # Get-ChatSessionSettings' patterns, made once: Get-ChatSessionRecord,
    # Find-ChatJsonKey and Get-ChatqRunTook read by them too
    $x = $script:ChatSessionRx
    if (-not $x) {
        # JSON by pattern, one line at a time: a string; a number, true, false
        # or null; an object or array to its closing bracket, strings whole;
        # each taken whole, never given back
        $q = '"(?>[^"\\\x00-\x1f]*(?:\\(?:["\\/bfnrt]|u[0-9A-Fa-f]{4})[^"\\\x00-\x1f]*)*)"'
        $lit = '(?>-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?(?![0-9.eE+-])|true|false|null)'
        $one = "(?>$q|$lit)"
        $nest = '(?>[\{\[](?>(?:' + $q + '|[^"\{\}\[\]]+|(?<o>[\{\[])|(?<-o>[\}\]]))*)(?(o)(?!))[\}\]])'
        $any = "(?>$q|$nest|$lit)"
        $x = @{
            # the keys before the first that holds an object or array; that
            # key; and a tool's result, as the first block of the content
            Head = [regex]('\A[ \t\r]*\{(?:(?:"type":(?<ty>' + $one + ')|"isSidechain":(?<sc>' + $one + ')|"entrypoint":(?<ep>' + $one + ')|"effort":(?<ef>' + $one +
                ')|' + $q + ':' + $one + '),)*(?:(?<nk>' + $q + '):(?<tr>\{(?:' + $q + ':' + $one + ',)*"content":\[\{(?:' + $q + ':' + $one + ',)*"type":"tool_result")?)?')
            # an assistant record's keys from its type to the end
            Tail = [regex]('\A"type":"assistant"(?:,(?:"isSidechain":(?<sc>' + $any + ')|"entrypoint":(?<ep>' + $any + ')|"effort":(?<ef>' + $any + ')|' + $q + ':' + $any + '))*\}[ \t\r]*\z')
            Obj = [regex]('\A[ \t\r]*\{(?:(?<k>' + $q + '):(?<v>' + $any + ')(?:,(?<k>' + $q + '):(?<v>' + $any + '))*)?\}[ \t\r]*\z')
            Arr = [regex]('\A\[(?:(?<e>' + $any + ')(?:,(?<e>' + $any + '))*)?\]\z')
            Out = [regex]'<local-command-stdout>([\s\S]*?)</local-command-stdout>'
        }
        $script:ChatSessionRx = $x
    }
    return $x
}

function Get-ChatSessionRecord {
    <#
    One transcript line as Get-ChatSessionSettings counts it, or $null:
    @{ K = 'N' (an Ultracode notice, any process's: On, Own) | 'B'
    (compact_boundary: Ts) | 'S' (the chat's /effort that said something:
    S, Read-ChatEffortSay's) | 'H' (a prompt the user typed or pasted: Ts) |
    'F' (another user record of the chat's) | 'A' (a turn of the chat's:
    Effort) }. Ts: JavaScript's Date.parse of its timestamp, $null for NaN.
    JSON.parse's reading, by pattern and only as deep as the kind needs - a
    record can run to megabytes. $Line is read as Latin-1, one char a byte.
    #>
    param([string]$Line)
    $x = $script:ChatSessionRx
    $m = $x.Obj.Match($Line)
    if (-not $m.Success) { return $null }
    # its keys, case kept; the last of a repeat, as JSON.parse keeps it
    $f = [hashtable]::new()
    $ks = $m.Groups['k'].Captures
    $vs = $m.Groups['v'].Captures
    for ($i = 0; $i -lt $ks.Count; $i++) {
        $kv = $ks[$i].Value
        if ($kv.IndexOf([char]'\') -ge 0) { $kv = Read-ChatJsonText $kv } else { $kv = $kv.Substring(1, $kv.Length - 2) }
        $f[$kv] = $vs[$i]
    }
    # false, null, 0 and "": what JavaScript takes as not there
    $falsy = '\A(?:false|null|""|-?0(?:\.0+)?(?:[eE][+-]?[0-9]+)?)\z'
    if ($f['isSidechain'] -and $f['isSidechain'].Value -ceq 'true') { return $null }
    $ep = $null
    if ($f['entrypoint']) { $ep = Read-ChatJsonText $f['entrypoint'].Value }
    $own = -not ($null -ne $ep -and ([Array]::IndexOf($script:ChatSdkEntrypoints, $ep) -ge 0))
    $type = $null
    if ($f['type']) { $type = Read-ChatJsonText $f['type'].Value }
    $sub = $null
    if ($f['subtype']) { $sub = Read-ChatJsonText $f['subtype'].Value }
    if ([string]::Equals($type, 'attachment') -and $f['attachment']) {
        $at = Find-ChatJsonKey $f['attachment'].Value 'type'
        if ($at) { $at = Read-ChatJsonText $at }
        if ([string]::Equals($at, 'ultra_effort_enter') -or [string]::Equals($at, 'ultra_effort_exit')) { return @{ K = 'N'; Own = $own; On = ([string]::Equals($at, 'ultra_effort_enter')) } }
    }
    if ([string]::Equals($type, 'system') -and [string]::Equals($sub, 'compact_boundary')) {
        $ts = $null
        if ($f['timestamp']) { $ts = ConvertFrom-ChatIsoTime (Read-ChatJsonText $f['timestamp'].Value) }
        return @{ K = 'B'; Ts = $ts }
    }
    if (-not $own) { return $null }
    if ([string]::Equals($type, 'system') -and [string]::Equals($sub, 'local_command') -and $f['content'] -and $Line[$f['content'].Index] -eq [char]'"') {
        # /effort's output; a version that names no command, by the words alone
        $cr = $f['commandRun']
        if ($cr -and $cr.Value -cnotmatch $falsy) {
            $cc = Find-ChatJsonKey $cr.Value 'command'
            if (-not $cc -or -not [string]::Equals((Read-ChatJsonText $cc), 'effort')) { return $null }
        }
        $om = $x.Out.Match([string](Read-ChatJsonText $f['content'].Value))
        if (-not $om.Success) { return $null }
        $ver = $null
        if ($f['version']) { $ver = Read-ChatJsonText $f['version'].Value }
        $say = Read-ChatEffortSay -Text $om.Groups[1].Value -Version $ver
        if ($null -eq $say.Ultracode -and -not $say.Level) { return $null }
        return @{ K = 'S'; S = $say }
    }
    if ([string]::Equals($type, 'assistant')) {
        $e = $null
        if ($f['effort']) { $e = Read-ChatJsonText $f['effort'].Value }
        if ($e) { return @{ K = 'A'; Effort = $e } }
        return $null
    }
    if ([string]::Equals($type, 'user')) {
        $msg = $f['message']
        if ($msg) {
            # a tool's result: a block of its content (only structure has the
            # words, a string's quotes being escaped)
            $c = Find-ChatJsonKey $msg.Value 'content'
            if ($c -and $c[0] -eq [char]'[' -and $c.IndexOf('"type":"tool_result"', [StringComparison]::Ordinal) -ge 0) {
                foreach ($b in $x.Arr.Match($c).Groups['e'].Captures) {
                    $bt = Find-ChatJsonKey $b.Value 'type'
                    if ($bt -and [string]::Equals((Read-ChatJsonText $bt), 'tool_result')) { return $null }
                }
            }
        }
        $meta = [bool]($f['isMeta'] -and $f['isMeta'].Value -cnotmatch $falsy)
        $o = $f['origin']
        if ($o -and -not $meta -and -not ($f['isCompactSummary'] -and $f['isCompactSummary'].Value -cnotmatch $falsy)) {
            $ok = Find-ChatJsonKey $o.Value 'kind'
            if ($ok -and [string]::Equals((Read-ChatJsonText $ok), 'human')) {
                $ts = $null
                if ($f['timestamp']) { $ts = ConvertFrom-ChatIsoTime (Read-ChatJsonText $f['timestamp'].Value) }
                return @{ K = 'H'; Ts = $ts }
            }
        }
        if ($meta) { return $null }
        return @{ K = 'F' }
    }
    return $null
}

function Find-ChatJsonKey {
    # One key's value in a JSON object's text, by pattern
    # (Get-ChatSessionRecord): the value's JSON text, the last where the key
    # repeats; $null for no such key, or no object
    param([string]$Json, [string]$Key)
    if ($Json.Length -lt 2 -or $Json[0] -ne [char]'{') { return $null }
    $m = $script:ChatSessionRx.Obj.Match($Json)
    if (-not $m.Success) { return $null }
    $ks = $m.Groups['k'].Captures
    $want = '"' + $Key + '"'
    $hit = -1
    for ($i = 0; $i -lt $ks.Count; $i++) {
        $kv = $ks[$i].Value
        if ([string]::Equals($kv, $want) -or ($kv.IndexOf([char]'\') -ge 0 -and [string]::Equals((Read-ChatJsonText $kv), $Key))) { $hit = $i }
    }
    if ($hit -lt 0) { return $null }
    return $m.Groups['v'].Captures[$hit].Value
}

function Read-ChatJsonText {
    # A JSON string token's text, the token read as Latin-1 (one char a byte):
    # its bytes as UTF-8, its escapes undone; $null for a token that is no
    # string
    param([string]$Token)
    if ($Token.Length -lt 2 -or $Token[0] -ne [char]'"') { return $null }
    $s = $Token.Substring(1, $Token.Length - 2)
    if ($s -match '[^\x00-\x7f]') { $s = [System.Text.Encoding]::UTF8.GetString([System.Text.Encoding]::GetEncoding(28591).GetBytes($s)) }
    if ($s.IndexOf([char]'\') -ge 0) { try { $s = [regex]::Unescape($s) } catch { return $null } }
    return $s
}

function ConvertFrom-ChatIsoTime {
    # JavaScript's Date.parse of a timestamp as Claude Code writes them
    # (toISOString): ms since 1970, or $null where it gives NaN
    param([string]$Text)
    $m = [regex]::Match([string]$Text, '\A([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.([0-9]+))?)?(Z|([+-])([0-9]{2}):([0-9]{2}))\z')
    if (-not $m.Success) { return $null }
    $g = $m.Groups
    $sec = 0
    if ($g[6].Success) { $sec = [int]$g[6].Value }
    try { $t = [DateTimeOffset]::new([int]$g[1].Value, [int]$g[2].Value, [int]$g[3].Value, [int]$g[4].Value, [int]$g[5].Value, $sec, [TimeSpan]::Zero) }
    catch { return $null }
    $ms = [double]$t.ToUnixTimeMilliseconds()
    if ($g[7].Success) { $ms += [double](($g[7].Value + '00').Substring(0, 3)) }
    if ($g[9].Success) {
        $off = ([double]$g[10].Value * 60 + [double]$g[11].Value) * 60000
        if ($g[9].Value -eq '+') { $ms -= $off } else { $ms += $off }
    }
    return $ms
}

function Get-ChatUltracode {
    # Whether a Claude chat last had Ultracode on: $true, $false, or $null
    # when nothing says - Get-ChatSessionSettings' Ultracode
    param([string]$Path, [int64]$Budget = $script:ChatSessionScanBudget)
    return (Get-ChatSessionSettings $Path $Budget).Ultracode
}

# Test-ChatAgentDone's answers by file, length and write time
$script:ChatAgentDoneCache = @{}

function Test-ChatAgentDone {
    <#
    Has a background agent finished, by its own transcript
    (<chat>/subagents/agent-<id>.jsonl)? $true once its last message is the
    model's, stopped with end_turn or stop_sequence - what every unannounced
    finish here ended on; $false otherwise: a tool call, the result owed the
    model, a block still streaming (Claude Code writes those with no stop
    reason), max_tokens, or a refusal, after which Claude Code tries the turn
    again on a fallback model with nothing written between - once for 5
    minutes. $null with no file to tell by, or no whole message in its last
    16 MB. The notification is not enough: an agent whose output the model
    already took (TaskOutput, a resume) can finish and never be announced -
    eleven agent runs in the transcripts here, seven started and four wakes
    of one more, every one of them finished.
    -After: the start being judged. A file untouched since holds only what
    came before it - SendMessage waking the agent has not reached it yet -
    and says nothing of this run: $false.
    #>
    param([string]$Path, $After)
    if (-not $Path) { return $null }
    $fi = [System.IO.FileInfo]::new($Path)
    if (-not $fi.Exists) { return $null }
    if ($After -is [datetime] -and $fi.LastWriteTime -lt $After) { return $false }
    $key = "$Path|$($fi.Length)|$($fi.LastWriteTimeUtc.Ticks)"
    if ($script:ChatAgentDoneCache.ContainsKey($key)) { return $script:ChatAgentDoneCache[$key] }
    $done = Read-ChatLastWord $Path
    if ($null -eq $done) { return $null }   # nothing kept: it is asked again
    if ($script:ChatAgentDoneCache.Count -gt 256) { $script:ChatAgentDoneCache.Clear() }
    $script:ChatAgentDoneCache[$key] = $done
    return $done
}

function Read-ChatLastWord {
    <#
    Test-ChatAgentDone's reading: the transcript's last whole record that
    carries a message, from its end - 64 KB, then 1 MB, then 16 MB back, as
    far as it takes to hold that record whole. An agent's last word can be a
    report of 50 KB, and records of 80 KB can follow it, so no fixed tail
    will do. Read by its words, not parsed: Windows PowerShell's
    ConvertFrom-Json refuses some real records whole (keys that differ only
    in case, in a tool's input). The message's role is the first "role" in
    its line - nothing before the message names one - and its stop reason
    the last "stop_reason", which follows the content; either one inside a
    string is escaped, and so never read. $true done, $false not, $null
    when the last 16 MB hold no whole message record.
    #>
    param([string]$Path)
    $fs = try { Open-ChatRead $Path } catch { $null }
    if (-not $fs) { return $null }
    try {
        $len = $fs.Length
        foreach ($size in 64KB, 1MB, 16MB) {
            $take = [int][Math]::Min([int64]$size, $len)
            $lines = (Read-ChatTextAt $fs ($len - $take) $take) -split "`n"
            # the first line is a piece of one, unless this reached the start
            $low = if ($take -lt $len) { 1 } else { 0 }
            for ($i = $lines.Count - 1; $i -ge $low; $i--) {
                $l = $lines[$i]
                if ($l.IndexOf('"message":{', [StringComparison]::Ordinal) -lt 0) { continue }
                $role = [regex]::Match($l, '"role":"(assistant|user)"')
                if (-not $role.Success) { continue }
                if ($role.Groups[1].Value -eq 'user') { return $false }
                $sr = [regex]::Match($l, '"stop_reason":(?:null|"([a-z_]+)")', [System.Text.RegularExpressions.RegexOptions]::RightToLeft)
                return [bool]($sr.Success -and $sr.Groups[1].Value -in 'end_turn', 'stop_sequence')
            }
            if ($take -ge $len) { return $false }   # the whole file, and not a message in it
        }
        return $null
    }
    catch { return $null }
    finally { $fs.Dispose() }
}

function Select-ChatBackgroundOpen {
    <#
    The starts in -Open (Step-ChatBackgroundLine) that can still be at work:
    made since -Since - the work dies with the process that ran it - and,
    with -SkipPrint, none a print-mode run made. A shell only with -Shells:
    whether one still runs is the process tree's to say (the overlay's
    Get-ChatShellChildCount), since one ended from the task list leaves no
    mark in the transcript. -SessionDir (Get-ChatSessionDir) holds what ends the
    rest when no notification does:
      workflow  workflows/<run id>.json, which Claude Code writes as a run
                ends - completed, failed or killed - and not before; only
                one written since the start counts, as a resumed run keeps
                its run id. Through Claude Code 2.1.283 an interrupt of the
                turn that started one killed it and wrote no notification;
                2.1.291 lets it run on. A run that ended during that turn
                can go unannounced too. Fifteen here, every one with its
                record.
      agent     subagents/agent-<id>.jsonl, finished (Test-ChatAgentDone).
    Oldest first.
    #>
    param([System.Collections.Specialized.OrderedDictionary]$Open, [datetime]$Since = [datetime]::MinValue, [switch]$SkipPrint,
        [switch]$Shells, [string]$SessionDir)
    if (-not $Open) { return }
    foreach ($t in @($Open.Values)) {
        if ($SkipPrint -and $t.Print) { continue }
        if ($t.At -and $t.At -lt $Since) { continue }
        if ($t.Kind -eq 'shell' -and -not $Shells) { continue }
        if ($SessionDir) {
            if ($t.Kind -eq 'workflow' -and $t.Run) {
                # written since this start: a resumed run keeps its run id, and
                # the record of the run it resumes is there all along. A
                # second's slack for the start's own record, stamped just after
                # the run began.
                $rf = [System.IO.FileInfo]::new((Join-Path (Join-Path $SessionDir 'workflows') "$($t.Run).json"))
                if ($rf.Exists -and (-not $t.At -or $rf.LastWriteTime -ge $t.At.AddSeconds(-1))) { continue }
            }
            if ($t.Kind -eq 'agent' -and (Test-ChatAgentDone (Join-Path (Join-Path $SessionDir 'subagents') "agent-$($t.Id).jsonl") $t.At)) { continue }
        }
        $t
    }
}

# Deferred: DEFERRED.md "A cheaper look at a window's chats"
function Update-ChatBackgroundScan {
    <#
    Get-ChatBackgroundTasks' reading, kept up to date a piece at a time:
    -State (a hashtable kept between calls) holds the transcript's path, how
    far it has been read - always to a line's end - and what is out so far
    (Open, as Step-ChatBackgroundLine keeps it). Each call reads on from
    there a piece at a time until it is -MaxBytes on - up to a piece more -
    and a line longer than a piece on to its end. A line still being
    written, with no newline yet, waits for the next call.
    A transcript that shrank, or another path, is read again from the start.
    Done says every whole line of it has been read. A Cut the caller put in
    it is Step-ChatBackgroundLine's -Cut. The overlay asks every 2 s, on
    the thread the Windows panel draws on, so only the lines that can start
    or end something are parsed at all: each piece is searched as one
    string, and a line is taken out only where a word it needs is in it.
    A piece is 40 KB, or -MaxBytes if less, cut at a line's end, so its
    string stays off the large object heap - 85,000 bytes, 42,500
    characters - which only a full collection frees, and which is left in
    holes rather than compacted: one 8 MB piece, the first look at a long
    chat gone idle, left the overlay's 80 MB bigger through every
    collection after. A line longer than a piece is searched a piece at a
    time, and read whole only if a word is in it.
    #>
    param([hashtable]$State, [string]$Path, [int64]$MaxBytes = 8MB)
    if ($State.Path -ne $Path -or $null -eq $State.Open) {
        $State.Path = $Path; $State.Offset = [int64]0; $State.Open = [ordered]@{}; $State.Done = $false
    }
    $fs = try { Open-ChatRead $Path } catch { $null }   # can vanish mid-scan
    if (-not $fs) { return }
    try {
        $len = $fs.Length
        if ($len -lt $State.Offset) { $State.Offset = [int64]0; $State.Open = [ordered]@{} }
        if ($len -le $State.Offset) { $State.Done = $true; return }
        $null = $fs.Seek($State.Offset, [System.IO.SeekOrigin]::Begin)
        $from = $State.Offset
        $keep = 0   # a word cut in two by a piece's end is whole in the next
        foreach ($w in $script:ChatBackgroundWords) { $keep = [Math]::Max($keep, $w.Length - 1) }
        # never so small that what is kept for a cut word leaves no room to move on
        $buf = [byte[]]::new([int][Math]::Max(4 * $keep, [Math]::Min(40KB, $MaxBytes)))
        $starts = [System.Collections.Generic.SortedSet[int]]::new()
        $at = $State.Offset   # where in the file $buf starts
        $have = 0             # and how much of it is read
        $long = [int64]-1     # where a line longer than a piece starts, while in one
        $hit = $false         # and whether a word is in it so far
        $eof = $false
        while (-not $eof -and $State.Offset - $from -lt $MaxBytes) {
            while ($have -lt $buf.Length) {
                $got = $fs.Read($buf, $have, $buf.Length - $have)
                if ($got -le 0) { $eof = $true; break }
                $have += $got
            }
            $cut = if ($have) { [Array]::LastIndexOf($buf, [byte]10, $have - 1, $have) } else { -1 }
            # nothing but a line still being written
            if ($cut -lt 0 -and $eof) { break }
            $first = 0
            if ($cut -lt 0 -or $long -ge 0) {
                # in a line longer than a piece
                if ($long -lt 0) { $long = $at; $hit = $false }
                $end = if ($cut -lt 0) { $have } else { [Array]::IndexOf($buf, [byte]10, 0, $have) }
                if (-not $hit) {
                    $piece = [System.Text.Encoding]::UTF8.GetString($buf, 0, $end)
                    foreach ($w in $script:ChatBackgroundWords) { if ($piece.IndexOf($w, [StringComparison]::Ordinal) -ge 0) { $hit = $true } }
                }
                if ($cut -lt 0) {
                    [Array]::Copy($buf, $have - $keep, $buf, 0, $keep)
                    $at += $have - $keep
                    $have = $keep
                    continue
                }
                if ($hit) {
                    # read again whole: the one string here that can be big
                    $line = Read-ChatTextAt $fs $long ([int]($at + $end - $long))
                    $null = $fs.Seek($at + $have, [System.IO.SeekOrigin]::Begin)
                    Step-ChatBackgroundLine $State.Open ($line.TrimEnd([char]13)) -Cut:([bool]$State.Cut)
                }
                $long = [int64]-1
                $first = $end + 1
            }
            if ($cut -ge $first) {
                # the lines that hold a start, or an end once anything is
                # out, in the order they were written
                $text = [System.Text.Encoding]::UTF8.GetString($buf, $first, $cut + 1 - $first)
                $starts.Clear()
                foreach ($w in $script:ChatBackgroundWords) {
                    $i = 0
                    while (($i = $text.IndexOf($w, $i, [StringComparison]::Ordinal)) -ge 0) {
                        $null = $starts.Add($text.LastIndexOf([char]10, $i) + 1)
                        $i += $w.Length
                    }
                }
                foreach ($s in $starts) {
                    $e = $text.IndexOf([char]10, $s)
                    if ($e -lt 0) { $e = $text.Length }
                    Step-ChatBackgroundLine $State.Open $text.Substring($s, $e - $s).TrimEnd([char]13) -Cut:([bool]$State.Cut)
                }
            }
            $State.Offset = $at + $cut + 1
            $have -= $cut + 1
            [Array]::Copy($buf, $cut + 1, $buf, 0, $have)
            $at = $State.Offset
        }
        # Done: read to the end of the file, but for a last line still being
        # written - which Claude Code leaves only for a moment, and which
        # would otherwise leave nearly every look at a live chat undone
        $State.Done = $fs.Position -ge $len
    }
    finally { $fs.Dispose() }
}

function Test-ChatPrintLive {
    # Is a print-mode claude of this chat alive - a claude -p going into it
    # right now? While one is, what it starts is not dead work, and a window
    # shown the chat fresh would load it part way. Told by a kind that is not
    # interactive, or by an SDK's entrypoint (sdk-cli, sdk-ts, sdk-py) under
    # the kind interactive: Claude Code 2.1.283 registers a claude -p that
    # way (S38 item 5), whoever started it - a queued run, a phone reply, or
    # someone's own script. An entry naming neither is taken for
    # interactive, as everywhere else.
    param([object[]]$Live, [string]$SessionId)
    foreach ($e in @($Live)) {
        if (-not $e -or [string](Get-ChatField $e 'SessionId') -ne $SessionId) { continue }
        $k = [string](Get-ChatField $e 'Kind')
        if ($k -and $k -ne 'interactive') { return $true }
        if ([string](Get-ChatField $e 'Entrypoint') -cin $script:ChatSdkEntrypoints) { return $true }
    }
    return $false
}

# Deferred: DEFERRED.md "A cheaper look at a window's chats"
function Test-ChatIdle {
    # $true idle, $false active, $null when it cannot be told - and $null stays
    # distinct, because "safe to reload" guessed wrong costs someone an answer.
    # -Except leaves one transcript out of what the files alone say: the chat a
    # queued run just wrote to, which would read as live for the next minute.
    # What Claude says of that chat's own open process still counts - after
    # the run it can only be a window's, and that may be busy. -ConfigDir is
    # the Claude home whose open sessions to ask, a job's own when it has one.
    # -Live is that list already asked for, so one judgement never asks twice.
    # Background work a print-mode run started - a queued run's - is left out
    # once no such run of that chat is alive: it died with its process.
    param([int]$Seconds = $script:ChatIdleSeconds, [switch]$AllProjects, [string]$Cwd = $PWD.Path, [string]$Except,
        [string]$ConfigDir = $env:CLAUDE_CONFIG_DIR, [object[]]$Live)
    $files = @(Get-ChatProjectFiles -AllProjects:$AllProjects -Cwd $Cwd)
    if (-not $files) { return $null }

    # first, what Claude says of the chats it has open: busy is a turn in
    # flight, waiting a permission prompt. A turn that started a workflow or a
    # background agent has ended, though, and reads idle there - so those
    # chats are also searched for work that has not reported back.
    $byId = @{}
    foreach ($f in $files) { if ($f.Extension -eq '.jsonl') { $byId[$f.BaseName] = $f } }
    $sessions = if ($PSBoundParameters.ContainsKey('Live')) { @($Live) } else { @(Get-ChatqLiveSessions $ConfigDir) }
    # A chat open here whose transcript is not among the files - the index
    # still names a renamed project's old folder, say - is told ours by its
    # cwd: the entry's, else the registry's (claude agents gives none). Ours
    # and at work is active whatever its file; idle, its file is looked for
    # where Claude Code put it, and none anywhere has started nothing. One
    # at work whose cwd cannot be had leaves the answer at "cannot tell":
    # never idle on a guess.
    $claudeDir = Get-ChatqHomeDir 'claude' $ConfigDir
    $slug = Get-ChatSlug $Cwd
    $cwdOf = $null
    $unsure = $false
    foreach ($s in $sessions) {
        if (-not $s) { continue }
        $f = $byId[[string]$s.SessionId]
        if (-not $f) {
            $sc = [string](Get-ChatField $s 'Cwd')
            if (-not $sc -and -not $AllProjects) {
                if ($null -eq $cwdOf) {
                    $cwdOf = @{}
                    foreach ($e in @(Read-ChatqSessionRegistry (Join-Path $claudeDir 'sessions'))) { $cwdOf[[string]$e.SessionId] = $e.Cwd }
                }
                $sc = [string]$cwdOf[[string]$s.SessionId]
            }
            if (-not $AllProjects) {
                if (-not $sc) { if ($s.Status -in 'busy', 'waiting') { $unsure = $true }; continue }
                if ((Get-ChatSlug $sc) -ne $slug) { continue }
            }
            if ($s.Status -in 'busy', 'waiting') { return $false }
            $p = Find-ChatOverlayTranscript $claudeDir $sc ([string]$s.SessionId)
            $f = if ($p) { Get-Item -LiteralPath $p -EA SilentlyContinue }
            if (-not $f) { continue }
        }
        if ($s.Status -in 'busy', 'waiting') { return $false }
        $since = Get-ChatqEntryStart $s
        # untouched since this process started: it has started nothing
        if ($f.LastWriteTime -lt $since) { continue }
        $skip = -not (Test-ChatPrintLive $sessions ([string]$s.SessionId))
        if (@(Get-ChatBackgroundTasks $f.FullName $since -SkipPrint:$skip).Count) { return $false }
    }

    # then the transcripts themselves - all there is to go on for Codex, or a
    # Claude too old to keep that list. Anything written just now is live -
    # by a record of a turn: a tab a reload brought back touches its file
    # with none (Get-ChatLastWritten)
    if ($Except) { $files = @($files | Where-Object { $_.FullName -ne $Except }) }
    $cut = (Get-Date).AddSeconds(-$Seconds)
    foreach ($f in $files) { if (Test-ChatWrittenSince $f.FullName $f.LastWriteTime $cut) { return $false } }

    # quiet on disk is not the same as finished, though. Only a recently
    # touched transcript can still be live, so the rest are not worth opening.
    $since = (Get-Date).AddHours(-12)
    foreach ($f in $files) {
        if ($f.LastWriteTime -lt $since) { continue }
        if ((Test-ChatTranscriptBusy $f.FullName) -eq $true) { return $false }
    }
    if ($unsure) { return $null }
    return $true
}

function Wait-ChatIdle {
    # Blocks the shell on purpose. Printing this from a background runspace is
    # what garbles the prompt - the ghost watcher stays silent for that reason -
    # so waiting where the caller can see it is the honest version.
    param([int]$Seconds = $script:ChatIdleSeconds, [switch]$AllProjects)
    $safe = '  all project chat is idle - safe to reload now'
    $state = Test-ChatIdle -Seconds $Seconds -AllProjects:$AllProjects
    if ($null -eq $state) {
        # waiting forever on a question that cannot be answered is worse than
        # saying so, and claiming "safe" here would be a guess wearing a fact
        Write-Host '  cannot tell whether a chat is active - no index, or one at work whose folder is unknown' -ForegroundColor DarkGray
        return
    }
    if ($state) {
        Write-Host $safe -ForegroundColor Green
        return
    }
    Write-Host "  waiting for project chat to go quiet for ${Seconds}s - Ctrl+C to stop" -ForegroundColor DarkGray
    while (($state = Test-ChatIdle -Seconds $Seconds -AllProjects:$AllProjects) -eq $false) {
        Start-Sleep -Seconds 5
    }
    # $null part way through is "cannot tell" too, never "safe"
    if ($null -eq $state) {
        Write-Host '  cannot tell whether a chat is active - check it before reloading' -ForegroundColor DarkGray
        return
    }
    Write-Host $safe -ForegroundColor Green
}

function Write-ChatReloadRequest {
    # Left for the extension in extension/, if it is installed. Harmless when it
    # is not: an unread file in data/. The cwd is what lets each window decide
    # whether the delete was for its own workspace - so the background watcher
    # passes the job's folder, never its own. Kind is 'deleted' for chatrm,
    # 'archived' for chatarchive and 'ran' for a queued prompt that ran into a
    # chat still open in a window.
    # Busy is $true when a chat in the project was still working as the
    # request went out - the window then warns instead of offering a plain
    # Reload, and never reloads by itself. Away is $true when nobody had used
    # the PC for a while: after a queued run, only then may the window reload
    # without asking. $null is "not judged", for both.
    # A run into a chat names it too (-SessionId), so the window can show
    # that chat fresh rather than reload: the Claude home it lives under
    # (-ConfigHome), what became of its old process (-OldProcess, see
    # Stop-ChatIdleProcess) and the VS Code windows that held it (-HostPids),
    # and its transcript where known (-Transcript), which the window mends
    # before it opens the chat, if Claude Code has left it out of its lists.
    # Without -SessionId the request's own fields are what 0.5.0 wrote; the
    # file may also carry the few written just before it under earlier
    # (Save-ChatRequest), which an older extension never reads.
    # -Auto: the run was auto-continue's, and the window words its offer so
    # -HandoverPids: the windows a handover asked to close the chat's tab as
    # the run began (Invoke-ChatqHandover). Its process gone since, the end
    # of the run finds no window holding the chat - named anyway, so only the
    # window that closed its tab acts, and not every window on the folder.
    # -JobId: the run's job, which that window's live view of it is keyed by.
    # -CloseTabs: on a delete or an archive, the windows that had the chat
    # as a tab, each asked to close it (Get-ChatCloseTabs); left out when
    # there are none. sessionId and hostPids stay unset on either all the
    # same, so the reload ask goes as it always did.
    param([string]$Title, [string]$Cwd = (Get-Location).Path, [string]$Kind = 'deleted', $Busy = $null, $Away = $null,
        [string]$SessionId, [string]$ConfigHome, [string]$OldProcess, [int[]]$HostPids = @(), [string]$Transcript,
        [switch]$Auto, [int[]]$HandoverPids = @(), [string]$JobId, [object[]]$CloseTabs = @())
    $req = [ordered]@{
        id    = [guid]::NewGuid().ToString()
        kind  = $Kind
        cwd   = $Cwd
        title = $Title
        busy  = $Busy
        away  = $Away
    }
    if ($SessionId) {
        $req.sessionId = $SessionId
        $req.home = $(if ($ConfigHome) { $ConfigHome } else { $null })
        $req.oldProcess = $(if ($OldProcess) { $OldProcess } else { 'none' })
        $hp = [int[]]@($HostPids | Where-Object { $_ })
        if (-not $hp.Count) { $hp = [int[]]@($HandoverPids | Where-Object { $_ }) }
        $req.hostPids = $hp
        if ($Transcript) { $req.file = $Transcript }
        if ($Auto) { $req.auto = $true }
        if ($JobId) { $req.jobId = $JobId }
    }
    $ct = @($CloseTabs | Where-Object { $_ })
    if ($ct.Count) { $req.closeTabs = [object[]]$ct }
    $req.at = (Get-Date).ToString('o')
    Save-ChatRequest $script:ChatReloadPath $req
}

# Deferred: DEFERRED.md "A deleted chat's tab: the ones left open"
function Get-ChatCloseTabs {
    <#
    The VS Code windows that have this Claude chat as a tab, for a delete's
    reload request (Write-ChatReloadRequest -CloseTabs): one entry a
    window, @{ sessionId; label; title; hostPid; cwd; home }, the label and
    cwd as that window's open-tabs file has them (extension.js writeTabs),
    title the chat's as chatq has it, home the Claude home it lives under
    (-ConfigHome, else the one over its projects folder). Every window's
    file is read (Read-ChatHostFiles), a gone window's passed by: not
    Read-ChatOpenTabs, which keeps a chat two windows hold only once. Asked
    before the transcript goes, since a window's next look drops a chat
    gone from disk from its file. An entry marked shared is none: its label
    is another open chat's too, so the window is asked instead
    (Request-ChatTabClose). None for a Codex or Copilot chat: only
    Claude's tabs are closed.
    #>
    param($Hit, [string]$ConfigHome, [string]$Dir = $script:ChatOverlayOpenTabsDir, [datetime]$Now = (Get-Date))
    if (-not $Hit -or $Hit.Provider -ne 'claude' -or -not $Dir) { return @() }
    $sid = [string]$Hit.Record.Id
    if (-not $sid) { $sid = $Hit.File.BaseName }
    # projects/<slug>/<id>.jsonl, the only place a Claude chat is found
    if (-not $ConfigHome) { $ConfigHome = Split-Path (Split-Path $Hit.File.DirectoryName -Parent) -Parent }
    $out = [System.Collections.Generic.List[object]]::new()
    foreach ($h in @(Read-ChatHostFiles $Dir $Now)) {
        $t = @(Get-ChatField $h.Data 'tabs' | Where-Object { $_ -and [string](Get-ChatField $_ 'sessionId') -eq $sid -and -not (Get-ChatField $_ 'shared') }) | Select-Object -First 1
        if (-not $t) { continue }
        $out.Add([ordered]@{
                sessionId = $sid
                label     = [string](Get-ChatField $t 'label')
                title     = [string]$Hit.Record.Title
                hostPid   = $h.HostPid
                cwd       = [string](Get-ChatField $t 'cwd')
                home      = $(if ($ConfigHome) { $ConfigHome } else { $null })
            })
    }
    # unrolled: callers take it as @(Get-ChatCloseTabs)
    return $out.ToArray()
}

function Get-ChatClaudeTabLabel {
    # The label Claude Code gives a chat's tab: its title, else the first 24
    # characters and an ellipsis when the title is over 25 (claudeTabLabel in
    # extension.js); "Claude Code" for none.
    param([string]$Title)
    if (-not $Title) { return 'Claude Code' }
    if ($Title.Length -gt 25) { return $Title.Substring(0, 24) + [char]0x2026 }
    return $Title
}

# Deferred: DEFERRED.md "Two chats whose titles share 24 characters"
function Request-ChatTabClose {
    <#
    Asks the VS Code windows that show a tab of this chat's label, when no
    window lists the chat itself (Get-ChatCloseTabs found none), to close
    it: Claude Code cuts a long title to 24 characters, so two chats can
    share a label, and a webview tab has no session id for the window to be
    told by. Only windows whose open-tabs file lists the label (labels,
    compared case-sensitively) are asked; none, and nothing is written or
    waited on. The ask is data/close-request, answered in
    close-ack/<ext host pid>.json with its id (onCloseRequest and
    closeByReveal in extension.js; remove::ask_close is the Rust twin).
    Waits ChatCloseAckSeconds on a real clock, the answers being another
    process's. Returns the names of the windows that did not close it or
    say there was none (unsure, working, no answer), unrolled; an empty one
    reads "a VS Code window". Call it before the transcript goes.
    #>
    param($Hit, [string]$ConfigHome, [switch]$Archive, [string]$Dir = $script:ChatOverlayOpenTabsDir, [datetime]$Now = (Get-Date))
    if (-not $Hit -or $Hit.Provider -ne 'claude' -or -not $Dir) { return @() }
    $title = [string]$Hit.Record.Title
    if (-not $title) { return @() }
    $sid = [string]$Hit.Record.Id
    if (-not $sid) { $sid = $Hit.File.BaseName }
    if (-not $ConfigHome) { $ConfigHome = Split-Path (Split-Path $Hit.File.DirectoryName -Parent) -Parent }
    $label = Get-ChatClaudeTabLabel $title
    $asked = @(Read-ChatHostFiles $Dir $Now | Where-Object { @(Get-ChatField $_.Data 'labels') -ccontains $label })
    if (-not $asked.Count) { return @() }
    foreach ($h in $asked) { Remove-Item -LiteralPath (Join-Path $script:ChatCloseAckDir "$($h.HostPid).json") -Force -EA SilentlyContinue }
    $id = [guid]::NewGuid().ToString()
    $req = [ordered]@{
        v        = 1
        id       = $id
        kind     = $(if ($Archive) { 'archived' } else { 'deleted' })
        sessionId = $sid
        title    = $title
        label    = $label
        home     = $(if ($ConfigHome) { $ConfigHome } else { $null })
        hostPids = [int[]]@($asked | ForEach-Object { $_.HostPid })
        at       = (Get-Date).ToString('o')
    }
    $answers = @{}
    $wrote = $true
    try { Save-ChatqText $script:ChatCloseRequestPath ($req | ConvertTo-Json -Compress) } catch { $wrote = $false }
    if ($wrote) {
        if ($script:ChatCloseRequestSeam) { $null = & $script:ChatCloseRequestSeam ([pscustomobject]$req) }   # tests
        $sw = [Diagnostics.Stopwatch]::StartNew()
        while ($true) {
            foreach ($h in $asked) {
                $a = Read-ChatCloseAck $h.HostPid
                if ($a -and [string]$a.id -eq $id -and [string]$a.answer) { $answers[[int]$h.HostPid] = [string]$a.answer }
            }
            if ($answers.Count -ge $asked.Count -or $sw.Elapsed.TotalSeconds -ge $script:ChatCloseAckSeconds) { break }
            Start-Sleep -Milliseconds $script:ChatCloseAckPollMs
        }
        # another delete may have replaced the request since
        $held = try { [System.IO.File]::ReadAllText($script:ChatCloseRequestPath).TrimStart([char]0xFEFF) | ConvertFrom-Json } catch { $null }
        if ($held -and [string]$held.id -eq $id) { Remove-Item -LiteralPath $script:ChatCloseRequestPath -Force -EA SilentlyContinue }
    }
    foreach ($h in $asked) { Remove-Item -LiteralPath (Join-Path $script:ChatCloseAckDir "$($h.HostPid).json") -Force -EA SilentlyContinue }
    $names = [System.Collections.Generic.List[string]]::new()
    foreach ($h in $asked) {
        if ($answers[[int]$h.HostPid] -in 'closed', 'none') { continue }
        $n = [string](Get-ChatField $h.Data 'window')
        if (-not $n) { $n = 'a VS Code window' }
        if (-not $names.Contains($n)) { $names.Add($n) }
    }
    return $names.ToArray()
}

function Write-ChatOpenRequest {
    # The overlay's open chip: show this chat, up to date, in the window that
    # has it - data/open-request, its own file, so a run's request and a
    # click's never overwrite each other. The same fields as a run's request;
    # the chip leaves busy $null (not judged) and oldProcess as judged only,
    # since it ends nothing.
    param([string]$SessionId, [string]$Cwd, [string]$Title, [string]$ConfigHome, $Busy = $null,
        [string]$OldProcess = 'none', [int[]]$HostPids = @(), [string]$Transcript)
    $req = [ordered]@{
        id         = [guid]::NewGuid().ToString()
        kind       = 'open'
        sessionId  = $SessionId
        cwd        = $Cwd
        title      = $Title
        home       = $(if ($ConfigHome) { $ConfigHome } else { $null })
        busy       = $Busy
        oldProcess = $OldProcess
        hostPids   = [int[]]@($HostPids | Where-Object { $_ })
    }
    if ($Transcript) { $req.file = $Transcript }
    $req.at = (Get-Date).ToString('o')
    Save-ChatRequest $script:ChatOpenPath $req
}

function Write-ChatWatchRequest {
    # The chip on a chat a queued prompt is going into: open that run's live
    # view in the window, rather than the chat, which would load it part way
    # through. The open request's file and targeting - its hostPids are the
    # windows the run's handover asked, else none, and the window on exactly
    # the folder takes it - plus the job it is.
    param([string]$SessionId, [string]$Cwd, [string]$Title, [string]$ConfigHome, [string]$JobId, $Seq, [int[]]$HostPids = @())
    $req = [ordered]@{
        id        = [guid]::NewGuid().ToString()
        kind      = 'watch'
        sessionId = $SessionId
        jobId     = $JobId
        seq       = $Seq
        cwd       = $Cwd
        title     = $Title
        home      = $(if ($ConfigHome) { $ConfigHome } else { $null })
        hostPids  = [int[]]@($HostPids | Where-Object { $_ })
        at        = (Get-Date).ToString('o')
    }
    Save-ChatRequest $script:ChatOpenPath $req
}

# Deferred: DEFERRED.md "The legacy run-state slot"
function Write-ChatRunState {
    <#
    The queued run going on now, for the extension in extension/ - the
    window whose tab shows the chat hands it over to the run's live view, and
    the status bar says a run is going. Each write replaces the job's own
    file, data/run-states/<jobId>.json, and then the slot data/run-state,
    which older windows read and which holds the last write whichever job it
    is (-NoSlot leaves it: a repair of a job the slot does not name). Each
    write also removes the job files whose phase is ended and whose at is
    over a day old. Phases:
      handover  a window's tab still shows the chat: the windows in hostPids
                are asked to close it, and each answers in
                run-ack/<its pid>.json with this write's id (handoverId)
      running   the run goes in - every job, Codex's too
      ended     it is over, however: state is the job's then
    -Run carries what the start judged and did, and stays the same across a
    run's writes: HostPids and OldProcess (Stop-ChatIdleProcess -JudgeOnly),
    Away (the idle clock), Beside - why the run goes in beside a view of the
    chat still open: background (a command it runs, whose tab is left
    alone), unsure (no window closed it), timed-out (its process outlived
    the close) - and HandoverId, which ended carries only when a window
    closed the tab (Get-ChatShowHold), or for a watcher killed mid-run,
    whose next start keeps it as it was (Repair-ChatqInterrupted).
    ultracode and effort are the job's own fields. runnerPid lets the
    extension tell a
    watcher killed mid-run, which never writes ended: the next one does
    (Repair-ChatqInterrupted). UTF-8, swapped in whole. Returns the id.
    #>
    param($Job, [ValidateSet('handover', 'running', 'ended')][string]$Phase, [hashtable]$Run = @{}, [switch]$NoSlot)
    $sendsContinue = $Job.kind -eq 'continue' -or [string](Get-ChatField $Job 'retryAs') -eq 'continue'
    $o = [ordered]@{
        id         = [guid]::NewGuid().ToString()
        # the job's kind, so a live view heads a continue as one
        kind       = $(if ($sendsContinue) { 'continue' } else { 'prompt' })
        phase      = $Phase
        jobId      = [string]$Job.id
        seq        = $Job.seq
        provider   = [string]$Job.provider
        sessionId  = $(if ($Job.sessionId) { [string]$Job.sessionId } else { $null })
        title      = [string]$Job.title
        cwd        = [string]$Job.cwd
        home       = $(if ($Job.home) { [string]$Job.home } else { $null })
        hostPids   = [int[]]@($Run.HostPids | Where-Object { $_ })
        oldProcess = $(if ($Run.OldProcess) { [string]$Run.OldProcess } else { 'none' })
        handoverId = $(if ($Run.HandoverId) { [string]$Run.HandoverId } else { $null })
        runnerPid  = (Get-ChatqRunnerPid)
        away       = $Run.Away
        beside     = $(if ($Run.Beside) { [string]$Run.Beside } else { $null })
        # the run goes in with Ultracode, and at a session-only level, as the
        # chat last had them (Get-ChatqRunCarry), for the live view to say so
        ultracode  = [bool](Get-ChatField $Job 'ultracode')
        effort     = $(if (Get-ChatField $Job 'effort') { [string](Get-ChatField $Job 'effort') } else { $null })
        log        = (Join-Path $script:ChatqLogDir "$($Job.id).jsonl")
        job        = (Get-ChatqJobPath $Job)
        state      = [string]$Job.state
        startedAt  = $Job.startedAt
        at         = (Get-Date).ToString('o')
    }
    if ($Phase -eq 'handover') { $o.handoverId = $o.id }
    $text = $o | ConvertTo-Json -Compress
    try { Save-ChatqText (Join-Path $script:ChatRunStatesDir "$($o.jobId).json") $text } catch {}
    if (-not $NoSlot) { try { Save-ChatqText $script:ChatRunStatePath $text } catch {} }
    try { Remove-ChatRunStatesOld } catch {}
    if ($script:ChatRunStateSeam) { $null = & $script:ChatRunStateSeam ([pscustomobject]$o) }   # tests
    return $o.id
}

function Remove-ChatRunStatesOld {
    # run-states/ after a write: the files whose phase is ended and whose at
    # is over a day old go; one that does not read, or has no at, stays
    $now = Get-Date
    foreach ($f in @(Get-ChildItem -LiteralPath $script:ChatRunStatesDir -Filter '*.json' -File -EA SilentlyContinue)) {
        $rs = Read-ChatRunState -Path $f.FullName
        if ($rs -isnot [System.Management.Automation.PSCustomObject] -or [string](Get-ChatField $rs 'phase') -ne 'ended') { continue }
        $at = ConvertTo-ChatqDate (Get-ChatField $rs 'at')
        if ($at -and ($now - $at).TotalHours -gt $script:ChatRunStateKeepHours) { Remove-Item -LiteralPath $f.FullName -Force -EA SilentlyContinue }
    }
}

# Deferred: DEFERRED.md "The legacy run-state slot"
function Read-ChatRunState {
    # A run-state the watcher wrote, or $null.
    #   -Path   that one file as it is (the slot data/run-state by default)
    #   -JobId  the job's file, run-states/<jobId>.json, else the slot if it
    #           names that job
    #   neither every job's: the files by name, then the slot, one for each
    #           jobId - the slot's replaces its job's file only where its at
    #           is later, so a run's end the slot has since lost to another
    #           job's write is still there. Wrap the call in @(): none, one
    #           or many come back as what the pipeline makes of them.
    param([string]$Path = $script:ChatRunStatePath, [string]$JobId)
    $one = {
        param([string]$From)
        if (-not (Test-Path -LiteralPath $From)) { return $null }
        try { return ([System.IO.File]::ReadAllText($From).TrimStart([char]0xFEFF) | ConvertFrom-Json) } catch { return $null }
    }
    if ($PSBoundParameters.ContainsKey('Path')) { return (& $one $Path) }
    # a list or a text is no run-state: left out, as Get-ChatField does
    $obj = { param($v) if ($v -is [System.Management.Automation.PSCustomObject]) { $v } else { $null } }
    if ($JobId) {
        $rs = & $obj (& $one (Join-Path $script:ChatRunStatesDir "$JobId.json"))
        if ($rs) { return $rs }
        $rs = & $obj (& $one $script:ChatRunStatePath)
        if ($rs -and [string](Get-ChatField $rs 'jobId') -eq $JobId) { return $rs }
        return $null
    }
    $names = @(Get-ChildItem -LiteralPath $script:ChatRunStatesDir -Filter '*.json' -File -EA SilentlyContinue | ForEach-Object { $_.Name })
    [Array]::Sort($names, [System.StringComparer]::OrdinalIgnoreCase)
    $all = New-Object System.Collections.Generic.List[object]
    foreach ($n in $names) {
        $rs = & $obj (& $one (Join-Path $script:ChatRunStatesDir $n))
        if ($rs) { $all.Add($rs) }
    }
    $slot = & $obj (& $one $script:ChatRunStatePath)
    if ($slot) {
        $key = [string](Get-ChatField $slot 'jobId')
        $at = ConvertTo-ChatqDate (Get-ChatField $slot 'at')
        $i = -1
        for ($k = 0; $k -lt $all.Count; $k++) { if ([string](Get-ChatField $all[$k] 'jobId') -eq $key) { $i = $k; break } }
        if ($i -lt 0) { $all.Add($slot) }
        else {
            $was = ConvertTo-ChatqDate (Get-ChatField $all[$i] 'at')
            if ($at -and (-not $was -or $at -gt $was)) { $all[$i] = $slot }
        }
    }
    return $all.ToArray()
}

function Read-ChatCloseAck {
    # A window's answer to a close request: close-ack/<its ext host pid>.json,
    # @{ id; answer; at } - or $null. A BOM is let past.
    param([int]$HostPid)
    $f = Join-Path $script:ChatCloseAckDir "$HostPid.json"
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    try { return ([System.IO.File]::ReadAllText($f).TrimStart([char]0xFEFF) | ConvertFrom-Json) } catch { return $null }
}

function Read-ChatRunAck {
    # A window's answer to a handover: run-ack/<its ext host pid>.json,
    # @{ id; answer; at } - or $null. A BOM is let past, as the extension's
    # own reader lets one past.
    param([int]$HostPid)
    $f = Join-Path $script:ChatRunAckDir "$HostPid.json"
    if (-not (Test-Path -LiteralPath $f)) { return $null }
    try { return ([System.IO.File]::ReadAllText($f).TrimStart([char]0xFEFF) | ConvertFrom-Json) } catch { return $null }
}

# the files Read-ChatHostFiles last read, by folder and then by file
$script:ChatHostFilesSeen = @{}

function Read-ChatHostFiles {
    <#
    The files VS Code windows keep in -Dir, one a window, named by its
    extension host's pid (reload-pending, open-tabs): @{ HostPid; File;
    Data } a file, Data its JSON. A file whose host pid is gone, or alive
    but started well apart from the file's started - a pid reused - is
    removed; one caught mid-write is skipped, the next look has it; a BOM
    is let past. Each is read every look, but parsed again only once its
    text changed, and its host looked up once in 10 s: Get-Process -Id
    lists every process on Windows PowerShell 5.1, 15 to 20 ms a file, and
    the overlay reads these every 2 s on the thread its panel draws on. So
    a window that died without taking its file away shows up to 10 s more.
    #>
    param([string]$Dir, [datetime]$Now = (Get-Date))
    if (-not (Test-Path -LiteralPath $Dir)) { return @() }
    $was = $script:ChatHostFilesSeen[$Dir]
    $seen = @{}
    $out = [System.Collections.Generic.List[object]]::new()
    foreach ($f in @(Get-ChildItem -LiteralPath $Dir -Filter '*.json' -File -EA SilentlyContinue)) {
        if ($f.Name -notmatch '^(\d+)\.json$') { continue }
        $hostPid = [int]$Matches[1]
        # read sharing delete: the extension renames over the file, or
        # removes it, as a window's tabs change or a notice is answered -
        # which a plain read would refuse on Windows, the file then left
        # naming what is gone
        $text = try { Read-ChatAllText $f.FullName } catch { $null }
        $c = if ($was) { $was[$f.FullName] } else { $null }
        $same = $c -and $null -ne $text -and $c.Text -ceq $text
        $r = if ($same) { $c.Data } elseif ($null -ne $text) { try { $text.TrimStart([char]0xFEFF) | ConvertFrom-Json } catch { $null } } else { $null }
        $at = if ($same) { $c.At } else { $null }
        if (-not $at -or ($Now - $at).TotalSeconds -ge 10 -or $at -gt $Now) {
            $p = Get-Process -Id $hostPid -EA SilentlyContinue
            $reused = $false
            if ($p -and $r -and (Get-ChatField $r 'started')) {
                try {
                    $began = [DateTimeOffset]::FromUnixTimeMilliseconds([int64](Get-ChatField $r 'started')).LocalDateTime
                    $reused = [math]::Abs(($p.StartTime - $began).TotalSeconds) -gt 300
                } catch {}
            }
            if (-not $p -or $reused) { Remove-Item -LiteralPath $f.FullName -Force -EA SilentlyContinue; continue }
            $at = $Now
        }
        if (-not $r) { continue }   # mid-write: the next look has it
        $seen[$f.FullName] = @{ Text = $text; Data = $r; At = $at }
        $out.Add([pscustomobject]@{ HostPid = $hostPid; File = $f.FullName; Data = $r })
    }
    $script:ChatHostFilesSeen[$Dir] = $seen
    # unrolled: callers take it as @(Read-ChatHostFiles)
    return $out.ToArray()
}

function Read-ChatReloadPending {
    # The reloads VS Code windows are asking about, unanswered, one entry a
    # window: @{ pid; window; id; state; say; text; count } - id, state
    # (offered: go is Reload; anyway: Reload anyway), say and text of its
    # newest ask, count of all it has open. The extension keeps the file
    # (extension.js askReload) while a notice is up; one whose host pid is
    # gone - a crash, or a reload that never took its file - is removed,
    # and so is one whose pid is alive but was started well after the file
    # says, a pid reused (Read-ChatHostFiles, which reads them).
    param([string]$Dir = $script:ChatReloadPendingDir, [datetime]$Now = (Get-Date))
    $out = New-Object System.Collections.Generic.List[object]
    foreach ($h in @(Read-ChatHostFiles $Dir $Now)) {
        $r = $h.Data
        $asks = @(Get-ChatField $r 'asks' | Where-Object { $_ -and (Get-ChatField $_ 'id') })
        if (-not $asks.Count) { continue }
        $last = $asks[-1]
        $out.Add([pscustomobject]@{
                pid    = $h.HostPid
                window = [string](Get-ChatField $r 'window')
                id     = [string](Get-ChatField $last 'id')
                state  = [string](Get-ChatField $last 'state')
                say    = [string](Get-ChatField $last 'say')
                text   = [string](Get-ChatField $last 'text')
                count  = $asks.Count
            })
    }
    # unrolled: callers take it as @(Read-ChatReloadPending), which a
    # comma-wrapped array would reach as one element holding them all
    return $out.ToArray()
}

function Write-ChatReloadAnswer {
    # The overlay's answer to a window's reload ask: reload-answer/<its ext
    # host pid>.json, @{ id; answer; at }, which the extension reads once and
    # removes (extension.js onReloadAnswer). reload is the notice's own
    # button; later takes the ask off the overlay, the notice left up.
    param([int]$HostPid, [string]$Id, [ValidateSet('reload', 'later')][string]$Answer)
    Save-ChatSignal (Join-Path $script:ChatReloadAnswerDir "$HostPid.json") ([ordered]@{ id = $Id; answer = $Answer; at = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ') })
}

function Get-ChatShowHold {
    # Until when a window may still be showing this chat fresh on a request
    # just written for it - a run's (ran) or the chip's (open) - or $null.
    # A run going into the chat meanwhile would have the window load it part
    # way through, with a new process remembering only that much; so the next
    # run into it waits that out (Invoke-ChatqJob). A handed-over run's end
    # (a job's run-state 'ended' with a handoverId) counts as one too: the
    # window that closed the chat's tab puts it back then, however the run
    # ended - a cancel or a requeue writes no 'ran' request to wait on. Every
    # job's counts, not only the last write's: another job's run may have
    # replaced the slot since. An end whose handover closed no tab - in use,
    # not told apart - carries no handoverId, and holds nothing. Every
    # request a file carries counts (Read-ChatRequests): one written after
    # the chat's - a delete, another chat's run - leaves it under earlier.
    param([string]$SessionId, [datetime]$Now = (Get-Date))
    if (-not $SessionId -or $script:ChatShowHoldSeconds -le 0) { return $null }
    $until = $null
    $held = New-Object System.Collections.Generic.List[object]
    foreach ($f in $script:ChatReloadPath, $script:ChatOpenPath) {
        foreach ($r in @(Read-ChatRequests $f)) {
            if ([string](Get-ChatField $r 'kind') -in 'ran', 'open') { $held.Add($r) }
        }
    }
    foreach ($rs in @(Read-ChatRunState)) {
        if ([string](Get-ChatField $rs 'phase') -eq 'ended' -and (Get-ChatField $rs 'handoverId')) { $held.Add($rs) }
    }
    foreach ($r in $held) {
        if ([string](Get-ChatField $r 'sessionId') -ne $SessionId) { continue }
        $at = ConvertTo-ChatqDate (Get-ChatField $r 'at')
        if (-not $at) { continue }
        $end = $at.AddSeconds($script:ChatShowHoldSeconds)
        if ($end -gt $Now -and (-not $until -or $end -gt $until)) { $until = $end }
    }
    return $until
}

function Read-ChatRequests {
    # A signal file's requests, oldest first: those under earlier, then the
    # file's own. A file an older script wrote is its one request; none, or
    # one that is not a JSON object, is none. A BOM is let past. Looked at
    # as text first: pwsh's ConvertFrom-Json hands back a one-element array
    # as the element itself.
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return @() }
    $raw = try { [System.IO.File]::ReadAllText($Path).TrimStart([char]0xFEFF).Trim() } catch { '' }
    if (-not $raw.StartsWith('{')) { return @() }
    $top = try { $raw | ConvertFrom-Json } catch { $null }
    if ($top -isnot [System.Management.Automation.PSCustomObject]) { return @() }
    $out = New-Object System.Collections.Generic.List[object]
    foreach ($e in @(Get-ChatField $top 'earlier')) {
        if ($e -is [System.Management.Automation.PSCustomObject] -and (Get-ChatField $e 'id')) { $out.Add($e) }
    }
    $out.Add(($top | Select-Object -Property * -ExcludeProperty earlier))
    return $out.ToArray()
}

function Save-ChatRequest {
    <#
    A request for the extension: data/reload-request or data/open-request.
    The file is this request, whole, as it has always been one - so an
    older extension, or the old chatManagerReload one, reads it as before
    and misses only what it always missed - and under earlier the few
    written just before it, oldest first: at most ChatSignalCarryMax, none
    older than ChatSignalCarrySeconds. The extension polls every 2 s, and
    two requests inside one poll - a delete right after a queued run - left
    the first overwritten unseen; it now takes every id it has not seen
    (extension.js requestsOf). data/signal.lock is held from the read to
    the write, so two writers never drop each other's; not had within 3 s,
    the request is written alone. -Now: what the minute counts back from.
    #>
    param([string]$Path, $Request, [datetime]$Now = (Get-Date))
    $save = {
        $cut = $Now.AddSeconds(-$script:ChatSignalCarrySeconds)
        $keep = @(Read-ChatRequests $Path | Where-Object {
                $at = ConvertTo-ChatqDate (Get-ChatField $_ 'at')
                $at -and $at -ge $cut -and [string](Get-ChatField $_ 'id') -ne [string](Get-ChatField $Request 'id')
            })
        if ($keep.Count -gt $script:ChatSignalCarryMax) { $keep = @($keep[($keep.Count - $script:ChatSignalCarryMax)..($keep.Count - 1)]) }
        $o = [ordered]@{}
        foreach ($k in @($Request.Keys)) { $o[$k] = $Request[$k] }
        if ($keep.Count) { $o.earlier = [object[]]$keep }
        Save-ChatSignal $Path $o
    }
    try { $null = Invoke-ChatqLocked $script:ChatSignalLockPath $save }
    catch { Save-ChatSignal $Path $Request }
}

function Save-ChatSignal {
    # One JSON object, replacing the file: the extension reads it whole.
    param([string]$Path, $Request)
    try {
        New-ChatqDir (Split-Path $Path -Parent)
        $json = $Request | ConvertTo-Json -Compress -Depth 6
        # NOT Set-Content -Encoding UTF8: that writes a BOM on 5.1 and
        # JSON.parse rejects a BOM outright, so the extension would see nothing
        [System.IO.File]::WriteAllText($Path, $json, (New-Object System.Text.UTF8Encoding $false))
    }
    catch {}
}

function Write-ChatGhostAdvice {
    # Said once, after a delete, and only while a window is up to do it. macOS
    # runs VS Code as Electron and 'Code Helper (...)', never a bare Code, so the
    # name has to differ per platform or the advice never prints there at all.
    # -CloseTabs: the windows to close a deleted or archived chat's tab in,
    # passed on.
    param([switch]$WaitForIdle, [switch]$AllProjects, [string]$Title, [string]$Kind = 'deleted', [object[]]$CloseTabs = @())
    $procs = if ($script:ChatIsMac) { @('Electron', 'Code Helper*') } else { @('Code') }
    if (-not @(Get-Process -Name $procs -EA SilentlyContinue).Count) { return }
    # judged before the request goes out, so the window says it too: a bare
    # Reload button reads as "safe now" to anyone not watching this terminal
    $idle = Test-ChatIdle -AllProjects:$AllProjects
    $busy = if ($null -eq $idle) { $null } else { -not $idle }
    Write-ChatReloadRequest -Title $Title -Kind $Kind -Busy $busy -CloseTabs $CloseTabs
    Write-Host 'the session list is cached - reload to see it go:'
    Write-Host '  Ctrl+Shift+P > Developer: Reload Window'
    if (Test-ChatGhostWatch) {
        Write-Host '  the window rewrites it as it reloads; that is watched for and taken back' -ForegroundColor DarkGray
    }
    else {
        Write-Host '  then run any chat command - the window rewrites it as it reloads' -ForegroundColor DarkGray
    }

    # A reload restarts the extensions, so one taken mid-answer loses that
    # answer. Nothing out here can reload the window for you - VS Code runs that
    # command from inside an extension only - so the most this can do is say
    # whether now is a safe moment.
    if ($WaitForIdle) { Wait-ChatIdle -AllProjects:$AllProjects; return }
    switch ($idle) {
        $true { Write-Host '  all project chat is idle - safe to reload now' -ForegroundColor Green }
        $false {
            Write-Host '  a chat is still active - reload once it finishes' -ForegroundColor Yellow
            Write-Host "  $(if ($Kind -eq 'archived') { 'chatarchive' } else { 'chatrm' }) without -NoWait waits and tells you when" -ForegroundColor DarkGray
        }
        default { }   # no index to judge by: say nothing rather than guess
    }
}
function Format-ChatRow {
    param($Hit)
    $r = $Hit.Record
    '{0,-52} {1,-8} {2,-28} {3,4} {4,6} MB' -f
    $r.Title.Substring(0, [Math]::Min(52, $r.Title.Length)),
    $Hit.Provider,
    $r.Group.Substring(0, [Math]::Min(28, $r.Group.Length)),
    (Get-ChatAge $r.When),
    [math]::Round($Hit.File.Length / 1MB, 2)
}

function Test-ChatVT {
    # can the cursor be moved with escape sequences? Absolute CursorPosition is
    # not usable here: under the pseudo-console VS Code runs, setting it is
    # accepted and does nothing, so a redrawing list paints a fresh copy of
    # itself below the last one on every keypress. Relative moves work.
    if ([Console]::IsInputRedirected) { return $false }
    # -NonInteractive keeps its console and says it has VT: a key loop there
    # waits for a key nobody was asked to press
    if (@([Environment]::GetCommandLineArgs() | Where-Object { $_ -match '^(--?|/)noni' }).Count) { return $false }
    try { return [bool]$Host.UI.SupportsVirtualTerminal } catch { return $false }
}

function Read-ChatAnswer {
    # A typed answer, or '' - which every caller takes as no - where there is
    # nobody to type it. A failed Read-Host (-NonInteractive) ends only its own
    # statement, so asked inside an if it skipped the whole if and went on to
    # the act; at the end of redirected input it returns nothing at all.
    param([string]$Prompt)
    $answer = ''
    try { $answer = Read-Host $Prompt } catch {}
    return "$answer".Trim()
}

function Invoke-ChatKeyLoop {
    # Every picker below is this loop: back up over what was drawn last time,
    # draw again, read one key. $Paint draws and returns how many lines it
    # wrote; $OnKey returns nothing to keep going, or @{ Value = ... } to stop
    # and hand that back. Shared state goes in a hashtable both blocks close
    # over - a plain variable assigned inside a scriptblock would only ever
    # change that block's own copy.
    param([scriptblock]$Paint, [scriptblock]$OnKey)
    $esc = [char]27
    $painted = 0
    while ($true) {
        if ($painted) { Write-Host "$esc[${painted}A" -NoNewline }
        $painted = [int](& $Paint)
        $stop = & $OnKey ([Console]::ReadKey($true))
        if ($stop) { return $stop.Value }
    }
}

# What Format-ChatPickTail writes, anchored, so Enter can take it back off.
# It has to come off: "#1/3" alone was a comment and harmless to leave, but
# "(5d)" in front of it is not - PowerShell would run it as an expression.
$script:ChatTailPattern = '\s*(\([^)]*\))?\s*#\d+/\d+\s*$'
# The same tail with more typed after it. Narrow on purpose - only an age as
# Get-ChatAge writes it - so text in a prompt is never mistaken for one.
$script:ChatMidTailPattern = '\s(?:\((?:now|\d+(?:mo|m|h|d|y))\)\s)?#\d+/\d+(?=\s)'

function Format-ChatPickTail {
    # The decoration every path shares: the age, then where you are in the run.
    # Tab puts this straight into the command line, so Enter strips it again
    # before running - see the Enter handler.
    param([string]$Age, [int]$Index, [int]$Count)
    $t = ''
    if ($Age) { $t = " ($Age)" }
    return "$t #$Index/$Count"
}

function Format-ChatWalkRow {
    # The line Tab leaves on the command line, rebuilt: the command, the full
    # title, the tail. Walking matches after Enter should look exactly like
    # walking them before it. Trimmed rather than padded so the tail stays
    # beside the title, and its width is held back before clipping so a long
    # title can never push it off the end. -Command: the one typed, chatrm or
    # chatarchive.
    param($Hit, [int]$Index, [int]$Count, [int]$Width, [switch]$Ambiguous, [string]$Command = 'chatrm')
    $c = Get-ChatSyntaxColor
    $tail = Format-ChatPickTail (Get-ChatAge $Hit.Record.When) $Index $Count
    $segments = @(
        @{ Text = "  $Command "; Color = $c.Command }
        @{ Text = "'" + $Hit.Record.Title.Replace("'", "''") + "'"; Color = $c.String }
    )
    # Only when title and age are both the same, which the line alone cannot
    # separate - and Enter deletes on the spot, so they have to be separable.
    # Project and size together, because two chats in one project can share a
    # title and an age as well.
    if ($Ambiguous) {
        $segments += @{
            Text  = "  $($Hit.Record.Group) $([math]::Round($Hit.File.Length / 1MB, 2))MB"
            Color = $c.Param
        }
    }
    # clip across the segments, measuring the text and never the escapes
    $budget = $Width - (Get-ChatCells $tail)
    $line = ''
    $used = 0
    foreach ($seg in $segments) {
        if ($used -ge $budget) { break }
        $piece = Format-ChatCell $seg.Text ($budget - $used) -NoPad
        $line += $seg.Color + $piece
        $used += Get-ChatCells $piece
    }
    return $line + $c.Comment + $tail + $c.Reset
}

function Confirm-ChatOne {
    # One match, and the words typed were only part of its title. Deleting on
    # that alone is how 'chatrm Haiku' took 'Haiku ChatGPT Opus Astra' with no
    # prompt at all. Show the whole title and make the answer deliberate.
    # -Archive: chatarchive's, which asks to archive it instead.
    param($Item, [string]$Needle, [switch]$Archive)
    $width = [Math]::Max(20, $Host.UI.RawUI.WindowSize.Width - 1)
    $cmd = if ($Archive) { 'chatarchive' } else { 'chatrm' }
    $ask = if ($Archive) { 'archive it' } else { 'delete it' }
    Write-Host ''
    Write-Host "  '$Needle' is part of this title, not all of it:" -ForegroundColor Yellow
    Write-Host (Format-ChatWalkRow $Item 1 1 $width -Command $cmd)

    # No VT means no key loop, and a confirm that only works under VT would
    # leave the weakest hosts deleting unprompted - the bug in a new costume.
    if (-not (Test-ChatVT)) {
        Write-Host ''
        return ((Read-ChatAnswer "  $($ask)? (y/N)") -match '^(y|yes)$')
    }

    $esc = [char]27
    return Invoke-ChatKeyLoop -Paint {
        Write-Host "  $(if ($Archive) { 'archive' } else { 'delete' })?  y / Enter = yes,  n / Esc = no$esc[K"
        1
    } -OnKey {
        param($key)
        switch ($key.Key) {
            'Enter' { return @{ Value = $true } }
            'Escape' { return @{ Value = $false } }
        }
        switch ($key.KeyChar) {
            'y' { return @{ Value = $true } }
            'Y' { return @{ Value = $true } }
            'n' { return @{ Value = $false } }
            'N' { return @{ Value = $false } }
            'q' { return @{ Value = $false } }
        }
    }
}

function Select-ChatOne {
    # The same one-line walk Tab does, over the chats a title matched. Enter
    # takes the one on screen and deletes it, with nothing in between.
    # -Command: the one typed, chatrm or chatarchive, which the line shows.
    param([object[]]$Items, [string]$Command = 'chatrm')
    $width = [Math]::Max(20, $Host.UI.RawUI.WindowSize.Width - 1)
    # one match still shows the line, so all three paths look alike - there is
    # simply nothing to walk. The caller decides whether that one still needs
    # confirming: an exact title does not, a fragment of one does.
    if ($Items.Count -eq 1) {
        Write-Host (Format-ChatWalkRow $Items[0] 1 1 $width -Command $Command)
        return $Items[0]
    }
    if (-not (Test-ChatVT)) { return Select-ChatNumbered $Items -One }

    # no header, no key hints: the counter says there is more than one, and the
    # keys are the ones Tab already walks with
    $esc = [char]27
    # keyed on title AND age, because that pair is all the line shows - only a
    # pair the counter cannot separate earns the project name
    $seen = @{}
    foreach ($it in $Items) {
        $k = "$($it.Record.Title)|$(Get-ChatAge $it.Record.When)"
        $seen[$k] = 1 + $(if ($seen.ContainsKey($k)) { $seen[$k] } else { 0 })
    }
    $s = @{ I = 0 }
    return Invoke-ChatKeyLoop -Paint {
        # no highlight - it is the only line on screen, so nothing needs
        # marking, and an inverse bar the width of the terminal reads far
        # heavier than the plain line Tab leaves behind
        $it = $Items[$s.I]
        $key = "$($it.Record.Title)|$(Get-ChatAge $it.Record.When)"
        $row = Format-ChatWalkRow $it ($s.I + 1) $Items.Count $width -Ambiguous:($seen[$key] -gt 1) -Command $Command
        Write-Host ($row + "$esc[K")
        1
    } -OnKey {
        param($key)
        $last = $Items.Count - 1
        switch ($key.Key) {
            'UpArrow' { $s.I = [Math]::Max(0, $s.I - 1); return }
            'DownArrow' { $s.I = [Math]::Min($last, $s.I + 1); return }
            'Enter' { return @{ Value = $Items[$s.I] } }
            'Escape' { return @{ Value = $null } }
        }
        switch ($key.KeyChar) {
            'k' { $s.I = [Math]::Max(0, $s.I - 1); return }
            'j' { $s.I = [Math]::Min($last, $s.I + 1); return }
            'q' { return @{ Value = $null } }
        }
    }
}

function Select-ChatItems {
    # the same walk, but every chat can be ticked: clearing ghosts is a job you
    # want to finish in one pass
    param([object[]]$Items, [string]$Title = 'Select chats to delete')
    if (-not (Test-ChatVT) -or $Host.Name -notlike '*ConsoleHost*') {
        return Select-ChatNumbered $Items $Title
    }

    $width = [Math]::Max(20, $Host.UI.RawUI.WindowSize.Width - 1)
    $window = [Math]::Min(15, $Items.Count)
    $s = @{ I = 0; Top = 0; Picked = New-Object bool[] $Items.Count }

    Write-Host "  $Title" -ForegroundColor Cyan
    Write-Host '  up/down move   space toggle   a all   enter delete   esc cancel' -ForegroundColor DarkGray
    return Invoke-ChatKeyLoop -Paint {
        if ($s.I -lt $s.Top) { $s.Top = $s.I }
        if ($s.I -ge $s.Top + $window) { $s.Top = $s.I - $window + 1 }
        for ($n = $s.Top; $n -lt $s.Top + $window; $n++) {
            $mark = if ($s.Picked[$n]) { '[x]' } else { '[ ]' }
            $line = Format-ChatCell "  $mark $(Format-ChatRow $Items[$n])" $width
            if ($n -eq $s.I) { Write-Host $line -ForegroundColor Black -BackgroundColor Cyan }
            else { Write-Host $line }
        }
        $count = @($s.Picked | Where-Object { $_ }).Count
        Write-Host (Format-ChatCell "  $count of $($Items.Count) selected" $width) -ForegroundColor DarkGray
        $window + 1
    } -OnKey {
        param($key)
        $last = $Items.Count - 1
        switch ($key.Key) {
            'UpArrow' { $s.I = [Math]::Max(0, $s.I - 1); return }
            'DownArrow' { $s.I = [Math]::Min($last, $s.I + 1); return }
            'Spacebar' { $s.Picked[$s.I] = -not $s.Picked[$s.I]; return }
            'Enter' { return @{ Value = @(0..$last | Where-Object { $s.Picked[$_] } | ForEach-Object { $Items[$_] }) } }
            'Escape' { return @{ Value = @() } }
        }
        switch ($key.KeyChar) {
            'k' { $s.I = [Math]::Max(0, $s.I - 1); return }
            'j' { $s.I = [Math]::Min($last, $s.I + 1); return }
            'a' {
                $all = @($s.Picked | Where-Object { $_ }).Count -lt $Items.Count
                for ($n = 0; $n -le $last; $n++) { $s.Picked[$n] = $all }
                return
            }
            'q' { return @{ Value = @() } }
        }
    }
}

function Select-ChatNumbered {
    # what both of them fall back to where there is no raw keyboard
    param([object[]]$Items, [string]$Title, [switch]$One)
    Write-Host ''
    if ($Title) { Write-Host "  $Title" -ForegroundColor Cyan }
    $width = [Math]::Max(20, $Host.UI.RawUI.WindowSize.Width - 1)
    for ($i = 0; $i -lt $Items.Count; $i++) {
        Write-Host (Format-ChatCell ('  {0,2}. {1}' -f ($i + 1), (Format-ChatRow $Items[$i])) $width)
    }
    if ($One) {
        $answer = Read-ChatAnswer '  which one? (empty=cancel)'
        if ($answer -match '^\d+$' -and [int]$answer -ge 1 -and [int]$answer -le $Items.Count) {
            return $Items[[int]$answer - 1]
        }
        return $null
    }
    $answer = Read-ChatAnswer '  delete which? (1,3-5 / a=all / empty=cancel)'
    if (-not $answer) { return @() }
    if ($answer -eq 'a') { return $Items }
    $idx = [System.Collections.Generic.List[int]]::new()
    foreach ($part in ($answer -split '[,\s]+' | Where-Object { $_ })) {
        if ($part -match '^(\d+)-(\d+)$') { [int]$Matches[1]..[int]$Matches[2] | ForEach-Object { $idx.Add($_ - 1) } }
        elseif ($part -match '^\d+$') { $idx.Add([int]$part - 1) }
    }
    return @($idx | Sort-Object -Unique | Where-Object { $_ -ge 0 -and $_ -lt $Items.Count } | ForEach-Object { $Items[$_] })
}
function chatrm {
    <#
    .SYNOPSIS
    Delete a local AI chat transcript - on Windows, into the Recycle Bin.
    .DESCRIPTION
    A whole id is unambiguous, so it deletes outright. A title, or part of an
    id, can match several chats, so those are walked one by one.

    Titles match on substring, so part of a title is a search, not a choice.
    A single match found that way is shown in full and asked about before
    anything goes - and at the prompt, Enter fills the title in the way Tab
    would instead of running, so the whole of it is on screen before a second
    Enter acts on it. A title typed in full deletes as it always did, and
    -Force skips the asking entirely.

    Tab fills in the whole argument - title or id, quoted or not - from the
    index that chatfind keeps warm; run chatindex to rebuild it.
    Also removes what the transcript leaves behind - sidecars, file-history and
    session-env for Claude, chatEditingSessions for Copilot. On Windows they
    all go to the Recycle Bin, which chatq-overlay.exe does: with no such exe
    in bin/, and on a Mac, they are deleted for good. An Antigravity
    chat is deleted through agy: agy conversations clean --yes <id>, then the
    brain\<id> folder agy leaves - or, for a chat of the VS Code sidebar's
    store while the sidebar runs, through the sidebar itself. It is kept while
    agy has it open, or when chatq cannot tell, and when agy fails - chatq says
    only agy's exit code.
    .PARAMETER Target
    One or more ids (part of one is fine), or a chat title.
    .PARAMETER Provider
    Limit to claude, copilot, codex, gemini or antigravity. Defaults to all of
    them.
    .PARAMETER Force
    Skip the confirmation prompts. Part of an id then takes every chat it
    matches, as part of a title does.
    .PARAMETER AllProjects
    Match titles from every project rather than the one this directory belongs
    to. Ids always reach any project.
    .PARAMETER NoWait
    Say whether the window is safe to reload and return, instead of waiting.
    By default, while a VS Code window is up, chatrm waits after deleting until
    nothing in this project's chats has been written for a minute, then says
    the window is safe to reload. A reload restarts the extensions, so one
    taken mid-answer loses that answer. The wait blocks the shell; Ctrl+C
    stops it and deletes nothing back.
    .PARAMETER WaitForIdle
    The default now; still accepted, so scripts that pass it keep working.
    .PARAMETER DropJobs
    A chat with a prompt queued for it by chatq is kept, and the job named.
    -DropJobs drops those jobs first - cancelling one that is running and
    waiting for it to stop - and then deletes.
    .EXAMPLE
    chatrm 44e899d3
    .EXAMPLE
    chatrm "Review uncommitted changes"
    .LINK
    chatfind
    .LINK
    chatarchive
    #>
    param(
        [Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Target,
        [string[]]$Provider,
        [switch]$Force,
        [switch]$AllProjects,
        [switch]$NoWait,
        [switch]$WaitForIdle,
        [switch]$DropJobs
    )
    Set-StrictMode -Off
    # -Archive is chatarchive now. Target takes the words left over, so the
    # old switch would land in the title searched for and match nothing:
    # said instead, and nothing done. Any short form PowerShell took for it
    # (-Ar, -Arch) and the -Archive:$true form, which binds as '-Archive:'
    if (@($Target | Where-Object { $_ -match '^-Ar(c(h(i(ve?)?)?)?)?(:|$)' }).Count) {
        Write-Error 'chatrm has no -Archive any more - chatarchive <id>... | "<title>" puts a chat away'
        return
    }
    Invoke-ChatTake -Target $Target -Provider $Provider -Force:$Force -AllProjects:$AllProjects -NoWait:$NoWait -DropJobs:$DropJobs
}

function chatarchive {
    <#
    .SYNOPSIS
    Put a local AI chat out of the way without losing it; chatrestore brings
    it back.
    .DESCRIPTION
    A Claude chat and its leftovers move to data/archive/, with a manifest of
    where each came from; a Codex thread goes through codex archive. Copilot
    chats have an archive of their own in VS Code, Gemini CLI chats are not
    archived yet (chatrm deletes one) and Antigravity CLI chats are kept
    (chatrm deletes one, through agy). A chat at work is kept: a
    Claude chat working or open in a terminal, a Codex thread written in the
    last minute or with a turn that has not ended. An idle Claude chat open
    in a VS Code window is archived and its tab asked to close, as chatrm
    does; where no window names its tab it is kept.

    Picks its chats as chatrm does: a whole id outright, a title by substring,
    shown in full and asked about when only part of it was typed, and Tab
    fills in the whole argument from the index.
    .PARAMETER Target
    One or more ids (part of one is fine), or a chat title.
    .PARAMETER Provider
    Limit to claude, copilot, codex, gemini or antigravity. Defaults to all of
    them; a Copilot, Gemini CLI or Antigravity chat is named and kept.
    .PARAMETER Force
    Skip the confirmation prompts. Part of an id then takes every chat it
    matches, as part of a title does.
    .PARAMETER AllProjects
    Match titles from every project rather than the one this directory belongs
    to. Ids always reach any project.
    .PARAMETER NoWait
    Say whether the window is safe to reload and return, instead of waiting
    for this project's chats to go quiet, as chatrm does.
    .PARAMETER WaitForIdle
    The default; accepted, as chatrm accepts it.
    .PARAMETER DropJobs
    A chat with a prompt queued for it by chatq is kept, and the job named.
    -DropJobs drops those jobs first, then archives.
    .PARAMETER OlderThan
    Days, 1 to 3650. Archives the Claude chats whose transcript has not been
    written for more than that many days, before Claude Code's own cleanup
    (cleanupPeriodDays in its settings.json, 30 unless set) deletes them. The
    target is optional with it, and narrows the chats by title as usual. The
    chats are listed, oldest first, and one question covers them all; -Force
    skips it. Claude chats only: Codex and Copilot keep their own, and Gemini
    CLI and Antigravity chats are not archived.
    .PARAMETER WhatIf
    With -OlderThan, list the chats and change nothing.
    .EXAMPLE
    chatarchive 44e899d3
    .EXAMPLE
    chatarchive "Parser rewrite"
    .EXAMPLE
    chatarchive -OlderThan 25
    .LINK
    chatrestore
    .LINK
    chatrm
    #>
    param(
        [Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Target,
        [string[]]$Provider,
        [switch]$Force,
        [switch]$AllProjects,
        [switch]$NoWait,
        [switch]$WaitForIdle,
        [switch]$DropJobs,
        [ValidateRange(1, 3650)][int]$OlderThan,
        [switch]$WhatIf
    )
    Set-StrictMode -Off
    Invoke-ChatTake -Target $Target -Provider $Provider -Force:$Force -AllProjects:$AllProjects -NoWait:$NoWait -DropJobs:$DropJobs -OlderThan $OlderThan -WhatIf:$WhatIf -Archive
}

function Get-ChatClaudeCleanupDays {
    # How long Claude Code keeps an idle transcript: cleanupPeriodDays in its
    # settings.json, 30 when unset or not a positive whole number.
    Set-StrictMode -Off
    $n = (Read-ChatqJson (Join-Path $script:ChatClaudeHome 'settings.json')).cleanupPeriodDays
    if ($n -is [ValueType] -and $n -isnot [bool] -and $n -gt 0 -and $n -le [int]::MaxValue -and $n -eq [math]::Floor($n)) { return [int]$n }
    return 30
}

function Invoke-ChatTake {
    # chatrm's body and chatarchive's, one path: ids or a title, the asking,
    # the jobs that hold a chat, the reload advice after. -Archive puts each
    # chat away (Save-ChatArchive) rather than deleting it (Remove-ChatSession).
    # Both ask the windows that had a Claude chat as a tab to close it
    # (Get-ChatCloseTabs), read before it goes. An archive of a chat open in
    # a window goes ahead only when a window names its tab, so there is one
    # to close; with none, Save-ChatArchive keeps it.
    # -OlderThan (chatarchive only): the Claude chats idle longer than that
    # many days, listed and asked about once, then put away as any other.
    param([string[]]$Target, [string[]]$Provider, [switch]$Force, [switch]$AllProjects, [switch]$NoWait, [switch]$DropJobs, [switch]$Archive, [int]$OlderThan, [switch]$WhatIf)
    Set-StrictMode -Off
    $cmd = if ($Archive) { 'chatarchive' } else { 'chatrm' }
    if ($OlderThan -and $Provider -and @($Provider | Where-Object { $_ -ne 'claude' }).Count) {
        Write-Host "  -OlderThan archives Claude chats only: Codex and Copilot keep their own, Gemini CLI and Antigravity chats are not archived" -ForegroundColor Yellow
        return
    }
    # -WhatIf lists only the -OlderThan sweep; on a title it would be a
    # dry run that moves the chat anyway
    if ($WhatIf -and -not $OlderThan) {
        Write-Host "  -WhatIf works with -OlderThan only: nothing changed" -ForegroundColor Yellow
        return
    }
    if (-not $Target -and -not $OlderThan) { Write-Error "usage: $cmd <id>... | `"<title>`" [-Force] [-AllProjects] [-NoWait] [-DropJobs]"; return }
    $tabs = [System.Collections.Generic.List[object]]::new()
    # who is live is read once per run, not once per chat of a long list
    $liveRun = @{}
    # one step for both paths below: delete, or put away
    $take = {
        param($h)
        $t = @(Get-ChatCloseTabs $h)
        $live = @()
        if ($Archive -and $h.Provider -eq 'claude') {
            if (-not $liveRun.ContainsKey('Live')) { $liveRun.Live = @(Get-ChatqLiveSessions $env:CLAUDE_CONFIG_DIR) }
            $live = $liveRun.Live
        }
        # no window lists the chat: ask those showing a tab of its label. An
        # archive of a chat still open is kept, so nothing is closed for it
        $left = @()
        if (-not $t.Count -and -not ($Archive -and @($live | Where-Object { [string](Get-ChatField $_ 'SessionId') -eq $h.Record.Id }).Count)) {
            $left = @(Request-ChatTabClose $h -Archive:$Archive)
        }
        if ($Archive) { $gone = if ($h.Provider -eq 'claude') { Save-ChatArchive $h -Live $live -Closing:([bool]$t.Count) } else { Save-ChatArchive $h -Closing:([bool]$t.Count) } }
        else { $gone = Remove-ChatSession $h }
        if ($gone) {
            foreach ($e in $t) { $tabs.Add($e) }
            if ($left.Count) {
                Write-Host "           its tab in $($left -join ' and ') may still be open (its label is shared with another chat) - close it there" -ForegroundColor Yellow
            }
        }
        return $gone
    }
    $names = if ($Provider) { $Provider } else { @($script:ChatProviders.Keys) }
    $deleted = 0
    # an Antigravity CLI chat is in no VS Code list: no reload to advise for it
    $listed = 0
    $lastTitle = ''
    $byId = -not ($Target | Where-Object { $_ -notmatch '^[0-9a-fA-F]{6,}(-[0-9a-fA-F-]*)?$' })

    if ($OlderThan) {
        $days = Get-ChatClaudeCleanupDays
        Write-Host "  Claude Code deletes chats idle over $days days (cleanupPeriodDays in settings.json)." -ForegroundColor DarkGray
        # the transcript's last-write time: what Claude's cleanup most likely
        # goes by, and the index's Mtime, so a chat opened and left alone
        # counts as idle however recently its title was touched
        $cutoff = [datetime]::UtcNow.AddDays(-$OlderThan)
        $old = @(Find-ChatSessions -Needle ($Target -join ' ') -Provider 'claude' -TitleOnly -AllProjects:$AllProjects |
                Where-Object { $_.File.LastWriteTimeUtc -lt $cutoff } | Sort-Object { $_.File.LastWriteTimeUtc })
        if (-not $old) { Write-Host "  no chats idle over $OlderThan days"; return }
        $width = [Math]::Max(20, $Host.UI.RawUI.WindowSize.Width - 1)
        Write-Host ''
        foreach ($o in $old) {
            Write-Host (Format-ChatCell ('  {0,4}  {1}  {2}' -f (Get-ChatAge $o.File.LastWriteTime), $o.Record.Title, $o.Record.Id.Substring(0, [Math]::Min(8, $o.Record.Id.Length))) $width)
        }
        if ($WhatIf) { Write-Host '     -WhatIf: nothing changed' -ForegroundColor DarkGray; return }
        if (-not $Force) {
            Write-Host ''
            if ((Read-ChatAnswer "  Archive these $($old.Count) chats? [y/N]") -notmatch '^(y|yes)$') { Write-Host 'nothing archived'; return }
        }
        foreach ($m in $old) {
            if (Test-ChatJobsHold $m -DropJobs:$DropJobs) { continue }
            if (& $take $m) { $deleted++; $lastTitle = $m.Record.Title; if ($m.Provider -ne 'antigravity') { $listed++ } }
        }
    }
    # ids are not scoped to the project: a whole id names one chat wherever it
    # is. Part of one can name several, and those are asked about as a title's
    # several are.
    elseif ($byId) {
        # every target is matched before anything goes: taking one chat first
        # would leave a later fragment of it and another with one match
        $picked = [ordered]@{}   # by file, so no chat is taken twice
        $declined = $false
        $uuid = '^[0-9a-fA-F]{8}-([0-9a-fA-F]{4}-){3}[0-9a-fA-F]{12}$'
        foreach ($id in $Target) {
            $chats = [ordered]@{}
            $unread = [System.Collections.Generic.List[string]]::new()
            foreach ($name in $names) {
                $p = $script:ChatProviders[$name]
                if (-not $p) { continue }
                foreach ($file in @(& $p.Discover)) {
                    # substring, not prefix: Codex buries the uuid after a timestamp.
                    # Gemini CLI's file name holds only the id's first 8 characters,
                    # so the rest of a full id is checked against the row's Id
                    # An Antigravity transcript is always transcript.jsonl: the id is its
                    # brain folder's name.
                    $key = if ($name -eq 'gemini') { $id.Substring(0, [Math]::Min(8, $id.Length)) } else { $id }
                    # and a Copilot CLI chat's is events.jsonl in a folder named by it
                    $base = if ($name -eq 'antigravity') { $file.Directory.Parent.Parent.Name } elseif ($name -eq 'copilotcli') { $file.Directory.Name } else { $file.BaseName }
                    if ($base -notlike "*$key*") { continue }
                    $rec = & $p.Describe $file
                    if (-not $rec) {
                        # a killed Antigravity chat, hidden on purpose, or a
                        # file that cannot be opened now, which part of an id
                        # must not skip: it would leave one match, unasked
                        if ($id -notmatch $uuid) {
                            try { (Open-ChatRead $file.FullName).Dispose() }
                            catch { if (Test-Path -LiteralPath $file.FullName) { $unread.Add($file.FullName) } }
                        }
                        continue
                    }
                    if ($name -eq 'gemini' -and $rec.Id -notlike "$id*") { continue }
                    $hit = [pscustomobject]@{ Provider = $name; File = $file; Record = $rec }
                    # one chat can have two files - a Claude transcript in two
                    # project folders - and both are it. Only a whole id says
                    # so: a Gemini file with no first line has 8 characters
                    $chat = if ($rec.Id -match $uuid) { "$name|$($rec.Id)" } else { $file.FullName }
                    if (-not $chats.Contains($chat)) { $chats[$chat] = [System.Collections.Generic.List[object]]::new() }
                    $chats[$chat].Add($hit)
                }
            }
            if ($unread.Count) {
                $why = "cannot read $($unread -join ', ')"
                if (-not $Force) {
                    Write-Warning "$why - $id may name more than one chat, so none is taken for it: type a whole id"
                    $declined = $true
                    continue
                }
                Write-Warning "$why - left where it is"
            }
            elseif (-not $chats.Count) { Write-Warning "no transcript for $id - already deleted, or wrong id"; continue }
            $of = @($chats.Values)
            if ($of.Count -gt 1 -and -not $Force) {
                $one = Select-ChatOne @($of | ForEach-Object { $_[0] }) -Command $cmd
                if (-not $one) { $declined = $true; continue }
                $of = @($of | Where-Object { $_[0] -eq $one })
            }
            foreach ($files in $of) { foreach ($h in $files) { $picked[$h.File.FullName] = $h } }
        }
        if ($declined -and -not $picked.Count) { Write-Host "nothing $(if ($Archive) { 'archived' } else { 'deleted' })"; return }
        foreach ($h in @($picked.Values)) {
            if (Test-ChatJobsHold $h -DropJobs:$DropJobs) { continue }
            if (& $take $h) { $deleted++; $lastTitle = $h.Record.Title; if ($h.Provider -ne 'antigravity') { $listed++ } }
        }
    }
    else {
        $needle = $Target -join ' '
        $matched = @(Find-ChatSessions -Needle $needle -Provider $Provider -TitleOnly -AllProjects:$AllProjects)
        if (-not $matched) {
            $where = if ($AllProjects) { '' } else { ' here - add -AllProjects to look wider' }
            Write-Warning "no chat titled like '$needle'$where"
            return
        }

        # Titles match on substring, so one hit does NOT mean the right hit:
        # 'Haiku' matched 'Haiku ChatGPT Opus Astra' and, with a single match
        # taken as consent, deleted it outright. Typing a whole title is a
        # decision; typing a fragment is a search, and a search must not delete.
        $exact = $matched.Count -eq 1 -and
        $matched[0].Record.Title.Equals($needle, [StringComparison]::OrdinalIgnoreCase)

        $chosen = if ($Force) { $matched }
        elseif ($matched.Count -eq 1 -and -not $exact) {
            # the one guard that also covers scripts, -NoProfile and no-VT
            # hosts, where no key handler exists to fill the title in first
            if (Confirm-ChatOne $matched[0] $needle -Archive:$Archive) { @($matched[0]) } else { @() }
        }
        else {
            $one = Select-ChatOne $matched -Command $cmd
            if ($one) { @($one) } else { @() }
        }

        if (-not $chosen) { Write-Host "nothing $(if ($Archive) { 'archived' } else { 'deleted' })"; return }
        foreach ($m in $chosen) {
            # already shown once - by the confirm above, or by the picker list
            if (Test-ChatJobsHold $m -DropJobs:$DropJobs) { continue }
            if (& $take $m) { $deleted++; $lastTitle = $m.Record.Title; if ($m.Provider -ne 'antigravity') { $listed++ } }
        }
    }

    if ($deleted -and $listed) {
        $what = if ($deleted -eq 1) { $lastTitle } else { "$deleted chats" }
        $kind = if ($Archive) { 'archived' } else { 'deleted' }
        # waiting is the default, -NoWait the way out: a reload taken
        # mid-answer loses the answer, so the safe moment is worth the wait
        Write-ChatGhostAdvice -WaitForIdle:(-not $NoWait) -AllProjects:$AllProjects -Title $what -Kind $kind -CloseTabs $tabs.ToArray()
    }
}

#endregion
