# tests/vectors/overlay-jobrow.ps1: native/vectors/overlay-jobrow.json, what
# New-ChatqJob is given for a chat it continues (native/overlay/collect/src/
# jobrow.rs). Four kinds of case, each in a zone (input.zone: its Windows id,
# and the offset the Rust runner reads it by):
#
# - index: Get-ChatIndex over input.index (data/chat-index.csv, as text; bom
#   puts a UTF-8 mark in front) - {rows}, each row's columns as Import-Csv
#   reads them, or no rows where the file is missing, empty or unreadable.
# - row: Get-ChatqRowById input.call {id, provider, path, cwd} against the
#   index and the transcripts of input.files - {row}: null, or the row's
#   provider, id, title, titled, group, path and whenMs (its When, as epoch
#   ms: the index's string, or the time Describe made).
# - info: Get-ChatqJobInfo of the transcript of input.file (rowPath: where
#   the row says it is - file, or missing) in the project folder named by
#   input.group - {error, cwd, mode, model}, or just {error} where it gives
#   one.
# - codexinfo: Get-ChatqJobInfo of a Codex chat, its rollout the transcript of
#   input.file (rowPath: file, missing, none, or dir - the path is a folder) -
#   Get-ChatqCodexMeta (the head's first cwd, the last turn_context of the
#   tail or of the whole file: its sandbox_policy, model, effort, cwd) and
#   ConvertTo-ChatqCodexSandbox: {error, cwd, mode, sandbox, sandboxUnknown,
#   network, model, effort}, or just {error} where it gives one (a path that
#   is a folder opens as nothing and gives one). The group is none: a Codex chat's folder need
#   not exist, and nothing is slugged. viaStep: the case is one the Rust side
#   leaves to the step - the answer is PowerShell's, and the Rust runner only
#   asserts that it answers none. What is pinned: the marker and the line
#   found, the sandbox words, network, the effort's two homes, the cwd's two,
#   the file's two ends and the 512 KB cut, a line over 200000 units, CRLF
#   and a BOM. Left out: the Approval, which no job keeps.
# - restart: Get-ChatqRestartPrompt of input.row {mid, cause, tasks} -
#   {prompt}.
# - continue: Invoke-ChatqContinueChats of input.items {id, title, path, cwd,
#   why, limitUuid, mid, cause, tasks} over the index, transcripts and queue of
#   the case (jobs: files {name, text} left in data/queue; heldTitles: the text
#   of data/held-titles.json), with the clock at input.now and
#   $env:CLAUDE_CONFIG_DIR input.configDir (null: unset) - {queued, had, fails,
#   queue, log, watcher}. queued is each job's seq, kind, rule, title,
#   sessionId, cwd, home, modeAtQueue, model, restartUuid (null where none),
#   promptFile and prompt (the file's text); queue is data/queue's names,
#   sorted ordinally; log is jobs.log's lines, the stamp cut.
# - request: Request-ChatqWatcher input.wake (poke or now) with a watcher
#   holding the lock when input.alive, an older wake file of text input.
#   wakeBefore when given, and a start that answers input.spawn (ok or false) -
#   {alive, spawned, watcher}.
#
# watcher is what the watcher seam saw: $script:ChatqSpawn records the engine
# of each launch it is asked for (spawns) and starts nothing, and wake is the
# text data/wake holds, or null where it was not written. A continue asks for
# no watcher: the caller does that once.
#
# Paths are made in a data/ of the case's own: {D} stands for it (the drive
# letter upper case, {d} lower), {G} for the slug of {D}\proj, the folder
# Claude files a chat of that cwd under. In a line of a transcript {D} is
# written with its backslashes doubled, as the JSON holds it. The Rust
# runner makes the same; answers hold them put back. mkdirs are folders of
# {D} made first.
#
# A transcript is lines joined by input eol (LF, or CRLF), with a final one,
# after a BOM when input.bom; a line is a string or a recipe {head, repeat,
# count, tail}. Times are UTC stamps.

function Get-NvJobrowZone { [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 } }
function Get-NvJobrowId([int]$N) { '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c{0:x4}' -f $N }
function Get-NvJobrowChars([int[]]$Codes) { return (-join @(foreach ($c in $Codes) { [char]$c })) }

function Get-NvJobrowUser([string]$Text, [string]$At = '2026-10-19T09:00:00.000Z', [string]$Extra = '', [string]$Cwd = '{D}\\proj') {
    # a typed prompt; Extra is raw JSON members, with a comma in front
    '{"type":"user","timestamp":"' + $At + '","cwd":"' + $Cwd + '"' + $Extra + ',"message":{"role":"user","content":"' + $Text + '"}}'
}
function Get-NvJobrowAsst([string]$Model = 'claude-opus-4-1', [string]$At = '2026-10-19T09:00:05.000Z') {
    '{"type":"assistant","timestamp":"' + $At + '","cwd":"{D}\\proj","message":{"model":"' + $Model + '","role":"assistant","content":[{"type":"text","text":"ok"}]}}'
}
function Get-NvJobrowFiller([int]$N) { [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = $N; tail = '"}' } }

function Get-NvJobrowCodexMeta([string]$Cwd = '"cwd":"{D}\\proj"') {
    # a Codex rollout's first line; Cwd is the raw JSON member ('' for none)
    '{"timestamp":"2026-10-19T09:00:00.000Z","type":"session_meta","payload":{"id":"codex-1",' + $Cwd + ',"originator":"codex_cli_rs"}}'
}
function Get-NvJobrowTurn([string]$Policy = '{"type":"workspace-write","network_access":false}', [string]$Extra = '', [string]$Marker = '"type":"turn_context"', [string]$Cwd = '"cwd":"{D}\\proj",') {
    # a turn_context record; Policy and Extra are raw JSON ('' for no sandbox_policy / no more members)
    '{"timestamp":"2026-10-19T09:01:00.000Z",' + $Marker + ',"payload":{"turn_id":"t1",' + $Cwd + '"approval_policy":"on-request"' + $(if ($Policy) { ',"sandbox_policy":' + $Policy }) + $Extra + '}}'
}

function New-NvJobrowFile([string]$Id, $Lines, [string]$Mtime = '2026-10-19T10:00:00Z', $Extra) {
    $f = [ordered]@{ id = $Id; dir = '{G}'; lines = @($Lines); mtime = $Mtime }
    if ($Extra) { foreach ($k in @($Extra.Keys)) { $f[$k] = $Extra[$k] } }
    return $f
}

function New-NvJobrowIndexRow([string]$Id, $Over) {
    $r = [ordered]@{
        Provider = 'claude'; Path = ('{D}\claude\projects\{G}\' + $Id + '.jsonl'); Size = '100'; Mtime = '200'; Id = $Id
        Title = 'From the index'; Titled = 'auto'; Group = '{G}'; Hidden = 'False'; When = '2026-10-19T18:00:00.0000000+09:00'
        First = ''; Last = ''; Cwd = '{D}\proj'; NoCwd = 'False'
    }
    if ($Over) { foreach ($k in @($Over.Keys)) { $r[$k] = $Over[$k] } }
    return $r
}

function Get-NvJobrowCsv($Rows, [string[]]$Skip = @(), [string]$Eol = "`n", [switch]$NoFinalEol) {
    # as Export-Csv writes it: every field quoted, a quote doubled
    $q = { param($v) '"' + ([string]$v).Replace('"', '""') + '"' }
    $keys = @(@($Rows)[0].Keys | Where-Object { $Skip -notcontains $_ })
    $lines = @(, (($keys | ForEach-Object { & $q $_ }) -join ','))
    foreach ($r in @($Rows)) { $lines += (($keys | ForEach-Object { & $q $r[$_] }) -join ',') }
    $t = $lines -join $Eol
    if (-not $NoFinalEol) { $t += $Eol }
    return $t
}

function New-NvJobrowCase([string]$Name, [string]$Kind, $Fields) {
    $in = [ordered]@{ kind = $Kind; zone = (Get-NvJobrowZone) }
    foreach ($k in @($Fields.Keys)) { $in[$k] = $Fields[$k] }
    return [ordered]@{ name = $Name; input = $in }
}

function New-NvJobrowIndexCase([string]$Name, [string]$Text, [switch]$Bom) {
    $ix = [ordered]@{ text = $Text }
    if ($Bom) { $ix['bom'] = $true }
    New-NvJobrowCase $Name 'index' ([ordered]@{ index = $ix })
}

function New-NvJobrowRowCase([string]$Name, [string]$Id, $Files, [string]$Provider = 'claude', [string]$Path = '', [string]$Cwd = '', [string]$Index, [switch]$Bom) {
    $f = [ordered]@{}
    if ($Index) { $ix = [ordered]@{ text = $Index }; if ($Bom) { $ix['bom'] = $true }; $f['index'] = $ix }
    if ($Files) { $f['files'] = @($Files) }
    $f['call'] = [ordered]@{ id = $Id; provider = $Provider; path = $Path; cwd = $Cwd }
    New-NvJobrowCase $Name 'row' $f
}

function New-NvJobrowInfoCase([string]$Name, $File, [string]$Group = '{G}', [string]$RowPath = 'file', $MkDirs = @('proj')) {
    New-NvJobrowCase $Name 'info' ([ordered]@{ mkdirs = @($MkDirs); file = $File; group = $Group; rowPath = $RowPath })
}

function New-NvJobrowCodexCase([string]$Name, $File, [string]$RowPath = 'file', [switch]$ViaStep) {
    $f = [ordered]@{ file = $File; rowPath = $RowPath }
    if ($ViaStep) { $f['viaStep'] = $true }
    New-NvJobrowCase $Name 'codexinfo' $f
}

function New-NvJobrowRestartCase([string]$Name, [bool]$Mid, [string]$Cause, $Tasks) {
    $r = [ordered]@{ mid = $Mid; cause = $Cause; tasks = @($Tasks) }
    New-NvJobrowCase $Name 'restart' ([ordered]@{ row = $r })
}

function New-NvJobrowTask([string]$Kind, [string]$Id, [string]$Note) { [ordered]@{ kind = $Kind; id = $Id; note = $Note } }

function New-NvJobrowQueued([string]$Id, [string]$State, [string]$Session, [int]$Seq = 1) {
    # <Id>.json: a job another process left in the queue, of a chat
    $sid = if ($Session) { '"' + $Session + '"' } else { 'null' }
    [ordered]@{ name = "$Id.json"; text = '{"id":"' + $Id + '","kind":"prompt","state":"' + $State + '","seq":' + $Seq + ',"sessionId":' + $sid + ',"title":"an old job","promptFile":null,"createdAt":"2026-10-19T01:00:00.0000000Z","endedAt":null}' }
}

function New-NvJobrowItem([string]$Id, [string]$Title = 'A chat', [string]$Path = '', [string]$Cwd = '', [string]$Why = '', [string]$LimitUuid = '', [bool]$Mid = $false, [string]$Cause = '', $Tasks = @()) {
    [ordered]@{ id = $Id; title = $Title; path = $Path; cwd = $Cwd; why = $Why; limitUuid = $LimitUuid; mid = $Mid; cause = $Cause; tasks = @($Tasks) }
}

function New-NvJobrowContinueCase([string]$Name, $Items, $Files, [string]$Index, $Jobs, [string]$Held, [bool]$Config = $true, $MkDirs = @('proj')) {
    $f = [ordered]@{ now = '2026-10-19T20:30:15.2500000Z'; configDir = $(if ($Config) { '{D}\claude' } else { $null }); mkdirs = @($MkDirs) }
    if ($Index) { $f['index'] = [ordered]@{ text = $Index } }
    if ($Files) { $f['files'] = @($Files) }
    if ($Jobs) { $f['jobs'] = @($Jobs) }
    if ($Held) { $f['heldTitles'] = $Held }
    $f['items'] = @($Items)
    New-NvJobrowCase $Name 'continue' $f
}

function New-NvJobrowRequestCase([string]$Name, [bool]$Alive, [string]$Wake = 'poke', [string]$Spawn = 'ok', [string]$WakeBefore) {
    $f = [ordered]@{ alive = $Alive; wake = $Wake; spawn = $Spawn }
    if ($WakeBefore) { $f['wakeBefore'] = $WakeBefore }
    New-NvJobrowCase $Name 'request' $f
}

function Expand-NvJobrowText([string]$S, [string]$Data, [switch]$Json) {
    $up = $Data.Substring(0, 1).ToUpperInvariant() + $Data.Substring(1)
    $low = $Data.Substring(0, 1).ToLowerInvariant() + $Data.Substring(1)
    $slug = Get-ChatSlug ($up + '\proj')
    if ($Json) { $up = $up.Replace('\', '\\'); $low = $low.Replace('\', '\\') }
    return $S.Replace('{D}', $up).Replace('{d}', $low).Replace('{G}', $slug)
}

function Convert-NvJobrowBack($S, [string]$Data) {
    # an answer's paths with the case's folder put back as {D}, {d} and {G}
    if ($null -eq $S) { return $null }
    $up = $Data.Substring(0, 1).ToUpperInvariant() + $Data.Substring(1)
    $low = $Data.Substring(0, 1).ToLowerInvariant() + $Data.Substring(1)
    $slug = Get-ChatSlug ($up + '\proj')
    return ([string]$S).Replace($up, '{D}').Replace($low, '{d}').Replace($slug, '{G}')
}

function Get-NvJobrowLine($L, [string]$Data) {
    if ($L -is [string]) { return (Expand-NvJobrowText $L $Data -Json) }
    return ([string]$L.head) + ([string]$L.repeat * [int]$L.count) + ([string]$L.tail)
}

function Get-NvJobrowFilePath([string]$Projects, $F, [string]$Data) {
    return (Join-Path (Join-Path $Projects (Expand-NvJobrowText ([string]$F.dir) $Data)) "$($F.id).jsonl")
}

function Write-NvJobrowFiles([string]$Projects, $Files, [string]$Data) {
    foreach ($f in @($Files)) {
        $p = Get-NvJobrowFilePath $Projects $f $Data
        $dir = Split-Path $p -Parent
        $null = New-Item -ItemType Directory -Path $dir -Force
        $eol = if (Get-NvHas $f 'eol') { [string]$f.eol } else { "`n" }
        $text = (@(@($f.lines) | ForEach-Object { Get-NvJobrowLine $_ $Data }) -join $eol) + $eol
        $bytes = $script:NvUtf8.GetBytes($text)
        if ((Get-NvHas $f 'bom') -and $f.bom) { $bytes = [byte[]](@(0xEF, 0xBB, 0xBF) + $bytes) }
        [IO.File]::WriteAllBytes($p, $bytes)
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
        if (Get-NvHas $f 'sidecar') {
            $sd = Join-Path $dir ([string]$f.id)
            $null = New-Item -ItemType Directory -Path $sd -Force
            [IO.File]::WriteAllText((Join-Path $sd 'custom-title.json'), [string]$f.sidecar, $script:NvUtf8)
        }
    }
}

function Get-NvJobrowMs($When) {
    # an 'o' time, or the index's own text, as epoch ms; null where it is no time
    if ([string]::IsNullOrEmpty([string]$When)) { return $null }
    try { return [int64][DateTimeOffset]::Parse([string]$When, $script:NvInv).ToUnixTimeMilliseconds() } catch { return $null }
}

function Get-NvJobrowText($V) { if ($null -eq $V) { return $null } return [string]$V }

function Invoke-NvJobrowWatched($In, [string]$Data) {
    # a continue (Invoke-ChatqContinueChats) or a request (Request-ChatqWatcher)
    # with the watcher seam recording, in the case's data/; see the header
    $q = $script:ChatqQueueDir
    if (Get-NvHas $In 'jobs') {
        $null = New-Item -ItemType Directory -Path $q -Force
        foreach ($f in @($In.jobs)) { [IO.File]::WriteAllBytes((Join-Path $q ([string]$f.name)), $script:NvUtf8.GetBytes([string]$f.text)) }
    }
    if (Get-NvHas $In 'heldTitles') { [IO.File]::WriteAllBytes($script:ChatqHeldTitlesPath, $script:NvUtf8.GetBytes([string]$In.heldTitles)) }
    if (Get-NvHas $In 'wakeBefore') { [IO.File]::WriteAllBytes($script:ChatqWakePath, $script:NvUtf8.GetBytes([string]$In.wakeBefore)) }
    $spawnWas = $script:ChatqSpawn
    $configWas = $env:CLAUDE_CONFIG_DIR
    $script:NvJobrowSpawns = [System.Collections.Generic.List[string]]::new()
    $script:NvJobrowStarts = -not ((Get-NvHas $In 'spawn') -and [string]$In.spawn -eq 'false')
    $held = $null
    try {
        $script:ChatqSpawn = { param($l) [void]$script:NvJobrowSpawns.Add([string]$l.Engine); return $script:NvJobrowStarts }
        $env:CLAUDE_CONFIG_DIR = $(if ((Get-NvHas $In 'configDir') -and $In.configDir) { Expand-NvJobrowText ([string]$In.configDir) $Data } else { $null })
        $res = [ordered]@{}
        if ([string]$In.kind -eq 'request') {
            if ($In.alive) { $held = [IO.File]::Open($script:ChatqLockPath, 'OpenOrCreate', 'ReadWrite', 'None') }
            $r = Request-ChatqWatcher -Wake ([string]$In.wake)
            $res['alive'] = [bool]$r.Alive
            $res['spawned'] = [bool]$r.Spawned
        }
        else {
            $items = @(foreach ($i in @($In.items)) {
                    [pscustomobject]@{
                        Id = [string]$i.id; Title = [string]$i.title; Path = (Expand-NvJobrowText ([string]$i.path) $Data); Cwd = (Expand-NvJobrowText ([string]$i.cwd) $Data)
                        Why = [string]$i.why; LimitUuid = [string]$i.limitUuid; Mid = [bool]$i.mid; Cause = [string]$i.cause
                        Tasks = @(foreach ($t in @($i.tasks)) { [pscustomobject]@{ Kind = [string]$t.kind; Id = [string]$t.id; Note = [string]$t.note } })
                    }
                })
            $r = Use-NvClock ([string]$In.now) { Invoke-ChatqContinueChats -Items $items }
            $res['queued'] = @(foreach ($j in @($r.Queued)) {
                    $u = $j.PSObject.Properties['restartUuid']
                    [ordered]@{
                        seq = [int]$j.seq; kind = [string]$j.kind; rule = (Get-NvJobrowText $j.rule); title = [string]$j.title; sessionId = [string]$j.sessionId
                        cwd = (Convert-NvJobrowBack $j.cwd $Data); home = (Convert-NvJobrowBack (Get-NvJobrowText $j.home) $Data); modeAtQueue = (Get-NvJobrowText $j.modeAtQueue)
                        model = (Get-NvJobrowText $j.model); restartUuid = $(if ($u) { Get-NvJobrowText $u.Value } else { $null }); promptFile = [string]$j.promptFile
                        prompt = [IO.File]::ReadAllText((Join-Path $q ([string]$j.promptFile)), $script:NvUtf8)
                    }
                })
            $res['had'] = [string[]]@($r.Had)
            $res['fails'] = [string[]]@($r.Fails)
            $names = [string[]]@(Get-ChildItem -LiteralPath $q -Force -EA SilentlyContinue | ForEach-Object { if ($_.PSIsContainer) { $_.Name + '/' } else { $_.Name } })
            [Array]::Sort($names, [StringComparer]::Ordinal)
            $res['queue'] = @($names)
            $lp = Join-Path $script:ChatqLogDir 'jobs.log'
            $res['log'] = @(if (Test-Path -LiteralPath $lp) {
                    $parts = [IO.File]::ReadAllText($lp, $script:NvUtf8).Split("`n")
                    if ($parts[$parts.Count - 1] -eq '') { $parts = $parts[0..($parts.Count - 2)] }
                    foreach ($line in $parts) { [regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') }
                })
        }
        $wake = if (Test-Path -LiteralPath $script:ChatqWakePath) { [IO.File]::ReadAllText($script:ChatqWakePath, $script:NvUtf8).TrimEnd("`r", "`n") } else { $null }
        $res['watcher'] = [ordered]@{ spawns = [string[]]@($script:NvJobrowSpawns); wake = $wake }
        return $res
    }
    finally {
        if ($held) { $held.Dispose() }
        $script:ChatqSpawn = $spawnWas
        $env:CLAUDE_CONFIG_DIR = $configWas
    }
}

Register-NvVector -Name 'overlay-jobrow' -About "What New-ChatqJob is given for a chat it continues (native/overlay/collect/src/jobrow.rs): Get-ChatIndex's rows, Get-ChatqRowById (the index, else the claude Describe of the transcript), Get-ChatqJobInfo and Get-ChatqRestartPrompt, and Invoke-ChatqContinueChats and Request-ChatqWatcher that put them together. input.kind: index (text of data/chat-index.csv), row (call {id, provider, path, cwd}, files), info (file, group, rowPath), codexinfo (a Codex chat's Get-ChatqJobInfo: file, rowPath, viaStep), restart (row {mid, cause, tasks}), continue (items, over the index, files and queue; now, configDir) or request (wake, alive, spawn); {D}, {d} and {G} stand for the case's data folder and the slug of its proj folder" -Cases {
    $id1 = Get-NvJobrowId 1
    $id2 = Get-NvJobrowId 2
    $id3 = Get-NvJobrowId 3
    $hangul = Get-NvJobrowChars 0xD55C, 0xAE00
    $emoji = [char]::ConvertFromUtf32(0x1F600)
    $path1 = '{D}\claude\projects\{G}\' + $id1 + '.jsonl'
    $head = Get-NvJobrowUser 'Fix the build'
    $one = { param($lines, $extra) New-NvJobrowFile $id1 @($lines) '2026-10-19T10:00:00Z' $extra }
    $csvRows = { param($rows, $skip = @()) Get-NvJobrowCsv @($rows) $skip }
    $r1 = New-NvJobrowIndexRow $id1
    $r2 = New-NvJobrowIndexRow $id2 ([ordered]@{ Title = 'Second'; Titled = 'renamed'; Provider = 'codex'; When = '2026-10-18T01:00:00.0000000Z' })
    $r3 = New-NvJobrowIndexRow $id3 ([ordered]@{ Title = 'Hidden one'; Hidden = 'True' })

    # --- Get-ChatIndex: the index's rows ----------------------------------------
    New-NvJobrowIndexCase 'index: rows as Export-Csv writes them' (& $csvRows @($r1, $r2, $r3))
    New-NvJobrowIndexCase 'index: previews split at the unit separator, empty parts dropped' (& $csvRows @((New-NvJobrowIndexRow $id1 ([ordered]@{ First = ('one' + [char]0x1F + 'two' + [char]0x1F + [char]0x1F + 'three'); Last = ([char]0x1F + 'end') }))))
    New-NvJobrowIndexCase 'index: no Cwd column (an older build)' (& $csvRows @($r1, $r2) @('Cwd', 'NoCwd'))
    New-NvJobrowIndexCase 'index: NoCwd True and an empty Cwd' (& $csvRows @((New-NvJobrowIndexRow $id1 ([ordered]@{ Cwd = ''; NoCwd = 'True' }))))
    New-NvJobrowIndexCase 'index: a BOM' (& $csvRows @($r1, $r2)) -Bom
    New-NvJobrowIndexCase 'index: a BOM and Korean' (& $csvRows @((New-NvJobrowIndexRow $id1 ([ordered]@{ Title = $hangul })))) -Bom
    New-NvJobrowIndexCase 'index: CRLF line ends' (Get-NvJobrowCsv @($r1, $r2) @() "`r`n")
    New-NvJobrowIndexCase 'index: no line end after the last row' (Get-NvJobrowCsv @($r1, $r2) @() "`n" -NoFinalEol)
    New-NvJobrowIndexCase 'index: a title with a comma, a quote and a line break' (& $csvRows @((New-NvJobrowIndexRow $id1 ([ordered]@{ Title = "a, ""b""`nc" }))))
    New-NvJobrowIndexCase 'index: Hidden is True in any case' (& $csvRows @((New-NvJobrowIndexRow $id1 ([ordered]@{ Hidden = 'true' })), (New-NvJobrowIndexRow $id2 ([ordered]@{ Hidden = 'TRUE' })), (New-NvJobrowIndexRow $id3 ([ordered]@{ Hidden = 'yes' }))))
    New-NvJobrowIndexCase 'index: a Size that is no number loses every row' (& $csvRows @($r1, (New-NvJobrowIndexRow $id2 ([ordered]@{ Size = 'big' }))))
    New-NvJobrowIndexCase 'index: a Mtime that is no number loses every row' (& $csvRows @($r1, (New-NvJobrowIndexRow $id2 ([ordered]@{ Mtime = '1x' }))))
    New-NvJobrowIndexCase 'index: an empty Size is 0, a fraction rounds' (& $csvRows @((New-NvJobrowIndexRow $id1 ([ordered]@{ Size = ''; Mtime = '2.5' })), (New-NvJobrowIndexRow $id2 ([ordered]@{ Size = '1.5'; Mtime = '3.5' }))))
    New-NvJobrowIndexCase 'index: a short row has empty fields' ((& $csvRows @($r1)) + '"claude","p"' + "`n")
    New-NvJobrowIndexCase 'index: a blank line between the rows' ((Get-NvJobrowCsv @($r1)) + "`n" + (Get-NvJobrowCsv @($r2) @() "`n").Split("`n")[1] + "`n")
    New-NvJobrowIndexCase 'index: the header alone' ((Get-NvJobrowCsv @($r1)).Split("`n")[0] + "`n")
    New-NvJobrowIndexCase 'index: an empty file' ''
    New-NvJobrowCase 'index: no file' 'index' ([ordered]@{})

    # --- Get-ChatqRowById: the index first ---------------------------------------
    $ix = & $csvRows @($r1, $r2, $r3)
    New-NvJobrowRowCase 'row: an index hit' $id1 $null -Index $ix
    New-NvJobrowRowCase 'row: an index hit holds the index title, not the transcript' $id1 @((& $one @($head, (Get-NvJobrowAsst)))) -Index $ix
    New-NvJobrowRowCase 'row: the id in another case' $id1.ToUpperInvariant() $null -Index $ix
    New-NvJobrowRowCase 'row: the provider in another case' $id1 $null 'Claude' -Index $ix
    New-NvJobrowRowCase 'row: no provider asked' $id2 $null '' -Index $ix
    New-NvJobrowRowCase 'row: the other provider is asked' $id2 $null 'codex' -Index $ix
    New-NvJobrowRowCase 'row: the other provider in another case' $id2 $null 'Codex' -Index $ix
    # a Codex row is the index's whatever its path: never stale, no transcript looked for
    $rx = & $csvRows @((New-NvJobrowIndexRow $id2 ([ordered]@{ Provider = 'codex'; Path = '{D}\gone.jsonl' })), (New-NvJobrowIndexRow $id3 ([ordered]@{ Provider = 'codex'; Path = '{D}\gone.jsonl'; Hidden = 'True' })))
    New-NvJobrowRowCase 'row: a codex row whose file is gone is returned as it is' $id2 $null 'codex' -Index $rx
    New-NvJobrowRowCase 'row: a codex row with no path is returned as it is' $id2 $null 'codex' -Index (& $csvRows @((New-NvJobrowIndexRow $id2 ([ordered]@{ Provider = 'codex'; Path = '' }))))
    New-NvJobrowRowCase 'row: a hidden codex row whose file is gone is none' $id3 $null 'codex' -Index $rx
    New-NvJobrowRowCase 'row: a claude chat of the other provider is no hit, and no transcript' $id2 $null 'claude' -Index $ix
    New-NvJobrowRowCase 'row: a hidden row is none' $id3 $null -Index $ix
    New-NvJobrowRowCase 'row: a hidden row is none whatever the transcript holds' $id3 @((New-NvJobrowFile $id3 @($head))) -Index $ix
    New-NvJobrowRowCase 'row: an index hit with a When of its own text' $id1 $null -Index (& $csvRows @((New-NvJobrowIndexRow $id1 ([ordered]@{ When = '2026-03-01T00:00:00.0000000Z' }))))
    New-NvJobrowRowCase 'row: an index hit with no When' $id1 $null -Index (& $csvRows @((New-NvJobrowIndexRow $id1 ([ordered]@{ When = '' }))))
    New-NvJobrowRowCase 'row: an index of a BOM' $id1 $null -Index $ix -Bom
    New-NvJobrowRowCase 'row: an index that cannot be read gives the transcript' $id1 @((& $one @($head))) -Index (& $csvRows @((New-NvJobrowIndexRow $id1 ([ordered]@{ Size = 'big' }))))
    New-NvJobrowRowCase 'row: an empty id is none' '' @((& $one @($head))) -Index $ix
    # a project folder renamed: Claude Code moved the transcript, the index
    # still names the old folder
    $moved = New-NvJobrowFile $id1 @($head) '2026-10-19T10:00:00Z' ([ordered]@{ dir = 'other-project' })
    New-NvJobrowRowCase 'row: an index row whose file moved is described from its path' $id1 @($moved) -Path ('{D}\claude\projects\other-project\' + $id1 + '.jsonl') -Index $ix
    New-NvJobrowRowCase 'row: an index row whose file moved is found in whichever project folder' $id1 @($moved) -Index $ix
    New-NvJobrowRowCase 'row: an index row whose file is gone everywhere is the index row' $id1 $null -Path '{D}\gone.jsonl' -Index $ix

    # --- Get-ChatqRowById: the claude Describe ----------------------------------
    New-NvJobrowRowCase 'row: described by its path' $id1 @((& $one @($head))) -Path $path1 -Index (& $csvRows @($r2))
    New-NvJobrowRowCase 'row: described with no index' $id1 @((& $one @($head))) -Path $path1
    New-NvJobrowRowCase 'row: described by the slug of its cwd' $id1 @((& $one @($head))) -Cwd '{D}\proj'
    New-NvJobrowRowCase 'row: described by the id alone, in whichever project folder' $id1 @((New-NvJobrowFile $id1 @($head) '2026-10-19T10:00:00Z' ([ordered]@{ dir = 'other-project' })))
    New-NvJobrowRowCase 'row: a path that is gone falls back to the cwd' $id1 @((& $one @($head))) -Path '{D}\gone.jsonl' -Cwd '{D}\proj'
    New-NvJobrowRowCase 'row: a path that is gone and no cwd falls back to the folders' $id1 @((& $one @($head))) -Path '{D}\gone.jsonl'
    New-NvJobrowRowCase 'row: a cwd whose folder has no such chat falls back to the others' $id1 @((New-NvJobrowFile $id1 @($head) '2026-10-19T10:00:00Z' ([ordered]@{ dir = 'other-project' }))) -Cwd '{D}\proj'
    New-NvJobrowRowCase 'row: the id is the file name, not the one asked' $id2 @((& $one @($head))) -Path $path1
    New-NvJobrowRowCase 'row: a path with a slash' $id1 @((& $one @($head))) -Path ($path1.Replace('\', '/'))
    New-NvJobrowRowCase 'row: not found' $id1 $null
    New-NvJobrowRowCase 'row: not found beside another chat' $id2 @((& $one @($head)))
    New-NvJobrowRowCase 'row: another provider is not looked for in the transcripts' $id1 @((& $one @($head))) 'codex'
    New-NvJobrowRowCase 'row: a sidechain is none' $id1 @((& $one @((Get-NvJobrowUser 'Fix the build' '2026-10-19T09:00:00.000Z' ',"isSidechain":true'))))
    New-NvJobrowRowCase 'row: a sidechain on the second line is no sidechain' $id1 @((& $one @($head, (Get-NvJobrowUser 'More' '2026-10-19T09:01:00.000Z' ',"isSidechain":true'))))
    New-NvJobrowRowCase 'row: a sidechain in the first line, found by its path' $id1 @((& $one @((Get-NvJobrowUser 'Fix the build' '2026-10-19T09:00:00.000Z' ',"isSidechain":true'), $head) $null)) -Path $path1
    New-NvJobrowRowCase 'row: a path that is a folder is none' $id1 @((& $one @($head))) -Path '{D}\claude\projects'
    New-NvJobrowRowCase 'row: described from a file with a BOM' $id1 @((& $one @($head) ([ordered]@{ bom = $true })))
    New-NvJobrowRowCase 'row: described from a CRLF file' $id1 @((& $one @($head, (Get-NvJobrowAsst)) ([ordered]@{ eol = "`r`n" })))

    # --- the title: where it comes from -----------------------------------------
    $tfile = { param($lines, $extra) New-NvJobrowRowCase 'x' $id1 @((& $one @($lines) $extra)) }
    $title = { param($name, $lines, $extra) $c = & $tfile $lines $extra; $c['name'] = $name; $c }
    & $title 'title: the first message' @($head, (Get-NvJobrowAsst))
    & $title 'title: the first prompt that is no noise' @((Get-NvJobrowUser '<local-command-caveat>x'), (Get-NvJobrowUser 'Caveat: this'), (Get-NvJobrowUser 'The real one'))
    & $title 'title: white space in a prompt is one space' @((Get-NvJobrowUser 'a   b\n\tc'))
    & $title 'title: a long prompt is cut at 60 and ends in dots' @((Get-NvJobrowUser ('word ' * 20)))
    & $title 'title: Korean' @((Get-NvJobrowUser ($hangul * 3)))
    & $title 'title: an emoji counts two units, the cut after it' @((Get-NvJobrowUser (('x' * 58) + $emoji + 'tail')))
    & $title 'title: no prompt at all' @((Get-NvJobrowAsst))
    & $title 'title: a prompt of noise alone' @((Get-NvJobrowUser '<command-name>/clear</command-name>'))
    & $title 'title: a rename wins' @($head, '{"type":"custom-title","customTitle":"The rename","sessionId":"x"}', '{"type":"ai-title","aiTitle":"The AI''s","sessionId":"x"}')
    & $title 'title: the AI title' @($head, '{"type":"ai-title","aiTitle":"The AI title","sessionId":"x"}')
    & $title 'title: a title with a space after the colon' @($head, '{"type":"ai-title", "aiTitle": "Spaced out"}')
    & $title 'title: the last rename of two' @($head, '{"customTitle":"First name"}', '{"customTitle":"Second name"}')
    & $title 'title: escapes in a title' @($head, ('{"type":"ai-title","aiTitle":"Say \"hi\" caf' + (Get-NvJobrowChars 0xE9) + ' \\ end"}'))
    & $title 'title: an empty rename is no rename' @($head, '{"customTitle":""}', '{"aiTitle":"The AI title"}')
    & $title 'title: the sidecar' @($head) ([ordered]@{ sidecar = '{"customTitle":"From the sidecar"}' })
    & $title 'title: the AI title before the sidecar' @($head, '{"aiTitle":"The AI title"}') ([ordered]@{ sidecar = '{"customTitle":"From the sidecar"}' })
    & $title 'title: a rename before the sidecar' @($head, '{"customTitle":"The rename"}') ([ordered]@{ sidecar = '{"customTitle":"From the sidecar"}' })
    & $title 'title: a sidecar with no title' @($head) ([ordered]@{ sidecar = '{"other":1}' })
    & $title 'title: a sidecar that is no JSON' @($head) ([ordered]@{ sidecar = 'not json' })
    & $title 'title: a rename in the tail of a big file, the prompt in the head' @($head, (Get-NvJobrowFiller 1100000), '{"type":"custom-title","customTitle":"Tail name"}')
    & $title 'title: a prompt in neither end of a big file' @((Get-NvJobrowFiller 600000), $head, (Get-NvJobrowFiller 600000))
    & $title 'title: prompts at both ends of a big file' @($head, (Get-NvJobrowFiller 1100000), (Get-NvJobrowUser 'The last word'))

    # --- the When it holds -------------------------------------------------------
    & $title 'when: the last stamp, before the write time' @((Get-NvJobrowUser 'a' '2026-10-19T08:00:00.000Z'), (Get-NvJobrowAsst 'claude-opus-4-1' '2026-10-19T09:30:00.000Z'))
    & $title 'when: a stamp after the write time is held to it' @((Get-NvJobrowUser 'a' '2026-10-20T08:00:00.000Z'))
    & $title 'when: no stamp is the write time' @('{"type":"user","message":{"role":"user","content":"no stamp"}}')
    & $title 'when: a last stamp that is no time is the write time' @((Get-NvJobrowUser 'a' '2026-10-19T08:00:00.000Z'), '{"type":"x","timestamp":"soon"}')
    & $title 'when: the last stamp of the tail, not the head, of a big file' @((Get-NvJobrowUser 'a' '2026-10-19T01:00:00.000Z'), (Get-NvJobrowFiller 1100000), (Get-NvJobrowAsst 'claude-opus-4-1' '2026-10-19T07:00:00.000Z'))
    & $title 'when: a stamp with an offset' @((Get-NvJobrowUser 'a' '2026-10-19T12:00:00+09:00'))
    # a prompt of white space reads as an empty one, which Describe passes over
    & $title 'title: a first prompt of white space gives way to the next' @((Get-NvJobrowUser '   '), (Get-NvJobrowUser 'The real one'))
    # the autumn clock change, 01:00 to 02:00 lived twice: written at 01:30 PDT,
    # stamped at 01:10 PST. -gt compares the wall clock, so the later stamp stands
    $c = & $title 'when: a stamp after the write time but before it on the clock stands' @((Get-NvJobrowUser 'a' '2026-11-01T09:10:00.000Z')) ([ordered]@{ mtime = '2026-11-01T08:30:00Z' })
    $c['input']['zone'] = [ordered]@{ id = 'Pacific Standard Time'; change = '2026-11-01T09:00:00Z'; before = -420; after = -480 }
    $c

    # --- Get-ChatqJobInfo -------------------------------------------------------
    $mode = { param($m) Get-NvJobrowUser 'a' '2026-10-19T09:00:00.000Z' (',"permissionMode":"' + $m + '"') }
    New-NvJobrowInfoCase 'info: cwd, mode and model' (& $one @((& $mode 'plan'), (Get-NvJobrowAsst)))
    New-NvJobrowInfoCase 'info: no mode is default' (& $one @($head, (Get-NvJobrowAsst)))
    New-NvJobrowInfoCase 'info: no model' (& $one @((& $mode 'acceptEdits')))
    New-NvJobrowInfoCase 'info: the last mode of two' (& $one @((& $mode 'plan'), (Get-NvJobrowAsst), (& $mode 'bypassPermissions')))
    New-NvJobrowInfoCase 'info: a mode with a space after the colon' (& $one @($head, '{"type":"user", "permissionMode": "dontAsk"}'))
    New-NvJobrowInfoCase 'info: a mode in the last 64 KB' (& $one @($head, (Get-NvJobrowFiller 300000), (& $mode 'plan'), (Get-NvJobrowFiller 20000)))
    New-NvJobrowInfoCase 'info: a mode 100 KB from the end, the window grows to 1 MB' (& $one @($head, (Get-NvJobrowFiller 50000), (& $mode 'plan'), (Get-NvJobrowFiller 100000)))
    New-NvJobrowInfoCase 'info: a mode 1.2 MB from the end, the window grows to 8 MB' (& $one @($head, (& $mode 'acceptEdits'), (Get-NvJobrowFiller 1200000)))
    New-NvJobrowInfoCase 'info: the last real model' (& $one @($head, (Get-NvJobrowAsst 'claude-sonnet-4-5'), (Get-NvJobrowAsst 'claude-opus-4-1')))
    New-NvJobrowInfoCase 'info: a synthetic turn is no model' (& $one @($head, (Get-NvJobrowAsst 'claude-opus-4-1'), (Get-NvJobrowAsst '<synthetic>')))
    New-NvJobrowInfoCase 'info: a synthetic model alone is none' (& $one @($head, (Get-NvJobrowAsst '<synthetic>')))
    New-NvJobrowInfoCase 'info: a model 300 KB from the end, the window grows' (& $one @($head, (Get-NvJobrowAsst 'claude-opus-4-1'), (Get-NvJobrowFiller 300000)))
    New-NvJobrowInfoCase 'info: a model named in a tool input is no model' (& $one @($head, '{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","input":{"model":"claude-haiku-4-5"}}]}}'))
    New-NvJobrowInfoCase 'info: the cwd whose slug is the folder, not the first' (& $one @((Get-NvJobrowUser 'a' '2026-10-19T09:00:00.000Z' '' '{D}\\other'), $head)) '{G}' 'file' @('proj', 'other')
    New-NvJobrowInfoCase 'info: no cwd slug matches, the first that exists' (& $one @((Get-NvJobrowUser 'a' '2026-10-19T09:00:00.000Z' '' '{D}\\gone'), (Get-NvJobrowUser 'a' '2026-10-19T09:00:00.000Z' '' '{D}\\other'), $head)) 'elsewhere' 'file' @('proj', 'other')
    New-NvJobrowInfoCase 'info: d: before D:, both there, the first' (& $one @((Get-NvJobrowUser 'a' '2026-10-19T09:00:00.000Z' '' '{d}\\proj'), $head))
    New-NvJobrowInfoCase 'info: D: before d:, both there, the first' (& $one @($head, (Get-NvJobrowUser 'a' '2026-10-19T09:00:00.000Z' '' '{d}\\proj')))
    New-NvJobrowInfoCase 'info: a cwd that is not a folder of the chat, then one that is' (& $one @((Get-NvJobrowUser 'a' '2026-10-19T09:00:00.000Z' '' '{D}\\gone'), $head))
    New-NvJobrowInfoCase 'info: the same cwd twice' (& $one @($head, $head))
    New-NvJobrowInfoCase 'info: a cwd only in the tail of a big file' (& $one @('{"type":"progress"}', (Get-NvJobrowFiller 1100000), $head))
    New-NvJobrowInfoCase 'info: a cwd with an escape' (& $one @((Get-NvJobrowUser 'a' '2026-10-19T09:00:00.000Z' '' '{D}\\proj'))) '{G}' 'file' @('proj')
    New-NvJobrowInfoCase 'info: a cwd of a file is a path that exists' (& $one @((Get-NvJobrowUser 'a' '2026-10-19T09:00:00.000Z' '' '{D}\\claude'))) '{G}' 'file' @()
    New-NvJobrowInfoCase 'info: no cwd folder exists' (& $one @($head)) '{G}' 'file' @()
    New-NvJobrowInfoCase 'info: no cwd in the chat' (& $one @('{"type":"user","message":{"role":"user","content":"a"}}'))
    New-NvJobrowInfoCase 'info: the transcript is gone' (& $one @($head)) '{G}' 'missing'
    New-NvJobrowInfoCase 'info: no path' (& $one @($head)) '{G}' 'none'
    New-NvJobrowInfoCase 'info: an empty transcript' (& $one @()) '{G}' 'file' @()

    # --- Get-ChatqJobInfo of a Codex chat (Get-ChatqCodexMeta, ConvertTo-ChatqCodexSandbox) ---
    $cm = Get-NvJobrowCodexMeta
    $codex = { param($n, $lines, $o = @{}) New-NvJobrowCodexCase $n (& $one @($lines)) @o }
    $step = { param($n, $lines, $o = @{}) New-NvJobrowCodexCase $n (& $one @($lines)) -ViaStep @o }
    $turn = { param($policy, $extra = '') Get-NvJobrowTurn $policy $extra }
    & $codex 'codex: the last turn_context: sandbox, network, model, effort' @($cm, (Get-NvJobrowTurn '{"type":"workspace-write","network_access":true}' ',"model":"gpt-5-codex","effort":"high"'))
    & $codex 'codex: no turn_context is workspace-write, the head''s cwd' @($cm)
    & $codex 'codex: the last of two turn_contexts' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' ',"model":"first"'), (Get-NvJobrowTurn '{"type":"danger-full-access","network_access":true}' ',"model":"second"'))
    & $codex 'codex: sandbox read-only' @($cm, (& $turn '{"type":"read-only"}'))
    & $codex 'codex: sandbox danger-full-access' @($cm, (& $turn '{"type":"danger-full-access"}'))
    & $codex 'codex: sandbox readOnly (the app-server''s)' @($cm, (& $turn '{"type":"readOnly"}'))
    & $codex 'codex: sandbox workspaceWrite' @($cm, (& $turn '{"type":"workspaceWrite"}'))
    & $codex 'codex: sandbox dangerFullAccess' @($cm, (& $turn '{"type":"dangerFullAccess"}'))
    & $codex 'codex: sandbox Read-Only, whatever the case' @($cm, (& $turn '{"type":"Read-Only"}'))
    & $codex 'codex: sandbox READ-ONLY' @($cm, (& $turn '{"type":"READ-ONLY"}'))
    & $codex 'codex: sandbox with white space round it' @($cm, (& $turn '{"type":"  read-only  "}'))
    & $codex 'codex: sandbox managed is workspace-write, the word kept' @($cm, (& $turn '{"type":"managed"}'))
    & $codex 'codex: sandbox externalSandbox is workspace-write, the word kept' @($cm, (& $turn '{"type":"externalSandbox"}'))
    & $codex 'codex: sandbox readonly is no word' @($cm, (& $turn '{"type":"readonly"}'))
    & $codex 'codex: sandbox empty is workspace-write and no unknown word' @($cm, (& $turn '{"type":""}'))
    & $codex 'codex: sandbox only white space' @($cm, (& $turn '{"type":"   "}'))
    & $codex 'codex: a sandbox_policy with no type' @($cm, (& $turn '{"network_access":true}'))
    & $codex 'codex: no sandbox_policy' @($cm, (Get-NvJobrowTurn ''))
    & $codex 'codex: a null sandbox_policy' @($cm, (& $turn 'null'))
    & $codex 'codex: network false' @($cm, (& $turn '{"type":"read-only","network_access":false}'))
    & $codex 'codex: network absent' @($cm, (& $turn '{"type":"read-only"}'))
    & $codex 'codex: network null' @($cm, (& $turn '{"type":"read-only","network_access":null}'))
    & $codex 'codex: network the text false is true' @($cm, (& $turn '{"type":"read-only","network_access":"false"}'))
    & $codex 'codex: network 0 is false' @($cm, (& $turn '{"type":"read-only","network_access":0}'))
    & $codex 'codex: network 1 is true' @($cm, (& $turn '{"type":"read-only","network_access":1}'))
    & $codex 'codex: network an empty text is false' @($cm, (& $turn '{"type":"read-only","network_access":""}'))
    & $codex 'codex: effort from the payload' @($cm, (& $turn '' ',"effort":"medium"'))
    & $codex 'codex: effort from the collaboration mode' @($cm, (& $turn '' ',"collaboration_mode":{"mode":"default","settings":{"model":"m","reasoning_effort":"low"}}'))
    & $codex 'codex: the payload''s effort before the collaboration mode''s' @($cm, (& $turn '' ',"effort":"high","collaboration_mode":{"settings":{"reasoning_effort":"low"}}'))
    & $codex 'codex: an empty effort falls to the collaboration mode''s' @($cm, (& $turn '' ',"effort":"","collaboration_mode":{"settings":{"reasoning_effort":"low"}}'))
    & $codex 'codex: a null effort falls to the collaboration mode''s' @($cm, (& $turn '' ',"effort":null,"collaboration_mode":{"settings":{"reasoning_effort":"xhigh"}}'))
    & $codex 'codex: an effort of 0 falls to the collaboration mode''s' @($cm, (& $turn '' ',"effort":0,"collaboration_mode":{"settings":{"reasoning_effort":"low"}}'))
    & $codex 'codex: a collaboration mode with no settings' @($cm, (& $turn '' ',"collaboration_mode":{"mode":"plan"}'))
    & $codex 'codex: a null collaboration mode' @($cm, (& $turn '' ',"collaboration_mode":null'))
    & $codex 'codex: an empty reasoning effort' @($cm, (& $turn '' ',"collaboration_mode":{"settings":{"reasoning_effort":""}}'))
    & $codex 'codex: no effort at all' @($cm, (& $turn '{"type":"read-only"}' ',"model":"m"'))
    & $codex 'codex: no model' @($cm, (& $turn '{"type":"read-only"}'))
    & $codex 'codex: a null model' @($cm, (& $turn '{"type":"read-only"}' ',"model":null'))
    & $codex 'codex: an empty model' @($cm, (& $turn '{"type":"read-only"}' ',"model":""'))
    & $codex 'codex: the cwd of the turn over the head''s' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' '' '"type":"turn_context"' '"cwd":"{D}\\other",'))
    & $codex 'codex: no cwd in the turn, the head''s' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' '' '"type":"turn_context"' ''))
    & $codex 'codex: an empty cwd in the turn, the head''s' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' '' '"type":"turn_context"' '"cwd":"",'))
    & $codex 'codex: a null cwd in the turn, the head''s' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' '' '"type":"turn_context"' '"cwd":null,'))
    & $codex 'codex: the cwd of the turn, none in the head' @((Get-NvJobrowCodexMeta ''), (& $turn '{"type":"read-only"}'))
    & $codex 'codex: the first cwd of the head' @((Get-NvJobrowCodexMeta), (Get-NvJobrowTurn '{"type":"read-only"}' '' '"type":"turn_context"' '"cwd":"{D}\\other",'))
    & $codex 'codex: a cwd after a colon and a space, as Codex writes it' @((Get-NvJobrowCodexMeta '"cwd": "{D}\\spaced"'))
    & $codex 'codex: an empty cwd, then a real one, in the head' @((Get-NvJobrowCodexMeta '"cwd":""'), (Get-NvJobrowTurn '' '' '"type":"other"' '"cwd":"{D}\\second",'))
    & $codex 'codex: a cwd that need not exist' @((Get-NvJobrowCodexMeta '"cwd":"Z:\\nowhere\\at all"'))
    & $codex 'codex: a cwd with a Korean name' @((Get-NvJobrowCodexMeta ('"cwd":"{D}\\' + $hangul + '"')))
    & $codex 'codex: a cwd with an escape' @((Get-NvJobrowCodexMeta '"cwd":"{D}\\a\"b\u0041"'))
    & $codex 'codex: no cwd anywhere' @((Get-NvJobrowCodexMeta ''), (Get-NvJobrowTurn '{"type":"read-only"}' '' '"type":"turn_context"' ''))
    & $codex 'codex: no cwd, no turn' @((Get-NvJobrowCodexMeta ''))
    & $codex 'codex: an empty rollout' @()
    New-NvJobrowCodexCase 'codex: the rollout is gone' (& $one @($cm)) 'missing'
    New-NvJobrowCodexCase 'codex: no path' (& $one @($cm)) 'none'
    New-NvJobrowCodexCase 'codex: the rollout path is a folder, which reads as nothing' (& $one @($cm)) 'dir'
    # the marker: compact first, else the one with a space after the colon; the
    # first present anywhere in the text wins
    & $codex 'codex: a turn_context with a space after the colon' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' '' '"type": "turn_context"'))
    & $codex 'codex: a pretty-printed turn_context, its members spaced too' @($cm, '{"timestamp": "2026-10-19T09:01:00.000Z", "type": "turn_context", "payload": {"cwd": "{D}\\other", "sandbox_policy": {"type": "danger-full-access", "network_access": true}, "model": "m", "effort": "low"}}')
    & $codex 'codex: a compact turn_context before a spaced one, the compact is used' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' ',"model":"compact"'), (Get-NvJobrowTurn '{"type":"danger-full-access"}' ',"model":"spaced"' '"type": "turn_context"'))
    & $codex 'codex: a spaced turn_context before a compact one' @($cm, (Get-NvJobrowTurn '{"type":"danger-full-access"}' ',"model":"spaced"' '"type": "turn_context"'), (Get-NvJobrowTurn '{"type":"read-only"}' ',"model":"compact"'))
    & $codex 'codex: another record type is no turn_context' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' '' '"type":"event_msg"'))
    & $codex 'codex: a quoted marker is no marker' @($cm, '{"type":"event_msg","payload":{"message":"a \"type\":\"turn_context\" in a text"}}')
    # Get-ChatJsonLines is given no skip words here
    & $codex 'codex: a tool_result in the turn_context line is read all the same' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' ',"model":"tool_result-m"'))
    & $codex 'codex: a system-reminder in the turn_context line is read all the same' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' ',"model":"system-reminder-m"'))
    & $codex 'codex: an isMeta in the turn_context line is read all the same' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' ',"isMeta":true,"model":"m"'))
    & $codex 'codex: a last turn_context line of 200000 units or more is passed over' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' ',"model":"short"'), [ordered]@{ head = '{"type":"turn_context","payload":{"sandbox_policy":{"type":"danger-full-access"},"junk":"'; repeat = 'y'; count = 200000; tail = '"}}' })
    & $codex 'codex: a last turn_context line just under 200000 units is read' @($cm, (Get-NvJobrowTurn '{"type":"read-only"}' ',"model":"short"'), [ordered]@{ head = '{"type":"turn_context","payload":{"sandbox_policy":{"type":"danger-full-access"},"junk":"'; repeat = 'y'; count = 199800; tail = '"}}' })
    & $codex 'codex: a last line that does not parse leaves the fields null' @($cm, (& $turn '{"type":"read-only"}'), '{"type":"turn_context","payload":{"sandbox_policy":')
    & $codex 'codex: a turn_context line with text after its object' @($cm, '{"type":"turn_context","payload":{"sandbox_policy":{"type":"read-only"}}} null')
    & $codex 'codex: a turn_context with no payload' @($cm, '{"type":"turn_context"}')
    & $codex 'codex: a turn_context with a null payload' @($cm, '{"type":"turn_context","payload":null}')
    & $codex 'codex: a turn_context with an empty payload' @($cm, '{"type":"turn_context","payload":{}}')
    & $codex 'codex: a turn_context with an empty text payload' @($cm, '{"type":"turn_context","payload":""}')
    & $codex 'codex: a turn_context with a false payload' @($cm, '{"type":"turn_context","payload":false}')
    & $codex 'codex: a turn_context with an empty list payload' @($cm, '{"type":"turn_context","payload":[]}')
    & $codex 'codex: a Payload with a capital' @($cm, '{"type":"turn_context","Payload":{"Sandbox_Policy":{"Type":"read-only"},"Model":"m"}}')
    # the file read: a whole file to 512 KB, its two ends over it
    $ctxSmall = '{"type":"turn_context","payload":{"cwd":"C:\\x","sandbox_policy":{"type":"read-only"}}}'
    $ctxCut = '{"payload":{"cwd":"C:\\x","sandbox_policy":{"type":"read-only"}},"type":"turn_context"}'
    $whole = 2 * 262144
    & $codex 'codex: a file of exactly 512 KB is read whole' @($ctxSmall, [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = ($whole - 30 - $ctxSmall.Length - 1); tail = '"}' })
    & $codex 'codex: a file of 512 KB and one byte is read by its ends, the turn is in neither' @($ctxSmall, [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = ($whole - 30 - $ctxSmall.Length); tail = '"}' })
    & $codex 'codex: the turn_context in the tail of a big file, the cwd in its head' @($cm, (Get-NvJobrowFiller 600000), (Get-NvJobrowTurn '{"type":"danger-full-access","network_access":true}' ',"model":"tail-model","effort":"high"' '"type":"turn_context"' ''))
    & $codex 'codex: the turn_context in the head of a big file only is not read' @($cm, (& $turn '{"type":"read-only"}' ',"model":"head-model"'), (Get-NvJobrowFiller 600000))
    & $codex 'codex: the turn_context in the middle of a big file is not read' @($cm, (Get-NvJobrowFiller 300000), (& $turn '{"type":"read-only"}'), (Get-NvJobrowFiller 300000))
    & $codex 'codex: a big file with no cwd in its head, the turn''s own' @((Get-NvJobrowCodexMeta ''), (Get-NvJobrowFiller 600000), (& $turn '{"type":"read-only"}'))
    & $codex 'codex: a big file with a cwd only in its tail is none' @((Get-NvJobrowCodexMeta ''), (Get-NvJobrowFiller 600000), (Get-NvJobrowCodexMeta))
    & $codex 'codex: a turn_context cut by the tail''s start is no turn' @($cm, (Get-NvJobrowFiller 400000), $ctxCut, [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = (262144 + 5 - $ctxCut.Length - 1 - 30); tail = '"}' })
    & $codex 'codex: a turn_context whole at the tail''s start is read' @($cm, (Get-NvJobrowFiller 400000), $ctxCut, [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = (262144 - $ctxCut.Length - 1 - 30); tail = '"}' })
    & $codex 'codex: a big file''s last two turns, the last' @($cm, (Get-NvJobrowFiller 600000), (& $turn '{"type":"read-only"}' ',"model":"older"'), (Get-NvJobrowFiller 100), (& $turn '{"type":"workspace-write"}' ',"model":"newer"'))
    New-NvJobrowCodexCase 'codex: CRLF line ends' (& $one @($cm, (& $turn '{"type":"read-only"}' ',"model":"older"'), (& $turn '{"type":"danger-full-access"}' ',"model":"newer"')) ([ordered]@{ eol = "`r`n" }))
    New-NvJobrowCodexCase 'codex: a BOM before the session_meta' (& $one @($cm, (& $turn '{"type":"read-only"}')) ([ordered]@{ bom = $true }))
    New-NvJobrowCodexCase 'codex: a rollout with Korean text in it' (& $one @($cm, ('{"type":"event_msg","payload":{"message":"' + $hangul + $emoji + '"}}'), (& $turn '{"type":"read-only"}' (',"model":"' + $hangul + '"'))))
    # what Rust leaves to the step: PowerShell answers, the console does not
    & $step 'step: a model that is a number' @($cm, (& $turn '{"type":"read-only"}' ',"model":5'))
    & $step 'step: a model that is a date' @($cm, (& $turn '{"type":"read-only"}' ',"model":"2026-10-19T09:00:00Z"'))
    & $step 'step: a model that is a .NET date' @($cm, (& $turn '{"type":"read-only"}' ',"model":"\/Date(1792400000000)\/"'))
    & $step 'step: a model that is a list' @($cm, (& $turn '{"type":"read-only"}' ',"model":["a","b"]'))
    & $step 'step: a sandbox type that is no text' @($cm, (& $turn '{"type":false}'))
    & $step 'step: a sandbox type that is a number' @($cm, (& $turn '{"type":3}'))
    & $step 'step: a sandbox word that is not ASCII' @($cm, (& $turn ('{"type":"workspace-wr' + [char]0x130 + 'te"}')))
    & $step 'step: a sandbox_policy that is a text' @($cm, (& $turn '"read-only"'))
    & $step 'step: a sandbox_policy that is a list' @($cm, (& $turn '[{"type":"read-only"}]'))
    & $step 'step: an effort that is a number' @($cm, (& $turn '' ',"effort":5'))
    & $step 'step: an effort that is true' @($cm, (& $turn '' ',"effort":true'))
    & $step 'step: a collaboration mode that is a text' @($cm, (& $turn '' ',"collaboration_mode":"plan"'))
    & $step 'step: settings that are a list' @($cm, (& $turn '' ',"collaboration_mode":{"settings":[1]}'))
    & $step 'step: a cwd that is a number' @((Get-NvJobrowCodexMeta ''), (Get-NvJobrowTurn '{"type":"read-only"}' '' '"type":"turn_context"' '"cwd":7,'))
    & $step 'step: a payload that is a text' @($cm, '{"type":"turn_context","payload":"x"}')
    & $step 'step: a payload that is a list' @($cm, '{"type":"turn_context","payload":[{"model":"m"}]}')
    & $step 'step: a turn_context that is a list' @($cm, '[{"type":"turn_context","payload":{"model":"m"}}]')
    New-NvJobrowCodexCase 'step: a turn_context that begins with a BOM' (& $one @((& $turn '{"type":"read-only"}' ',"model":"m"')) ([ordered]@{ bom = $true })) -ViaStep

    # --- Get-ChatqRestartPrompt ---------------------------------------------------
    $wf = New-NvJobrowTask 'workflow' 'wf-1' 'Run the sweep'
    $ag = New-NvJobrowTask 'agent' 'ag-1' 'Review the diff'
    $sh = New-NvJobrowTask 'shell' 'sh-1' 'npm test'
    New-NvJobrowRestartCase 'restart: a window that restarted' $false '' @()
    New-NvJobrowRestartCase 'restart: mid-turn' $true '' @()
    New-NvJobrowRestartCase 'restart: out of memory' $false 'oom' @()
    New-NvJobrowRestartCase 'restart: out of memory mid-turn' $true 'oom' @()
    New-NvJobrowRestartCase 'restart: a crash' $false 'crash' @()
    New-NvJobrowRestartCase 'restart: a crash mid-turn' $true 'crash' @()
    New-NvJobrowRestartCase 'restart: the cause in another case' $false 'OOM' @()
    New-NvJobrowRestartCase 'restart: a cause it does not know' $true 'reboot' @()
    New-NvJobrowRestartCase 'restart: one workflow' $false 'crash' @($wf)
    New-NvJobrowRestartCase 'restart: one agent mid-turn' $true '' @($ag)
    New-NvJobrowRestartCase 'restart: two tasks join with and' $false 'oom' @($wf, $ag)
    New-NvJobrowRestartCase 'restart: three tasks join with commas and and' $false '' @($wf, $ag, $sh)
    New-NvJobrowRestartCase 'restart: four tasks' $true 'crash' @($wf, $ag, $sh, (New-NvJobrowTask 'workflow' 'wf-2' 'Second'))
    New-NvJobrowRestartCase 'restart: a shell is a command' $false '' @($sh)
    New-NvJobrowRestartCase 'restart: a kind it does not know is a task' $false '' @((New-NvJobrowTask 'thing' 't' 'x'))
    New-NvJobrowRestartCase 'restart: a kind in another case keeps its case' $false '' @((New-NvJobrowTask 'Workflow' 't' 'x'), (New-NvJobrowTask 'AGENT' 't2' 'y'))
    New-NvJobrowRestartCase 'restart: no note says the id' $false '' @((New-NvJobrowTask 'workflow' 'wf-9' ''))
    New-NvJobrowRestartCase 'restart: a note of white space says the id' $false '' @((New-NvJobrowTask 'agent' 'ag-9' "   `t "))
    New-NvJobrowRestartCase 'restart: a note with runs of white space' $false '' @((New-NvJobrowTask 'agent' 'a' "  one`n`n two`t three  "))
    New-NvJobrowRestartCase 'restart: a note of 80 characters is kept' $false '' @((New-NvJobrowTask 'agent' 'a' ('n' * 80)))
    New-NvJobrowRestartCase 'restart: a note of 81 is cut to 79 and dots' $false '' @((New-NvJobrowTask 'agent' 'a' ('n' * 81)))
    New-NvJobrowRestartCase 'restart: a note much longer' $false '' @((New-NvJobrowTask 'workflow' 'a' ('long note ' * 30)))
    New-NvJobrowRestartCase 'restart: the cut is trimmed at its end' $false '' @((New-NvJobrowTask 'agent' 'a' (('n' * 78) + ' ' + ('m' * 10))))
    New-NvJobrowRestartCase 'restart: Korean counts per unit' $false '' @((New-NvJobrowTask 'agent' 'a' ($hangul * 45)))
    New-NvJobrowRestartCase 'restart: an emoji counts two units' $false '' @((New-NvJobrowTask 'agent' 'a' (('x' * 79) + $emoji)))
    New-NvJobrowRestartCase 'restart: an emoji kept whole before the cut' $false '' @((New-NvJobrowTask 'agent' 'a' (('x' * 77) + $emoji + 'yy')))
    New-NvJobrowRestartCase 'restart: quotes in a note stay' $false '' @((New-NvJobrowTask 'agent' 'a' 'say "hi"'))

    # --- Invoke-ChatqContinueChats ------------------------------------------------
    $id4 = Get-NvJobrowId 4
    $tr1 = & $one @($head, (Get-NvJobrowAsst))
    $tr2 = New-NvJobrowFile $id2 @((Get-NvJobrowUser 'Review the diff'), (Get-NvJobrowAsst))
    $tr4 = New-NvJobrowFile $id4 @((Get-NvJobrowUser 'Rebuild the cache'), (Get-NvJobrowAsst))
    $item = { param($id, $title = 'Fix the build') New-NvJobrowItem $id $title }
    $restart = { param($id, $uuid = '', $tasks = @(), $mid = $false, $cause = '', $title = 'Fix the build', $why = 'restart') New-NvJobrowItem $id $title '' '{D}\proj' $why $uuid $mid $cause $tasks }
    $uuid = '11111111-2222-4333-8444-555555555555'
    $ixOne = & $csvRows @($r1)

    New-NvJobrowContinueCase 'continue: a chat of the index' @((& $item $id1)) @($tr1) $ixOne
    New-NvJobrowContinueCase 'continue: a chat the index does not hold, by its path' @((New-NvJobrowItem $id1 'Fix the build' $path1)) @($tr1)
    New-NvJobrowContinueCase 'continue: a chat the index does not hold, by its cwd' @((New-NvJobrowItem $id1 'Fix the build' '' '{D}\proj')) @($tr1)
    New-NvJobrowContinueCase 'continue: no CLAUDE_CONFIG_DIR is no home' @((& $item $id1)) @($tr1) $ixOne -Config $false
    New-NvJobrowContinueCase 'continue: the mode and model the chat last ran with' @((& $item $id1)) @((& $one @((& $mode 'plan'), (Get-NvJobrowAsst 'claude-sonnet-4-5')))) $ixOne
    New-NvJobrowContinueCase 'continue: a chat of no mode runs in default' @((& $item $id1)) @((& $one @($head))) $ixOne
    New-NvJobrowContinueCase 'continue: two chats, numbered in turn' @((New-NvJobrowItem $id1 'Fix the build' '' '{D}\proj'), (New-NvJobrowItem $id2 'Review the diff' '' '{D}\proj')) @($tr1, $tr2)
    New-NvJobrowContinueCase 'continue: the title is the chat''s, not the item''s' @((& $item $id1 'Another name')) @($tr1) $ixOne
    New-NvJobrowContinueCase 'continue: a Korean title' @((New-NvJobrowItem $id1 $hangul '' '{D}\proj')) @((& $one @((Get-NvJobrowUser ($hangul * 3)))))
    New-NvJobrowContinueCase 'continue: a phone chat keeps the title it runs under' @((New-NvJobrowItem $id1 'Fix the build' '' '{D}\proj')) @($tr1) -Held ('{"' + $id1 + '":{"title":"phone chat 14:02","at":"2026-10-19T08:00:00.000Z"}}')
    New-NvJobrowContinueCase 'continue: a limit''s cut-off is a continue, whatever its uuid' @((& $restart $id1 $uuid @() $false '' 'Fix the build' '5-hour limit')) @($tr1)
    New-NvJobrowContinueCase 'continue: an overloaded chat is a continue' @((& $restart $id1 '' @() $false '' 'Fix the build' 'overloaded')) @($tr1)

    # a chat that has a job already
    $held = { param($state, $session = $id1) @((New-NvJobrowQueued 'j-held' $state $session 3)) }
    New-NvJobrowContinueCase 'had: a job queued' @((& $item $id1)) @($tr1) $ixOne (& $held 'queued')
    New-NvJobrowContinueCase 'had: a job running' @((& $item $id1)) @($tr1) $ixOne (& $held 'running')
    New-NvJobrowContinueCase 'had: a job needing input is no hold' @((& $item $id1)) @($tr1) $ixOne (& $held 'needs-input')
    New-NvJobrowContinueCase 'had: a job done is no hold' @((& $item $id1)) @($tr1) $ixOne (& $held 'done')
    New-NvJobrowContinueCase 'had: a job failed is no hold' @((& $item $id1)) @($tr1) $ixOne (& $held 'failed')
    New-NvJobrowContinueCase 'had: the state in another case' @((& $item $id1)) @($tr1) $ixOne (& $held 'Queued')
    New-NvJobrowContinueCase 'had: the session in another case' @((& $item $id1)) @($tr1) $ixOne (& $held 'queued' $id1.ToUpperInvariant())
    New-NvJobrowContinueCase 'had: a job of another chat is no hold' @((& $item $id1)) @($tr1) $ixOne (& $held 'queued' $id2)
    New-NvJobrowContinueCase 'had: a job of no chat is no hold' @((& $item $id1)) @($tr1) $ixOne (& $held 'queued' '')
    New-NvJobrowContinueCase 'had: the same chat twice is had the second time' @((& $item $id1), (& $item $id1)) @($tr1) $ixOne
    New-NvJobrowContinueCase 'had: named by the id the item gave, in its case' @((& $item $id1.ToUpperInvariant())) @($tr1) $ixOne (& $held 'queued')
    New-NvJobrowContinueCase 'had: a chat that is not there is had before it is looked for' @((& $item $id1)) $null '' (& $held 'queued')
    New-NvJobrowContinueCase 'had: a restart too' @((& $restart $id1 $uuid @($wf))) @($tr1) $ixOne (& $held 'queued')

    # a chat that is not found, or that no job can be made of
    New-NvJobrowContinueCase 'not found: no such chat' @((& $item $id1)) $null
    New-NvJobrowContinueCase 'not found: the others are still continued' @((& $item $id3 'Gone'), (New-NvJobrowItem $id1 'Fix the build' '' '{D}\proj')) @($tr1)
    New-NvJobrowContinueCase 'not found: an empty id' @((New-NvJobrowItem '' 'No id' '' '{D}\proj')) @($tr1)
    New-NvJobrowContinueCase 'not found: a hidden chat' @((& $item $id3 'Hidden one')) @((New-NvJobrowFile $id3 @($head))) (& $csvRows @($r3))
    New-NvJobrowContinueCase 'not found: a sidechain' @((New-NvJobrowItem $id1 'Fix the build' '' '{D}\proj')) @((& $one @((Get-NvJobrowUser 'Fix the build' '2026-10-19T09:00:00.000Z' ',"isSidechain":true'))))
    New-NvJobrowContinueCase 'not found: a title with a colon' @((& $item $id1 'a: b')) $null
    New-NvJobrowContinueCase 'refused: the transcript of an index row is gone' @((& $item $id1)) $null $ixOne
    New-NvJobrowContinueCase 'refused: no folder the chat ran in exists' @((New-NvJobrowItem $id1 'Fix the build' '' '{D}\proj')) @($tr1) -MkDirs @()
    New-NvJobrowContinueCase 'refused: the first of two, the second is queued' @((New-NvJobrowItem $id1 'Fix the build' '' '{D}\proj'), (New-NvJobrowItem $id2 'Review the diff' '' '{D}\proj')) @((& $one @((Get-NvJobrowUser 'a' '2026-10-19T09:00:00.000Z' '' '{D}\\gone'))), $tr2)

    # a chat a window's restart cut off
    New-NvJobrowContinueCase 'restart: a prompt with its message uuid' @((& $restart $id1 $uuid)) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: mid-turn, out of memory, a workflow' @((& $restart $id1 $uuid @($wf) $true 'oom')) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: a crash and two tasks' @((& $restart $id1 $uuid @($wf, $ag) $false 'crash')) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: no uuid' @((& $restart $id1 '' @($ag))) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: h<pid> stands for no uuid' @((& $restart $id1 'h4242')) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: H<pid> too' @((& $restart $id1 'H4242')) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: h<pid> and a line end too' @((& $restart $id1 ("h4242`n"))) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: an h alone is a uuid' @((& $restart $id1 'h')) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: h<pid>x is a uuid' @((& $restart $id1 'h4242x')) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: Why in another case' @((& $restart $id1 $uuid @() $false '' 'Fix the build' 'Restart')) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: a note''s link is broken' @((& $restart $id1 $uuid @((New-NvJobrowTask 'agent' 'a' 'see [the doc](http://x/y)')))) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: a chat the index does not hold' @((& $restart $id1 $uuid @($wf))) @($tr1)
    New-NvJobrowContinueCase 'restart: a note of Korean' @((& $restart $id1 $uuid @((New-NvJobrowTask 'agent' 'a' $hangul)))) @($tr1) $ixOne
    New-NvJobrowContinueCase 'restart: not found' @((& $restart $id1 $uuid @($wf))) $null

    # all of it in one call
    New-NvJobrowContinueCase 'a call of a continue, one had, one not found and a restart' @(
        (New-NvJobrowItem $id1 'Fix the build' '' '{D}\proj'),
        (New-NvJobrowItem $id2 'Review the diff' '' '{D}\proj'),
        (New-NvJobrowItem $id3 'Gone' '' '{D}\proj'),
        (& $restart $id4 $uuid @($wf) $true 'crash' 'Rebuild the cache')) @($tr1, $tr2, $tr4) $null (@(New-NvJobrowQueued 'j-held' 'running' $id2 6))

    # --- Request-ChatqWatcher ---------------------------------------------------------
    New-NvJobrowRequestCase 'request: none holds the lock, a poke starts a watcher' $false 'poke'
    New-NvJobrowRequestCase 'request: none holds the lock, a now starts a watcher' $false 'now'
    New-NvJobrowRequestCase 'request: one holds the lock, a poke starts none' $true 'poke'
    New-NvJobrowRequestCase 'request: one holds the lock, a now starts none' $true 'now'
    New-NvJobrowRequestCase 'request: a start that fails' $false 'poke' 'false'
    New-NvJobrowRequestCase 'request: the wake over an older, longer one' $false 'poke' 'ok' 'a wake written before it'
    New-NvJobrowRequestCase 'request: the wake over an older one, a watcher up' $true 'now' 'ok' 'poke'
} -Expect {
    param($In, $Name)
    $kind = [string]$In.kind
    if ($kind -eq 'restart') {
        $r = $In.row
        $row = [pscustomobject]@{
            Mid = [bool]$r.mid; Cause = [string]$r.cause
            Tasks = @(foreach ($t in @($r.tasks)) { [pscustomobject]@{ Kind = [string]$t.kind; Id = [string]$t.id; Note = [string]$t.note } })
        }
        return [ordered]@{ prompt = (Get-ChatqRestartPrompt $row) }
    }
    $data = Enter-NvData $Name
    $chatHome = Join-Path $data 'claude'
    $projects = Join-Path $chatHome 'projects'
    $wasHome = $script:ChatClaudeHome
    Use-NvCulture 'en-US' {
        Use-NvTimeZone ([string]$In.zone.id) {
            $null = New-Item -ItemType Directory -Path $projects -Force
            if (Get-NvHas $In 'mkdirs') { foreach ($d in @($In.mkdirs)) { $null = New-Item -ItemType Directory -Path (Join-Path $data (Expand-NvJobrowText ([string]$d) $data)) -Force } }
            if (Get-NvHas $In 'index') {
                $bytes = $script:NvUtf8.GetBytes((Expand-NvJobrowText ([string]$In.index.text) $data))
                if ((Get-NvHas $In.index 'bom') -and $In.index.bom) { $bytes = [byte[]](@(0xEF, 0xBB, 0xBF) + $bytes) }
                [IO.File]::WriteAllBytes($script:ChatIndexPath, $bytes)
            }
            $script:ChatIndexStamp = $null
            $script:ChatIndexCache = $null
            $script:ChatClaudeHome = $chatHome
            try {
                if ($kind -eq 'index') {
                    $rows = @(Get-ChatIndex)
                    return [ordered]@{ rows = @($rows | ForEach-Object {
                                [ordered]@{
                                    provider = [string]$_.Provider; path = (Convert-NvJobrowBack $_.Path $data); size = [int64]$_.Size; mtime = [int64]$_.Mtime
                                    id = [string]$_.Id; title = [string]$_.Title; titled = [string]$_.Titled; group = (Convert-NvJobrowBack ([string]$_.Group) $data)
                                    cwd = $(if ($null -eq $_.Cwd) { $null } else { Convert-NvJobrowBack $_.Cwd $data }); noCwd = [bool]$_.NoCwd; hidden = [bool]$_.Hidden
                                    when = [string]$_.When; first = [string[]]@($_.First); last = [string[]]@($_.Last)
                                }
                            }) }
                }
                if (Get-NvHas $In 'files') { Write-NvJobrowFiles $projects $In.files $data }
                if ($kind -in 'continue', 'request') { return (Invoke-NvJobrowWatched $In $data) }
                if ($kind -eq 'row') {
                    $c = $In.call
                    $r = Get-ChatqRowById (Expand-NvJobrowText ([string]$c.id) $data) ([string]$c.provider) (Expand-NvJobrowText ([string]$c.path) $data) (Expand-NvJobrowText ([string]$c.cwd) $data)
                    if ($null -eq $r) { return [ordered]@{ row = $null } }
                    return [ordered]@{ row = [ordered]@{
                            provider = [string]$r.Provider; id = [string]$r.Id; title = [string]$r.Title; titled = [string]$r.Titled
                            group = (Convert-NvJobrowBack $r.Group $data); path = (Convert-NvJobrowBack $r.Path $data); whenMs = (Get-NvJobrowMs $r.When)
                        }
                    }
                }
                if ($kind -eq 'codexinfo') {
                    $f = $In.file
                    Write-NvJobrowFiles $projects @($f) $data
                    $path = switch ([string]$In.rowPath) {
                        'file' { Get-NvJobrowFilePath $projects $f $data }
                        'missing' { Join-Path $data 'gone.jsonl' }
                        'dir' { $data }
                        default { '' }
                    }
                    $row = [pscustomobject]@{ Provider = 'codex'; Path = $path; Group = '' }
                    $i = Get-ChatqJobInfo $row
                    if ($i.Error) { return [ordered]@{ error = [string]$i.Error } }
                    return [ordered]@{
                        error = $null; cwd = (Convert-NvJobrowBack $i.Cwd $data); mode = [string]$i.Mode; sandbox = [string]$i.Sandbox
                        sandboxUnknown = (Get-NvJobrowText $i.SandboxUnknown); network = [bool]$i.Network
                        model = (Get-NvJobrowText $i.Model); effort = (Get-NvJobrowText $i.Effort)
                    }
                }
                # info
                $f = $In.file
                Write-NvJobrowFiles $projects @($f) $data
                $path = switch ([string]$In.rowPath) {
                    'file' { Get-NvJobrowFilePath $projects $f $data }
                    'missing' { Join-Path $data 'gone.jsonl' }
                    default { '' }
                }
                $row = [pscustomobject]@{ Provider = 'claude'; Path = $path; Group = (Expand-NvJobrowText ([string]$In.group) $data) }
                $i = Get-ChatqJobInfo $row
                if ($i.Error) { return [ordered]@{ error = [string]$i.Error } }
                return [ordered]@{ error = $null; cwd = (Convert-NvJobrowBack $i.Cwd $data); mode = [string]$i.Mode; model = $(if ($null -eq $i.Model) { $null } else { [string]$i.Model }) }
            }
            finally { $script:ChatClaudeHome = $wasHome }
        }
    }
}
