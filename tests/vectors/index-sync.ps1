# tests/vectors/index-sync.ps1: native/vectors/index-sync.json, what
# Sync-ChatIndexPs leaves in data/chat-index.csv for the claude, codex,
# copilotcli and gemini providers (native/overlay/collect/src/index/; the
# Slint console's sync asks for the first two):
# Discover, reuse by Size and Mtime, Describe, the other providers' rows left
# where they lie, Clear-ChatTombstones and Save-ChatIndex's bytes. Two kinds:
#
# - sync: input.steps, run in turn over one data/ and Claude, Codex, Gemini
#   and Copilot CLI homes of the case's own, Sync-ChatIndexPs after each, by
#   default -Provider claude, codex.
#   A step is {files, remove, dirs, names, index, tomb, providers, force}:
#   providers (the names in the order to sync them; claude and codex where
#   absent) and force are Sync-ChatIndex's -Provider and -Force, and the
#   rest, in the order it is applied:
#   remove (keys of files to delete), dirs (folders to make under data/, with /
#   between them: claude and codex homes are always there, gemini and copilot
#   only once a file or a dir makes them), files (transcripts to write), names
#   ({text, bom}: the Codex home's session_index.jsonl), index ({text, bom}:
#   data/chat-index.csv, as a seed), tomb (data/rewritten.txt, written as
#   ASCII). A case is a Describe case when it has one step and one file.
#   The clock is input.now and the zone input.zone, as in overlay-jobrow.
#   The answer is {passes}, one per step: {fresh, wrote, took, rows, csv,
#   tomb, alive}. fresh is the rows Describe made this time, wrote whether
#   Save-ChatIndex was called, took the tombstoned files deleted, rows what
#   Get-ChatIndex reads from the file afterwards, csv that file's text (the
#   byte-order mark is U+FEFF; null where there is no file), tomb the text of
#   data/rewritten.txt (null where there is none) and alive the keys of the
#   files still on disk, ordinally sorted. csv is the contract: the Rust
#   writer's bytes must be these, so PowerShell's Get-ChatIndex reads what
#   Rust wrote (rows is what it read of those bytes), and Rust's read_index
#   must read the rows from them in turn - what PowerShell wrote.
#   Under pwsh 7 Export-Csv -Encoding UTF8 writes no mark: the Core answer is
#   the Desktop one without it, and the Rust runner compares what it writes
#   with the mark left off.
# - read: Get-ChatIndex over input.index ({text, bom}), as the Rust writer
#   shapes it - {rows}.
#
# A file is {k, p, dir, name, mtime, lines, [ext, eol, bom, enc, sidecar]}: k
# its key, p claude, codex, gemini or copilot, dir the folder under projects
# (claude), sessions (codex) or the home itself (gemini: .gemini; copilot:
# .copilot), with / between folders, name its base name, ext '.jsonl'
# unless given, lines joined by eol (LF unless given) with a final one, after
# a UTF-8 mark when bom, or as UTF-16 (enc: utf16le, with its mark), mtime a
# UTC stamp, sidecar the text of <name>/custom-title.json beside it. A line is
# a string or a recipe {head, repeat, count, tail}.
#
# Paths are made in a data/ of the case's own: {D} stands for it, with its
# backslashes doubled in a line of a transcript, as the JSON holds them. In
# an index seed or a tomb {size:k} and {ticks:k} are the length and the write
# time in ticks of the file k, which Rust reads from the file written again.
#
# The tombstone cases keep to ASCII: Windows PowerShell 5.1's Set-Content
# writes the file in the ANSI code page, and the Rust writer keeps the bytes
# it read (native/overlay/collect/src/index/tomb.rs). No case has an existing
# file under a root other than claude's, codex's, gemini's and copilotcli's:
# Rust keeps its line, where PowerShell drops it or (VS Code Copilot's) looks
# into the file. The two writers differ in two more ways no case shows: Rust keeps the tomb
# file's byte-order mark, and tries a save 5 times over 1 s where
# Save-ChatIndex tries 5 times over 0.4 s. The same on both sides, and lossy:
# an index holding a Size that is no number reads as none, so the next save
# drops the other providers' rows.

function Get-NvIdxZone { [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 } }
function Get-NvIdxId([int]$N) { '0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a{0:x4}' -f $N }
function Get-NvIdxChars([int[]]$Codes) { return (-join @(foreach ($c in $Codes) { [char]$c })) }

# --- transcript lines ---------------------------------------------------------
function Get-NvIdxUser([string]$Text, [string]$At = '2026-11-01T01:00:00.000Z', [string]$Extra = '') {
    # a typed prompt; Extra is raw JSON members, with a comma in front
    '{"type":"user","timestamp":"' + $At + '"' + $Extra + ',"message":{"role":"user","content":"' + $Text + '"}}'
}
function Get-NvIdxAsst([string]$At = '2026-11-01T01:00:05.000Z') {
    '{"type":"assistant","timestamp":"' + $At + '","message":{"role":"assistant","content":[{"type":"text","text":"ok"}]}}'
}
function Get-NvIdxAi([string]$Title) { '{"type":"ai-title","aiTitle":"' + $Title + '"}' }
function Get-NvIdxRename([string]$Title) { '{"type":"custom-title","customTitle":"' + $Title + '"}' }
function Get-NvIdxFiller([int]$N) { [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = $N; tail = '"}' } }
function Get-NvIdxMeta([string]$Cwd = 'D:\\work\\app', [string]$At = '2026-11-01T00:59:00.000Z') {
    # a rollout's first line; Cwd is JSON text, '' for none
    '{"timestamp":"' + $At + '","type":"session_meta","payload":{"id":"x"' + $(if ($Cwd) { ',"cwd":"' + $Cwd + '"' }) + '}}'
}
function Get-NvIdxTurn([string]$Text, [string]$At = '2026-11-01T01:00:00.000Z', [string]$Role = 'user') {
    '{"timestamp":"' + $At + '","type":"response_item","payload":{"type":"message","role":"' + $Role + '","content":[{"type":"input_text","text":"' + $Text + '"}]}}'
}

# --- the case's pieces --------------------------------------------------------
function New-NvIdxFile([string]$K, [string]$P, [string]$Dir, [string]$Name, $Lines, [string]$Mtime = '2026-11-02T00:00:00Z', $O = @{}) {
    $f = [ordered]@{ k = $K; p = $P; dir = $Dir; name = $Name; mtime = $Mtime; lines = @($Lines) }
    # sorted: a hashtable's key order differs between 5.1 and pwsh 7, and the
    # file must come out the same under both
    foreach ($key in @($O.Keys | Sort-Object)) { $f[$key] = $O[$key] }
    return $f
}

# --- Gemini CLI's and Copilot CLI's files --------------------------------------
function Get-NvIdxGemMeta([int]$N) { '{"sessionId":"' + (Get-NvIdxId $N) + '","startTime":"2026-11-01T00:59:00.000Z","kind":"main"}' }
function Get-NvIdxGemUser([string]$Text) { '{"id":"m","timestamp":"2026-11-01T01:00:00.000Z","type":"user","content":[{"text":"' + $Text + '"}]}' }
function Get-NvIdxGemSet([string]$Summary) { '{"$set":{"summary":"' + $Summary + '"}}' }
function Get-NvIdxSay([string]$Text) { '{"type":"user.message","data":{"content":"' + $Text + '"},"timestamp":"2026-11-01T01:00:00.000Z"}' }

function New-NvIdxGem([string]$K, [string]$Slug, [int]$N, $Lines, [string]$Mtime = '2026-11-02T00:00:00Z') {
    New-NvIdxFile $K 'gemini' "tmp/$Slug/chats" ('session-2026-11-01T01-00-0a1b2c{0:x2}' -f $N) (@((Get-NvIdxGemMeta $N)) + @($Lines)) $Mtime
}

function New-NvIdxProjects([string]$Json, [string]$Mtime = '2026-11-01T00:00:00Z') {
    New-NvIdxFile 'pj' 'gemini' '' 'projects' @($Json) $Mtime @{ ext = '.json' }
}

function New-NvIdxCop([string]$K, [int]$N, [string]$Say, [string]$Mtime = '2026-11-02T00:00:00Z') {
    New-NvIdxFile $K 'copilot' ('session-state/' + (Get-NvIdxId $N)) 'events' @((Get-NvIdxSay $Say)) $Mtime
}

function New-NvIdxYaml([string]$K, [int]$N, $Lines, [string]$Mtime = '2026-11-02T00:00:00Z') {
    New-NvIdxFile $K 'copilot' ('session-state/' + (Get-NvIdxId $N)) 'workspace' $Lines $Mtime @{ ext = '.yaml' }
}

function New-NvIdxStep($Files, $O = @{}) {
    $s = [ordered]@{}
    foreach ($key in 'remove', 'dirs', 'files', 'names', 'index', 'tomb', 'providers', 'force') {
        if ($key -eq 'files' -and $Files) { $s['files'] = @($Files) }
        elseif ($key -ne 'files' -and $O.Contains($key)) { $s[$key] = $O[$key] }
    }
    return $s
}

function New-NvIdxCase([string]$Name, $Steps, [string]$Now = '2026-12-01T03:00:00Z') {
    [ordered]@{ name = $Name; input = [ordered]@{ kind = 'sync'; zone = (Get-NvIdxZone); now = $Now; steps = @($Steps) } }
}

function New-NvIdxOne([string]$Name, $File, $O = @{}) {
    # one file, one pass
    New-NvIdxCase $Name @((New-NvIdxStep @($File) $O))
}

function New-NvIdxClaude([string]$Name, $Lines, [string]$Mtime = '2026-11-02T00:00:00Z', $O = @{}, [string]$Dir = 'proj-a', [int]$N = 1) {
    New-NvIdxOne $Name (New-NvIdxFile 'c' 'claude' $Dir (Get-NvIdxId $N) $Lines $Mtime $O)
}

function New-NvIdxCodex([string]$Name, $Lines, [string]$Mtime = '2026-11-02T00:00:00Z', $O = @{}, $Step = @{}) {
    New-NvIdxOne $Name (New-NvIdxFile 'x' 'codex' '2026/11/01' ('rollout-2026-11-01T00-59-00-' + (Get-NvIdxId 9)) $Lines $Mtime $O) $Step
}

function New-NvIdxRow([string]$Provider, [string]$Path, $Over) {
    $r = [ordered]@{
        Provider = $Provider; Path = $Path; Size = '1'; Mtime = '1'; Id = 'row-id'
        Title = 'A row'; Titled = 'first message'; Group = 'g'; Hidden = 'False'; When = '2026-10-01T09:00:00.0000000+09:00'
        First = ''; Last = ''; Cwd = ''; NoCwd = 'False'
    }
    if ($Over) { foreach ($k in @($Over.Keys)) { $r[$k] = $Over[$k] } }
    return $r
}

function Get-NvIdxCsv($Rows, [string[]]$Skip = @(), [string]$Eol = "`r`n") {
    # as Export-Csv writes it: every field quoted, a quote doubled
    $q = { param($v) '"' + ([string]$v).Replace('"', '""') + '"' }
    $keys = @(@($Rows)[0].Keys | Where-Object { $Skip -notcontains $_ })
    $lines = @(, (($keys | ForEach-Object { & $q $_ }) -join ','))
    foreach ($r in @($Rows)) { $lines += (($keys | ForEach-Object { & $q $r[$_] }) -join ',') }
    return (($lines -join $Eol) + $Eol)
}

function New-NvIdxIndex($Rows, [switch]$NoBom, [string[]]$Skip = @()) {
    $ix = [ordered]@{ text = (Get-NvIdxCsv $Rows $Skip) }
    if (-not $NoBom) { $ix['bom'] = $true }
    return $ix
}

function Get-NvIdxTomb([string[]]$Lines, [string]$Eol = "`r`n") { return (($Lines -join $Eol) + $Eol) }

# --- expansion and answers ----------------------------------------------------
function Get-NvIdxUp([string]$Data) { return $Data.Substring(0, 1).ToUpperInvariant() + $Data.Substring(1) }

function Expand-NvIdxText([string]$S, [string]$Data, [switch]$Json) {
    $d = Get-NvIdxUp $Data
    if ($Json) { $d = $d.Replace('\', '\\') }
    $t = $S.Replace('{D}', $d)
    $ev = [System.Text.RegularExpressions.MatchEvaluator] {
        param($m)
        $f = Get-Item -LiteralPath $script:NvIdxFiles[$m.Groups[2].Value]
        if ($m.Groups[1].Value -eq 'size') { return [string]$f.Length }
        return [string]$f.LastWriteTimeUtc.Ticks
    }
    return [regex]::Replace($t, '\{(size|ticks):([A-Za-z0-9_-]+)\}', $ev)
}

function Convert-NvIdxBack($S, [string]$Data) {
    # an answer's paths with the case's folder put back as {D}, whatever the
    # case of its drive letter
    if ($null -eq $S) { return $null }
    $up = Get-NvIdxUp $Data
    $low = $Data.Substring(0, 1).ToLowerInvariant() + $Data.Substring(1)
    return ([string]$S).Replace($up, '{D}').Replace($low, '{D}')
}

function Get-NvIdxLine($L, [string]$Data) {
    if ($L -is [string]) { return (Expand-NvIdxText $L $Data -Json) }
    return ([string]$L.head) + ([string]$L.repeat * [int]$L.count) + ([string]$L.tail)
}

function Get-NvIdxFilePath([string]$Data, $F) {
    $dir = switch ([string]$F.p) {
        'claude' { Join-Path (Join-Path $Data 'claude') 'projects' }
        'codex' { Join-Path (Join-Path $Data 'codex') 'sessions' }
        # gemini and copilot: under the home itself
        default { Join-Path $Data ([string]$F.p) }
    }
    if ([string]$F.dir) { foreach ($seg in ([string]$F.dir -split '/')) { $dir = Join-Path $dir $seg } }
    $ext = if (Get-NvHas $F 'ext') { [string]$F.ext } else { '.jsonl' }
    return (Join-Path $dir (([string]$F.name) + $ext))
}

function Write-NvIdxFile([string]$Data, $F) {
    $p = Get-NvIdxFilePath $Data $F
    $dir = Split-Path $p -Parent
    $null = New-Item -ItemType Directory -Path $dir -Force
    $eol = if (Get-NvHas $F 'eol') { [string]$F.eol } else { "`n" }
    $text = (@(@($F.lines) | ForEach-Object { Get-NvIdxLine $_ $Data }) -join $eol) + $eol
    if ((Get-NvHas $F 'enc') -and [string]$F.enc -eq 'utf16le') {
        $bytes = [byte[]](@(0xFF, 0xFE) + [System.Text.Encoding]::Unicode.GetBytes($text))
    }
    else {
        $bytes = $script:NvUtf8.GetBytes($text)
        if ((Get-NvHas $F 'bom') -and $F.bom) { $bytes = [byte[]](@(0xEF, 0xBB, 0xBF) + $bytes) }
    }
    [IO.File]::WriteAllBytes($p, $bytes)
    [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$F.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
    if (Get-NvHas $F 'sidecar') {
        $sd = Join-Path $dir ([string]$F.name)
        $null = New-Item -ItemType Directory -Path $sd -Force
        [IO.File]::WriteAllBytes((Join-Path $sd 'custom-title.json'), $script:NvUtf8.GetBytes([string]$F.sidecar))
    }
    $script:NvIdxFiles[[string]$F.k] = $p
}

function Write-NvIdxText([string]$Path, $Spec, [string]$Data) {
    # {text, bom}, with {D}, {size:k} and {ticks:k} put in
    $bytes = $script:NvUtf8.GetBytes((Expand-NvIdxText ([string]$Spec.text) $Data))
    if ((Get-NvHas $Spec 'bom') -and $Spec.bom) { $bytes = [byte[]](@(0xEF, 0xBB, 0xBF) + $bytes) }
    [IO.File]::WriteAllBytes($Path, $bytes)
}

function ConvertTo-NvIdxRows($Rows, [string]$Data) {
    return , @(foreach ($r in @($Rows)) {
            [ordered]@{
                provider = [string]$r.Provider; path = (Convert-NvIdxBack $r.Path $Data); size = [int64]$r.Size; mtime = [int64]$r.Mtime
                id = [string]$r.Id; title = [string]$r.Title; titled = [string]$r.Titled; group = [string]$r.Group
                cwd = $(if ($null -eq $r.Cwd) { $null } else { Convert-NvIdxBack $r.Cwd $Data }); noCwd = [bool]$r.NoCwd; hidden = [bool]$r.Hidden
                when = [string]$r.When; first = [string[]]@($r.First); last = [string[]]@($r.Last)
            }
        })
}

function Read-NvIdxText([string]$Path, [string]$Data) {
    # a file's text, UTF-8 with any mark kept as U+FEFF; null where there is none
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    return (Convert-NvIdxBack ($script:NvUtf8.GetString([IO.File]::ReadAllBytes($Path))) $Data)
}

function Invoke-NvIdxStep($Step, [string]$Data, [string]$Now) {
    # one pass: the step's files and seeds written, Sync-ChatIndex run, and
    # what it left read back
    $index = $script:ChatIndexPath
    $tombPath = $script:ChatTombPath
    if (Get-NvHas $Step 'remove') {
        foreach ($k in @($Step.remove)) { Remove-Item -LiteralPath $script:NvIdxFiles[[string]$k] -Force }
    }
    if (Get-NvHas $Step 'dirs') {
        foreach ($d in @($Step.dirs)) { $null = New-Item -ItemType Directory -Path (Join-Path $Data ([string]$d)) -Force }
    }
    if (Get-NvHas $Step 'files') { foreach ($f in @($Step.files)) { Write-NvIdxFile $Data $f } }
    if (Get-NvHas $Step 'names') { Write-NvIdxText (Join-Path (Join-Path $Data 'codex') 'session_index.jsonl') $Step.names $Data }
    if (Get-NvHas $Step 'index') { Write-NvIdxText $index $Step.index $Data }
    if (Get-NvHas $Step 'tomb') {
        [IO.File]::WriteAllBytes($tombPath, [System.Text.Encoding]::ASCII.GetBytes((Expand-NvIdxText ([string]$Step.tomb) $Data)))
    }
    # the tombstoned files there are, to say how many the pass took
    $tombed = @()
    if (Test-Path -LiteralPath $tombPath) {
        $tombed = @(foreach ($line in @(Get-Content -LiteralPath $tombPath)) {
                $parts = $line -split "`t", 2
                if ($parts.Count -eq 2 -and (Test-Path -LiteralPath $parts[1] -EA SilentlyContinue)) { $parts[1] }
            })
    }
    $script:ChatIndexStamp = $null
    $script:ChatIndexCache = $null
    $script:ChatCodexNames = $null
    $script:ChatCodexNamesAt = $null
    # an empty map with its stamp 0 would be kept from the step before
    $script:ChatGeminiRoots = $null
    $script:ChatGeminiRootsAt = 0
    $before = @(Get-ChatIndex)
    $script:NvIdxSaves = 0
    $realSave = ${function:Save-ChatIndex}
    function Save-ChatIndex { param([object[]]$Rows) $script:NvIdxSaves++; & $realSave $Rows }
    $providers = if (Get-NvHas $Step 'providers') { [string[]]@($Step.providers) } else { [string[]]('claude', 'codex') }
    $force = (Get-NvHas $Step 'force') -and [bool]$Step.force
    $got = @(Use-NvClock $Now { Sync-ChatIndexPs -Provider $providers -Force:$force })
    $fresh = @($got | Where-Object { $r = $_; -not @($before | Where-Object { [object]::ReferenceEquals($_, $r) }) }).Count
    $took = @($tombed | Where-Object { -not (Test-Path -LiteralPath $_) }).Count
    $script:ChatIndexStamp = $null
    $script:ChatIndexCache = $null
    $rows = @(Get-ChatIndex)
    $alive = @($script:NvIdxFiles.Keys | Where-Object { Test-Path -LiteralPath $script:NvIdxFiles[$_] } | ForEach-Object { [string]$_ })
    [Array]::Sort($alive, [StringComparer]::Ordinal)
    return [ordered]@{
        fresh = $fresh; wrote = ($script:NvIdxSaves -gt 0); took = $took
        rows = (ConvertTo-NvIdxRows $rows $Data)
        csv = (Read-NvIdxText $index $Data); tomb = (Read-NvIdxText $tombPath $Data); alive = $alive
    }
}

# --- the vector ---------------------------------------------------------------
Register-NvVector 'index-sync' 'Sync-ChatIndex for claude, codex, copilotcli and gemini (Describe, reuse, other providers kept, tombstones, Save-ChatIndex bytes) and Get-ChatIndex over what Rust writes: native/overlay/collect/src/index/ (tests/vectors/index-sync.ps1)' -Cases {
    $hangul = U '\uD55C\uAE00 \uC81C\uBAA9'
    $emoji = [string][char]0xD83D + [char]0xDE00
    $e = [string]$emoji
    $id = { param($n) Get-NvIdxId $n }
    $user = { param($t, $at = '2026-11-01T01:00:00.000Z', $x = '') Get-NvIdxUser $t $at $x }
    $asst = Get-NvIdxAsst
    $far = '{"type":"progress"}'

    # --- claude: Discover ----------------------------------------------------
    New-NvIdxCase 'claude: only a uuid-named jsonl one folder deep is listed' @((New-NvIdxStep @(
                (New-NvIdxFile 'a1' 'claude' 'a-proj' (& $id 1) @((& $user 'in a')) '2026-11-02T00:00:00Z'),
                (New-NvIdxFile 'a2' 'claude' 'a-proj' (& $id 2).ToUpperInvariant() @((& $user 'upper name')) '2026-11-02T01:00:00Z' @{ ext = '.JSONL' }),
                (New-NvIdxFile 'a3' 'claude' 'a-proj' 'notes' @((& $user 'not a uuid'))),
                (New-NvIdxFile 'a4' 'claude' 'a-proj' (& $id 4) @((& $user 'a json file')) '2026-11-02T00:00:00Z' @{ ext = '.json' }),
                (New-NvIdxFile 'a5' 'claude' 'b-proj' (& $id 5) @((& $user 'in b')) '2026-11-02T02:00:00Z'),
                (New-NvIdxFile 'a6' 'claude' 'a-proj/sub' (& $id 6) @((& $user 'two folders down'))),
                (New-NvIdxFile 'a7' 'claude' '' (& $id 7) @((& $user 'at the top of projects'))))))

    # --- claude: titles ------------------------------------------------------
    New-NvIdxClaude 'claude: the first prompt is the title' @((& $user 'Fix the build please'), $asst)
    New-NvIdxClaude 'claude: an AI title, over the first prompt' @((& $user 'first words'), $asst, (Get-NvIdxAi 'By the AI'))
    New-NvIdxClaude 'claude: a rename, over the AI title' @((& $user 'first words'), (Get-NvIdxAi 'By the AI'), (Get-NvIdxRename 'Renamed by hand'))
    New-NvIdxClaude 'claude: the last rename is the title' @((& $user 'first words'), (Get-NvIdxRename 'Old name'), $asst, (Get-NvIdxRename 'New name'))
    New-NvIdxClaude 'claude: a title with quotes and an escape is unescaped' @((& $user 'first words'), (Get-NvIdxRename 'Say \"hi\", then go\\there'))
    New-NvIdxClaude 'claude: a title with a unicode escape' @((& $user 'first words'), (Get-NvIdxRename 'caf\u00e9 \ud55c'))
    New-NvIdxClaude 'claude: a title with a newline escape is one line' @((& $user 'first words'), (Get-NvIdxRename 'one\ntwo'))
    New-NvIdxClaude 'claude: a title with Hangul and an emoji, raw' @((& $user 'first words'), (Get-NvIdxRename ($hangul + ' ' + $e)))
    New-NvIdxClaude 'claude: a sidecar renames a chat the transcript does not' @((& $user 'first words')) -O @{ sidecar = '{"customTitle":"From the sidecar"}' }
    New-NvIdxClaude 'claude: the AI title, over the sidecar' @((& $user 'first words'), (Get-NvIdxAi 'By the AI')) -O @{ sidecar = '{"customTitle":"From the sidecar"}' }
    New-NvIdxClaude 'claude: a sidecar that is no JSON names nothing' @((& $user 'first words')) -O @{ sidecar = 'not json' }
    New-NvIdxClaude 'claude: a sidecar with an empty title names nothing' @((& $user 'first words')) -O @{ sidecar = '{"customTitle":""}' }
    # with a mark: Get-Content reads one with none in the ANSI code page, which is this PC's
    New-NvIdxClaude 'claude: a sidecar with Hangul, a mark before it' @((& $user 'first words')) -O @{ sidecar = ([string][char]0xFEFF + '{"customTitle":"' + $hangul + '"}') }
    New-NvIdxClaude 'claude: no prompt at all is (empty)' @('{"type":"mode","mode":"default"}')
    New-NvIdxClaude 'claude: the folder is the group' @((& $user 'in a folder')) -Dir 'D--work-my-app'

    # --- claude: hidden ------------------------------------------------------
    New-NvIdxClaude 'claude: a sidechain on line 1 is hidden, and kept' @((& $user 'a subagent' '2026-11-01T01:00:00.000Z' ',"isSidechain":true'), $asst)
    New-NvIdxClaude 'claude: a sidechain on line 2 is not hidden' @('{"type":"mode"}', (& $user 'a chat' '2026-11-01T01:00:00.000Z' ',"isSidechain":true'))
    New-NvIdxClaude 'claude: a sidechain that is false is not hidden' @((& $user 'a chat' '2026-11-01T01:00:00.000Z' ',"isSidechain":false'))

    # --- claude: how the file is read ----------------------------------------
    New-NvIdxClaude 'claude: a BOM before line 1' @((& $user 'with a mark'), $asst, (Get-NvIdxAi 'Titled')) -O @{ bom = $true }
    New-NvIdxClaude 'claude: a BOM before a sidechain line' @((& $user 'a subagent' '2026-11-01T01:00:00.000Z' ',"isSidechain":true')) -O @{ bom = $true }
    New-NvIdxClaude 'claude: CRLF line ends' @((& $user 'one'), $asst, (& $user 'two' '2026-11-01T01:01:00.000Z'), (Get-NvIdxAi 'Crlf title')) -O @{ eol = "`r`n" }
    New-NvIdxClaude 'claude: a UTF-16 transcript' @((& $user 'wide'), $asst, (Get-NvIdxAi 'Wide')) -O @{ enc = 'utf16le' }
    New-NvIdxClaude 'claude: a prompt of Hangul and an emoji' @((& $user ($hangul + ' ' + $e + ' done')))
    New-NvIdxClaude 'claude: a long prompt is cut at 60 characters with dots' @((& $user ('word ' * 30)))
    New-NvIdxClaude 'claude: an emoji across the 60-unit cut' @((& $user (('x' * 59) + $e + 'tail')))
    New-NvIdxClaude 'claude: an emoji whole before the 60-unit cut' @((& $user (('x' * 57) + $e + 'yyyy')))
    New-NvIdxClaude 'claude: a title with white space runs and a tab' @((& $user '  spaced   out\ttext  '))

    # --- claude: the previews ------------------------------------------------
    New-NvIdxClaude 'claude: five prompts, the first three and the last three' @((& $user 'prompt one' '2026-11-01T01:00:00.000Z'), (& $user 'prompt two' '2026-11-01T01:01:00.000Z'), (& $user 'prompt three' '2026-11-01T01:02:00.000Z'), (& $user 'prompt four' '2026-11-01T01:03:00.000Z'), (& $user 'prompt five' '2026-11-01T01:04:00.000Z'))
    New-NvIdxClaude 'claude: a prompt said again is shown once' @((& $user 'Same thing!'), (& $user 'same, thing?'), (& $user 'SAME thing'), (& $user 'another one'), (& $user 'Same thing!'))
    New-NvIdxClaude 'claude: a dotted capital I and a combining mark tell prompts apart' @((& $user (U '\u0130stanbul trip')), (& $user 'istanbul trip'), (& $user (U 'cafe\u0301 plan')), (& $user 'cafe plan'))
    New-NvIdxClaude 'claude: a tool result, a meta line and a reminder are no prompts' @('{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"x"}]}}', '{"type":"user","isMeta":true,"message":{"role":"user","content":"meta"}}', '{"type":"user","message":{"role":"user","content":"a system-reminder in it"}}', (& $user 'the real prompt'))
    New-NvIdxClaude 'claude: a command, a caveat and an interrupt are no prompts' @((& $user '<command-name>/clear</command-name>'), (& $user 'Caveat: the messages below'), (& $user '[Request interrupted by user]'), (& $user 'typed by hand'))
    New-NvIdxClaude 'claude: a prompt in parts joins its text parts' @('{"type":"user","timestamp":"2026-11-01T01:00:00.000Z","message":{"role":"user","content":[{"type":"text","text":"part one"},{"type":"image","source":"x"},{"type":"text","text":"part two"}]}}')
    New-NvIdxClaude 'claude: a prompt line of 200000 units is passed over' @((& $user 'short one'), [ordered]@{ head = '{"type":"user","message":{"role":"user","content":"'; repeat = 'a'; count = 200000; tail = '"}}' }, (& $user 'short two'))

    # --- claude: When --------------------------------------------------------
    New-NvIdxClaude 'claude: When is the last stamp' @((& $user 'a' '2026-11-01T01:00:00.000Z'), (& $user 'b' '2026-11-01T05:30:15.250Z'), '{"type":"mode"}')
    New-NvIdxClaude 'claude: When is held to the write time' @((& $user 'a' '2026-11-01T01:00:00.000Z'), (& $user 'b' '2026-11-09T05:30:15.250Z')) '2026-11-02T00:00:00.500Z'
    New-NvIdxClaude 'claude: no stamp is the write time' @('{"type":"user","message":{"role":"user","content":"no stamp"}}') '2026-11-02T03:04:05.678Z'
    New-NvIdxClaude 'claude: a stamp that is no time is the write time' @('{"type":"user","timestamp":"soon","message":{"role":"user","content":"bad stamp"}}') '2026-11-02T03:04:05Z'
    New-NvIdxClaude 'claude: a stamp with an offset' @((& $user 'a' '2026-11-01T10:00:00.000+09:00'))
    New-NvIdxClaude 'claude: a stamp with fraction digits' @((& $user 'a' '2026-11-01T01:00:00.1234567Z'))

    # --- claude: a big file --------------------------------------------------
    New-NvIdxClaude 'claude: over 1 MB, a prompt at each end' @((& $user 'start prompt'), (Get-NvIdxFiller 1100000), (& $user 'end prompt' '2026-11-01T02:00:00.000Z'))
    New-NvIdxClaude 'claude: over 1 MB, a title in the middle is not seen' @((& $user 'start prompt'), (Get-NvIdxFiller 540000), (Get-NvIdxAi 'Middle title'), (Get-NvIdxFiller 540000), (& $user 'end prompt' '2026-11-01T02:00:00.000Z'))
    New-NvIdxClaude 'claude: over 1 MB, no prompt in the tail: the whole file is read' @((& $user 'start prompt'), (Get-NvIdxFiller 540000), (Get-NvIdxAi 'Middle title'), (& $user 'middle prompt' '2026-11-01T01:30:00.000Z'), (Get-NvIdxFiller 700000))
    New-NvIdxClaude 'claude: over 1 MB, no prompt in the head: the whole file is read' @((Get-NvIdxFiller 700000), (Get-NvIdxAi 'Late title'), (& $user 'late prompt' '2026-11-01T01:30:00.000Z'), (Get-NvIdxFiller 540000))
    New-NvIdxClaude 'claude: over 1 MB, a rename in the tail' @((& $user 'start prompt'), (Get-NvIdxFiller 1100000), (Get-NvIdxRename 'Tail rename'), (& $user 'end prompt' '2026-11-01T02:00:00.000Z'))
    New-NvIdxClaude 'claude: over 1 MB, a rename in the head and an AI title in the tail' @((Get-NvIdxRename 'Head rename'), (& $user 'start prompt'), (Get-NvIdxFiller 1100000), (Get-NvIdxAi 'Tail AI title'), (& $user 'end prompt' '2026-11-01T02:00:00.000Z'))
    New-NvIdxClaude 'claude: exactly 1 MB is read whole' @((& $user 'start prompt'), [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = (1048576 - 150 - 30); tail = '"}' }, (& $user 'end prompt' '2026-11-01T02:00:00.000Z'))

    # --- codex: Discover -----------------------------------------------------
    New-NvIdxCase 'codex: rollouts in nested folders, in the order Get-ChildItem lists them' @((New-NvIdxStep @(
                (New-NvIdxFile 'z' 'codex' '' 'z-top' @((Get-NvIdxMeta), (Get-NvIdxTurn 'at the top'))),
                (New-NvIdxFile 'a1' 'codex' 'a' 'one' @((Get-NvIdxMeta), (Get-NvIdxTurn 'a one')) '2026-11-02T01:00:00Z'),
                (New-NvIdxFile 'a9' 'codex' 'a' 'nine' @((Get-NvIdxMeta), (Get-NvIdxTurn 'a nine')) '2026-11-02T02:00:00Z' @{ ext = '.JSONL' }),
                (New-NvIdxFile 'b2' 'codex' 'b' 'two' @((Get-NvIdxMeta), (Get-NvIdxTurn 'b two')) '2026-11-02T03:00:00Z'),
                (New-NvIdxFile 'c4' 'codex' 'c' 'four' @((Get-NvIdxMeta), (Get-NvIdxTurn 'c four')) '2026-11-02T04:00:00Z'),
                (New-NvIdxFile 'c3' 'codex' 'c/d' 'three' @((Get-NvIdxMeta), (Get-NvIdxTurn 'cd three')) '2026-11-02T05:00:00Z'),
                (New-NvIdxFile 'bx' 'codex' 'b' 'x' @('not a rollout') '2026-11-02T06:00:00Z' @{ ext = '.txt' }))))

    # --- codex: Describe -----------------------------------------------------
    New-NvIdxCodex 'codex: a rollout, its cwd and its first message' @((Get-NvIdxMeta), (Get-NvIdxTurn 'Fix the parser'))
    New-NvIdxCodex 'codex: a thread name titles it' @((Get-NvIdxMeta), (Get-NvIdxTurn 'Fix the parser')) -Step @{ names = [ordered]@{ text = ('{"id":"' + (Get-NvIdxId 9) + '","thread_name":"Parser work"}' + "`n") } }
    New-NvIdxCodex 'codex: a Hangul thread name, a mark before it' @((Get-NvIdxMeta), (Get-NvIdxTurn 'Fix the parser')) -Step @{ names = [ordered]@{ bom = $true; text = ('{"id":"' + (Get-NvIdxId 9) + '","thread_name":"' + $hangul + '"}' + "`r`n") } }
    New-NvIdxCodex 'codex: a Hangul thread name with no mark is read as UTF-8' @((Get-NvIdxMeta), (Get-NvIdxTurn 'Fix the parser')) -Step @{ names = [ordered]@{ text = ('{"id":"' + (Get-NvIdxId 9) + '","thread_name":"' + $hangul + '"}' + "`n") } }
    New-NvIdxCodex 'codex: the last line for an id is the name' @((Get-NvIdxMeta), (Get-NvIdxTurn 'Fix the parser')) -Step @{ names = [ordered]@{ text = ('{"id":"' + (Get-NvIdxId 9) + '","thread_name":"First name"}' + "`n" + '{"id":"' + (Get-NvIdxId 9) + '","thread_name":"Second name"}' + "`n") } }
    New-NvIdxCodex 'codex: a name line for the id in upper case' @((Get-NvIdxMeta), (Get-NvIdxTurn 'Fix the parser')) -Step @{ names = [ordered]@{ text = ('{"id":"' + (Get-NvIdxId 9).ToUpperInvariant() + '","thread_name":"Upper id"}' + "`n") } }
    New-NvIdxCodex 'codex: a name line that is no JSON, one with no name and one for another chat' @((Get-NvIdxMeta), (Get-NvIdxTurn 'Fix the parser')) -Step @{ names = [ordered]@{ text = ('not json' + "`n" + '{"id":"' + (Get-NvIdxId 9) + '"}' + "`n" + '{"id":"' + (Get-NvIdxId 9) + '","thread_name":""}' + "`n" + '{"id":"other","thread_name":"Other"}' + "`n") } }
    New-NvIdxCodex 'codex: a thread name with quotes and an escape' @((Get-NvIdxMeta), (Get-NvIdxTurn 'Fix the parser')) -Step @{ names = [ordered]@{ text = ('{"id":"' + (Get-NvIdxId 9) + '","thread_name":"Say \"hi\", then go\\there"}' + "`n") } }
    New-NvIdxCodex 'codex: the IDE wraps the prompt in a context block' @((Get-NvIdxMeta), (Get-NvIdxTurn '# Context from my IDE setup:\n## Active file: a.rs\n## My request for Codex:\n  do it now'))
    New-NvIdxCodex 'codex: an IDE block with no request is no prompt' @((Get-NvIdxMeta), (Get-NvIdxTurn '# Context from my IDE setup:\n## Active file: a.rs'), (Get-NvIdxTurn 'the real one'))
    New-NvIdxCodex 'codex: an AGENTS.md preamble is no prompt' @((Get-NvIdxMeta), (Get-NvIdxTurn '# AGENTS.md instructions for x'), (Get-NvIdxTurn 'the real one'))
    New-NvIdxCodex 'codex: an environment block is no prompt' @((Get-NvIdxMeta), (Get-NvIdxTurn '<environment_context>'), (Get-NvIdxTurn 'Caveat: the messages below'), (Get-NvIdxTurn 'the real one'))
    New-NvIdxCodex 'codex: an assistant turn is no prompt' @((Get-NvIdxMeta), (Get-NvIdxTurn 'an answer' '2026-11-01T01:00:00.000Z' 'assistant'), (Get-NvIdxTurn 'the real one'))
    New-NvIdxCodex 'codex: a prompt in parts joins its input_text parts' @((Get-NvIdxMeta), '{"timestamp":"2026-11-01T01:00:00.000Z","payload":{"role":"user","content":[{"type":"input_text","text":"part one"},{"type":"input_image","image_url":"x"},{"type":"input_text","text":"part two"}]}}')
    New-NvIdxCodex 'codex: the marker with a space after the colon' @((Get-NvIdxMeta), ((Get-NvIdxTurn 'spaced marker').Replace('"role":"user"', '"role": "user"')))
    New-NvIdxCodex 'codex: a white-space prompt is none' @((Get-NvIdxMeta), (Get-NvIdxTurn '   '), (Get-NvIdxTurn 'the real one'))
    New-NvIdxCodex 'codex: a prompt said again is shown once' @((Get-NvIdxMeta), (Get-NvIdxTurn 'Same ask'), (Get-NvIdxTurn 'same ask!'), (Get-NvIdxTurn 'a second ask'), (Get-NvIdxTurn 'Same ask'))
    New-NvIdxCodex 'codex: no cwd is NoCwd, and the group codex' @((Get-NvIdxMeta ''), (Get-NvIdxTurn 'no folder'))
    New-NvIdxCodex 'codex: an empty cwd is NoCwd' @((Get-NvIdxMeta '"cwd":""'), (Get-NvIdxTurn 'no folder'))
    New-NvIdxCodex 'codex: the last cwd of the head is the folder' @((Get-NvIdxMeta 'D:\\first\\one'), (Get-NvIdxTurn 'a'), '{"timestamp":"2026-11-01T01:30:00.000Z","type":"turn_context","payload":{"cwd":"D:\\second\\two"}}')
    New-NvIdxCodex 'codex: a cwd after a colon and a space' @('{"timestamp":"2026-11-01T00:59:00.000Z","type":"session_meta","payload":{"cwd": "D:\\spaced\\repo"}}', (Get-NvIdxTurn 'a'))
    New-NvIdxCodex 'codex: a cwd with a trailing separator' @((Get-NvIdxMeta 'D:\\work\\app\\'), (Get-NvIdxTurn 'a'))
    New-NvIdxCodex 'codex: a cwd that is a drive root' @((Get-NvIdxMeta 'C:\\'), (Get-NvIdxTurn 'a'))
    New-NvIdxCodex 'codex: a posix cwd' @((Get-NvIdxMeta '/home/u/repo'), (Get-NvIdxTurn 'a'))
    New-NvIdxCodex 'codex: a cwd with a Korean folder and an escape' @((Get-NvIdxMeta ('D:\\' + $hangul + '\\a\"b\u0041')), (Get-NvIdxTurn 'a'))
    New-NvIdxCodex 'codex: a cwd over 512 KB into the file is not in the head' @((Get-NvIdxMeta ''), (Get-NvIdxTurn 'start'), (Get-NvIdxFiller 1100000), (Get-NvIdxMeta 'D:\\late\\repo'), (Get-NvIdxTurn 'end' '2026-11-01T02:00:00.000Z'))
    New-NvIdxCodex 'codex: a cwd in the head of a big file, a prompt at each end' @((Get-NvIdxMeta 'D:\\early\\repo'), (Get-NvIdxTurn 'start'), (Get-NvIdxFiller 1100000), (Get-NvIdxTurn 'end' '2026-11-01T02:00:00.000Z'))
    New-NvIdxCodex 'codex: a big file with no prompt in its tail is read whole, the cwd too' @((Get-NvIdxMeta ''), (Get-NvIdxFiller 540000), (Get-NvIdxMeta 'D:\\middle\\repo'), (Get-NvIdxTurn 'middle ask'), (Get-NvIdxFiller 700000))
    New-NvIdxCodex 'codex: a rollout with no uuid in its name is its own id' @((Get-NvIdxMeta), (Get-NvIdxTurn 'a')) -O @{}
    New-NvIdxCodex 'codex: a file with no prompt at all is (empty)' @((Get-NvIdxMeta), '{"timestamp":"2026-11-01T01:00:00.000Z","type":"event_msg"}')
    New-NvIdxCodex 'codex: When is the last stamp, held to the write time' @((Get-NvIdxMeta), (Get-NvIdxTurn 'a' '2026-11-01T01:00:00.000Z'), (Get-NvIdxTurn 'b' '2026-11-09T01:00:00.000Z')) '2026-11-02T00:00:00.250Z'
    New-NvIdxCodex 'codex: CRLF and a mark' @((Get-NvIdxMeta), (Get-NvIdxTurn 'one'), (Get-NvIdxTurn 'two' '2026-11-01T01:01:00.000Z')) -O @{ bom = $true; eol = "`r`n" }
    New-NvIdxCodex 'codex: a UTF-16 rollout' @((Get-NvIdxMeta), (Get-NvIdxTurn 'wide')) -O @{ enc = 'utf16le' }
    New-NvIdxCodex 'codex: a Hangul prompt' @((Get-NvIdxMeta), (Get-NvIdxTurn ($hangul + ' ' + $e)))

    # --- sync: what is kept and what is read -----------------------------------
    $c1 = New-NvIdxFile 'c1' 'claude' 'proj-a' (& $id 1) @((& $user 'first chat'), $asst) '2026-11-02T00:00:00Z'
    $c2 = New-NvIdxFile 'c2' 'claude' 'proj-a' (& $id 2) @((& $user 'second chat'), $asst) '2026-11-02T01:00:00Z'
    $x1 = New-NvIdxFile 'x1' 'codex' '2026/11/01' ('rollout-2026-11-01T00-59-00-' + (Get-NvIdxId 3)) @((Get-NvIdxMeta), (Get-NvIdxTurn 'codex ask')) '2026-11-02T02:00:00Z'
    $x1Again = New-NvIdxFile 'x1' 'codex' '2026/11/01' ('rollout-2026-11-01T00-59-00-' + (Get-NvIdxId 3)) @((Get-NvIdxMeta), (Get-NvIdxTurn 'codex ask, longer')) '2026-11-02T06:00:00Z'
    $c1Again = New-NvIdxFile 'c1' 'claude' 'proj-a' (& $id 1) @((& $user 'first chat, changed'), $asst) '2026-11-02T05:00:00Z'
    $dp = '{D}\claude\projects\proj-a\'
    New-NvIdxCase 'sync: indexed, then nothing moved, then one chat changed, then one gone' @(
        (New-NvIdxStep @($c1, $c2, $x1)),
        (New-NvIdxStep @()),
        (New-NvIdxStep @($c1Again, $x1Again)),
        (New-NvIdxStep @() @{ remove = @('c2') }),
        (New-NvIdxStep @() @{ remove = @('c1', 'x1') }),
        (New-NvIdxStep @()))
    New-NvIdxCase 'sync: no chat and no index writes nothing' @((New-NvIdxStep @()))
    New-NvIdxCase 'sync: a row of a gone chat leaves, once' @(
        (New-NvIdxStep @($c1) @{ index = (New-NvIdxIndex @((New-NvIdxRow 'claude' ($dp + (& $id 8) + '.jsonl') @{ Id = (& $id 8) }))) }),
        (New-NvIdxStep @()))
    New-NvIdxCase 'sync: an index of rows whose chats are all gone is the mark alone' @((New-NvIdxStep @() @{ index = (New-NvIdxIndex @((New-NvIdxRow 'claude' ($dp + (& $id 8) + '.jsonl')), (New-NvIdxRow 'codex' '{D}\codex\sessions\gone.jsonl'))) }))
    New-NvIdxCase 'sync: another provider''s rows stay where they are' @((New-NvIdxStep @($c1, $x1) @{ index = (New-NvIdxIndex @(
                        (New-NvIdxRow 'gemini' 'C:\g\a.jsonl' @{ Title = 'Gemini one'; Cwd = 'D:\g' }),
                        (New-NvIdxRow 'claude' ($dp + (& $id 8) + '.jsonl')),
                        (New-NvIdxRow 'copilot' 'C:\c\b.json' @{ Title = 'Copilot "one", here'; First = "x$([char]0x1F)y" }),
                        (New-NvIdxRow 'Gemini' 'C:\g\b.jsonl' @{ Title = 'Gemini two'; NoCwd = 'True'; Hidden = 'True' }))) }))
    New-NvIdxCase 'sync: a row of an unchanged chat is kept as it was, its path too' @(
        (New-NvIdxStep @($c1) @{ index = (New-NvIdxIndex @((New-NvIdxRow 'claude' ('{D}\CLAUDE\PROJECTS\PROJ-A\' + (& $id 1) + '.jsonl') @{ Size = '{size:c1}'; Mtime = '{ticks:c1}'; Id = 'kept-id'; Title = 'Kept title'; Titled = 'renamed'; Group = 'kept-group'; When = '2020-01-01T00:00:00.0000000+09:00'; First = 'a'; Last = 'b'; Hidden = 'true'; Cwd = '' }))) }),
        (New-NvIdxStep @($c2)))
    New-NvIdxCase 'sync: a size or a time that moved is read again' @((New-NvIdxStep @($c1, $c2) @{ index = (New-NvIdxIndex @(
                        (New-NvIdxRow 'claude' ($dp + (& $id 1) + '.jsonl') @{ Size = '{size:c1}'; Mtime = '1'; Title = 'time moved' }),
                        (New-NvIdxRow 'claude' ($dp + (& $id 2) + '.jsonl') @{ Size = '1'; Mtime = '{ticks:c2}'; Title = 'size moved' }))) }))
    New-NvIdxCase 'sync: two rows for one path, the last wins' @((New-NvIdxStep @($c1) @{ index = (New-NvIdxIndex @(
                        (New-NvIdxRow 'claude' ($dp + (& $id 1) + '.jsonl') @{ Size = '{size:c1}'; Mtime = '{ticks:c1}'; Title = 'the first row' }),
                        (New-NvIdxRow 'claude' ('{D}\claude\PROJECTS\proj-a\' + (& $id 1) + '.jsonl') @{ Size = '{size:c1}'; Mtime = '{ticks:c1}'; Title = 'the last row' }))) }))
    New-NvIdxCase 'sync: two rows for one path, the last one stale' @((New-NvIdxStep @($c1) @{ index = (New-NvIdxIndex @(
                        (New-NvIdxRow 'claude' ($dp + (& $id 1) + '.jsonl') @{ Size = '{size:c1}'; Mtime = '{ticks:c1}'; Title = 'the first row' }),
                        (New-NvIdxRow 'claude' ($dp + (& $id 1) + '.jsonl') @{ Size = '1'; Mtime = '1'; Title = 'the last row' }))) }))
    New-NvIdxCase 'sync: a Size that is no number loses every cached row' @((New-NvIdxStep @($c1) @{ index = (New-NvIdxIndex @(
                        (New-NvIdxRow 'gemini' 'C:\g\a.jsonl'),
                        (New-NvIdxRow 'claude' ($dp + (& $id 1) + '.jsonl') @{ Size = 'big'; Mtime = '{ticks:c1}'; Title = 'bad size' }))) }))
    New-NvIdxCase 'sync: a Mtime that is no number loses every cached row' @((New-NvIdxStep @($c1) @{ index = (New-NvIdxIndex @(
                        (New-NvIdxRow 'gemini' 'C:\g\a.jsonl'),
                        (New-NvIdxRow 'claude' ($dp + (& $id 1) + '.jsonl') @{ Size = '{size:c1}'; Mtime = '' ; Title = 'empty time' }))) }))
    New-NvIdxCase 'sync: a row with no path is not cached, and is dropped' @((New-NvIdxStep @($c1) @{ index = (New-NvIdxIndex @(
                        (New-NvIdxRow 'claude' '' @{ Title = 'no path' }),
                        (New-NvIdxRow 'claude' ($dp + (& $id 1) + '.jsonl') @{ Size = '{size:c1}'; Mtime = '{ticks:c1}'; Title = 'kept' }))) }))
    New-NvIdxCase 'sync: a codex row with no cwd is read again, one with NoCwd is kept' @(
        (New-NvIdxStep @($x1, (New-NvIdxFile 'x2' 'codex' '2026/11/01' ('rollout-2026-11-01T00-59-00-' + (Get-NvIdxId 4)) @((Get-NvIdxMeta ''), (Get-NvIdxTurn 'no folder')) '2026-11-02T03:00:00Z')) @{ index = (New-NvIdxIndex @(
                        (New-NvIdxRow 'codex' '{D}\codex\sessions\2026\11\01\rollout-2026-11-01T00-59-00-0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0003.jsonl' @{ Size = '{size:x1}'; Mtime = '{ticks:x1}'; Title = 'old leaf row'; Group = 'app'; Cwd = '' }),
                        (New-NvIdxRow 'codex' '{D}\codex\sessions\2026\11\01\rollout-2026-11-01T00-59-00-0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0004.jsonl' @{ Size = '{size:x2}'; Mtime = '{ticks:x2}'; Title = 'no folder row'; Group = 'codex'; Cwd = ''; NoCwd = 'True' }))) }))
    New-NvIdxCase 'sync: a codex row with a cwd is kept' @((New-NvIdxStep @($x1) @{ index = (New-NvIdxIndex @((New-NvIdxRow 'codex' '{D}\codex\sessions\2026\11\01\rollout-2026-11-01T00-59-00-0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0003.jsonl' @{ Size = '{size:x1}'; Mtime = '{ticks:x1}'; Title = 'kept codex row'; Group = 'app'; Cwd = 'D:\work\app' }))) }))
    New-NvIdxCase 'sync: an index with no Cwd or NoCwd column' @((New-NvIdxStep @($c1, $x1) @{ index = (New-NvIdxIndex @(
                        (New-NvIdxRow 'claude' ($dp + (& $id 1) + '.jsonl') @{ Size = '{size:c1}'; Mtime = '{ticks:c1}'; Title = 'old claude row' }),
                        (New-NvIdxRow 'codex' '{D}\codex\sessions\2026\11\01\rollout-2026-11-01T00-59-00-0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0003.jsonl' @{ Size = '{size:x1}'; Mtime = '{ticks:x1}'; Title = 'old codex row' })) -Skip 'Cwd', 'NoCwd') }))
    New-NvIdxCase 'sync: an index with a short row and a blank line' @((New-NvIdxStep @($c1) @{ index = [ordered]@{ bom = $true; text = ("`"Provider`",`"Path`",`"Size`",`"Mtime`"`r`n`"claude`",`"" + $dp + (& $id 1) + ".jsonl`",`"{size:c1}`",`"{ticks:c1}`"`r`n`r`n`"gemini`",`"C:\g\a.jsonl`"`r`n") } }))
    New-NvIdxCase 'sync: an empty index file' @((New-NvIdxStep @($c1) @{ index = [ordered]@{ text = '' } }))
    New-NvIdxCase 'sync: an index of the mark alone' @((New-NvIdxStep @($c1) @{ index = [ordered]@{ text = ''; bom = $true } }))
    New-NvIdxCase 'sync: an index with no mark, Hangul in it' @((New-NvIdxStep @($c1) @{ index = (New-NvIdxIndex @((New-NvIdxRow 'gemini' 'C:\g\a.jsonl' @{ Title = $hangul })) -NoBom) }))
    New-NvIdxCase 'sync: an index with LF line ends and no final one' @((New-NvIdxStep @($c1) @{ index = [ordered]@{ bom = $true; text = ((Get-NvIdxCsv @((New-NvIdxRow 'gemini' 'C:\g\a.jsonl' @{ Title = 'lf' })) @() "`n").TrimEnd("`n")) } }))
    New-NvIdxCase 'sync: a chat of a changed title, the others as they were' @(
        (New-NvIdxStep @($c1, $c2, $x1)),
        (New-NvIdxStep @((New-NvIdxFile 'c2' 'claude' 'proj-a' (& $id 2) @((& $user 'second chat'), $asst, (Get-NvIdxRename 'Renamed later')) '2026-11-03T00:00:00Z'))))
    New-NvIdxCase 'sync: a thread name that comes after the rollout is read once the rollout moves' @(
        (New-NvIdxStep @($x1)),
        (New-NvIdxStep @() @{ names = [ordered]@{ text = ('{"id":"' + (Get-NvIdxId 3) + '","thread_name":"Named later"}' + "`n") } }),
        (New-NvIdxStep @($x1Again)))
    New-NvIdxCase 'sync: a sidecar renamed later is not seen until the transcript moves' @(
        (New-NvIdxStep @((New-NvIdxFile 'c1' 'claude' 'proj-a' (& $id 1) @((& $user 'first chat')) '2026-11-02T00:00:00Z'))),
        (New-NvIdxStep @((New-NvIdxFile 'c1' 'claude' 'proj-a' (& $id 1) @((& $user 'first chat')) '2026-11-02T00:00:00Z' @{ sidecar = '{"customTitle":"Late sidecar"}' }))))
    New-NvIdxCase 'sync: the same chats in two homes whose paths differ in case' @((New-NvIdxStep @($c1) @{ index = (New-NvIdxIndex @((New-NvIdxRow 'claude' ('{D}\Claude\Projects\proj-a\' + (& $id 1).ToUpperInvariant() + '.JSONL') @{ Size = '{size:c1}'; Mtime = '{ticks:c1}'; Title = 'upper path' }))) }))
    New-NvIdxCase 'sync: a hidden chat is kept in the index, hidden' @((New-NvIdxStep @((New-NvIdxFile 'h' 'claude' 'proj-a' (& $id 1) @((& $user 'a subagent' '2026-11-01T01:00:00.000Z' ',"isSidechain":true'))), $c2)))

    # --- the providers asked, and -Force --------------------------------------
    New-NvIdxCase 'ask: -Force reads unchanged chats again, another provider''s row kept' @(
        (New-NvIdxStep @($c1, $x1) @{ index = (New-NvIdxIndex @(
                    (New-NvIdxRow 'claude' ($dp + (& $id 1) + '.jsonl') @{ Size = '{size:c1}'; Mtime = '{ticks:c1}'; Title = 'stale title' }),
                    (New-NvIdxRow 'gemini' 'C:\g\a.jsonl'))) }),
        (New-NvIdxStep @() @{ force = $true }),
        (New-NvIdxStep @()))
    New-NvIdxCase 'ask: codex alone, a changed claude chat''s row kept as it was' @(
        (New-NvIdxStep @($c1, $x1)),
        (New-NvIdxStep @($c1Again, $x1Again) @{ providers = @('codex') }),
        (New-NvIdxStep @() @{ providers = @('codex'); force = $true }),
        (New-NvIdxStep @()))
    New-NvIdxCase 'ask: -Force over claude alone, the codex row not read' @(
        (New-NvIdxStep @($c1, $c2, $x1)),
        (New-NvIdxStep @() @{ providers = @('claude'); force = $true }))
    New-NvIdxCase 'ask: the names in reverse order, their rows in that order' @(
        (New-NvIdxStep @($c1, $x1) @{ providers = @('codex', 'claude') }),
        (New-NvIdxStep @($c2) @{ providers = @('codex', 'claude') }),
        (New-NvIdxStep @()))

    # --- gemini and copilotcli ---------------------------------------------------
    $gemini = @{ providers = @('gemini') }
    $copilot = @{ providers = @('copilotcli') }
    $both = @{ providers = @('gemini', 'copilotcli') }
    $four = @{ providers = @('gemini', 'codex', 'copilotcli', 'claude') }
    $projects = New-NvIdxProjects '{"projects":{"D:\\work\\app":"proj"}}'
    $g1 = New-NvIdxGem 'g1' 'proj' 1 @((Get-NvIdxGemUser 'first gemini')) '2026-11-02T01:00:00Z'
    $g2 = New-NvIdxGem 'g2' 'other' 2 @((Get-NvIdxGemUser 'a gemini chat with no folder')) '2026-11-02T02:00:00Z'
    $p1 = New-NvIdxCop 'p1' 1 'first copilot' '2026-11-02T03:00:00Z'
    $y1 = New-NvIdxYaml 'y1' 1 @('cwd: D:\work\app', 'name: Named by the CLI', 'user_named: false')
    $p2 = New-NvIdxCop 'p2' 2 'a copilot chat with no yaml' '2026-11-02T04:00:00Z'
    $p3 = New-NvIdxCop 'p3' 3 'a copilot chat with an empty cwd' '2026-11-02T05:00:00Z'
    $y3 = New-NvIdxYaml 'y3' 3 @('cwd:')
    New-NvIdxCase 'ask: gemini alone, then nothing moved, then a chat more' @(
        (New-NvIdxStep @($projects, $g1, $g2, $c1, $x1) $gemini),
        (New-NvIdxStep @() $gemini),
        (New-NvIdxStep @((New-NvIdxGem 'g3' 'other' 3 @((Get-NvIdxGemUser 'one more')) '2026-11-02T06:00:00Z')) $gemini))
    New-NvIdxCase 'ask: copilotcli alone, then nothing moved, then a chat more' @(
        (New-NvIdxStep @($p1, $y1, $p2, $p3, $y3, $c1, $x1) $copilot),
        (New-NvIdxStep @() $copilot),
        (New-NvIdxStep @((New-NvIdxCop 'p4' 4 'one more' '2026-11-02T06:00:00Z')) $copilot))
    New-NvIdxCase 'ask: all four in a given order, the others kept, then nothing moved, then the default two' @(
        (New-NvIdxStep @($projects, $g1, $g2, $p1, $y1, $p2, $c1, $x1) @{
                providers = @('gemini', 'codex', 'copilotcli', 'claude')
                index = (New-NvIdxIndex @((New-NvIdxRow 'antigravity' 'C:\a\transcript.jsonl' @{ Title = 'An agy row' }), (New-NvIdxRow 'copilot' 'C:\c\b.json' @{ Title = 'A VS Code row' })))
            }),
        (New-NvIdxStep @() $four),
        (New-NvIdxStep @()))
    New-NvIdxCase 'ask: -Force over all four reads unchanged chats again' @(
        (New-NvIdxStep @($projects, $g1, $g2, $p1, $y1, $p2, $c1, $x1) $four),
        (New-NvIdxStep @() @{ providers = @('gemini', 'codex', 'copilotcli', 'claude'); force = $true }))
    New-NvIdxCase 'ask: -Force over gemini and copilotcli, the other two not read' @(
        (New-NvIdxStep @($projects, $g1, $g2, $p1, $y1, $p2, $c1, $x1) $four),
        (New-NvIdxStep @() @{ providers = @('copilotcli', 'gemini'); force = $true }))
    New-NvIdxCase 'copilotcli: a rename that moves only workspace.yaml is read again' @(
        (New-NvIdxStep @($p1, $y1) $copilot),
        (New-NvIdxStep @((New-NvIdxYaml 'y1' 1 @('cwd: D:\work\app', 'name: Renamed by hand', 'user_named: true') '2026-11-03T00:00:00Z')) $copilot),
        (New-NvIdxStep @() $copilot))
    New-NvIdxCase 'copilotcli: a rename of case only, and a name taken away, keep the row' @(
        (New-NvIdxStep @($p1, $y1) $copilot),
        (New-NvIdxStep @((New-NvIdxYaml 'y1' 1 @('cwd: D:\work\app', 'name: NAMED BY THE CLI', 'user_named: true') '2026-11-03T00:00:00Z')) $copilot),
        (New-NvIdxStep @((New-NvIdxYaml 'y1' 1 @('cwd: D:\work\moved') '2026-11-04T00:00:00Z')) $copilot))
    New-NvIdxCase 'gemini: a summary added to a chat, then changed, is its title' @(
        (New-NvIdxStep @($projects, $g1) $gemini),
        (New-NvIdxStep @((New-NvIdxGem 'g1' 'proj' 1 @((Get-NvIdxGemUser 'first gemini'), (Get-NvIdxGemSet 'A summary')) '2026-11-02T06:00:00Z')) $gemini),
        (New-NvIdxStep @((New-NvIdxGem 'g1' 'proj' 1 @((Get-NvIdxGemUser 'first gemini'), (Get-NvIdxGemSet 'A summary'), (Get-NvIdxGemSet 'Another summary')) '2026-11-02T07:00:00Z')) $gemini),
        (New-NvIdxStep @() $gemini))
    New-NvIdxCase 'gemini: a row with no folder is read again while projects.json is newer than it' @(
        (New-NvIdxStep @($g1, $g2) $gemini),
        (New-NvIdxStep @() $gemini),
        (New-NvIdxStep @((New-NvIdxProjects '{"projects":{"D:\\work\\app":"proj"}}' '2026-11-03T00:00:00Z')) $gemini),
        (New-NvIdxStep @() $gemini))
    $oldRows = New-NvIdxIndex @(
        (New-NvIdxRow 'gemini' '{D}\gemini\tmp\proj\chats\session-gone.jsonl' @{ Title = 'A gemini chat gone' }),
        (New-NvIdxRow 'copilotcli' '{D}\copilot\session-state\gone\events.jsonl' @{ Title = 'A copilot chat gone' }))
    $otherRow = New-NvIdxIndex @(
        (New-NvIdxRow 'gemini' '{D}\gemini\tmp\proj\chats\session-gone.jsonl' @{ Title = 'A gemini chat gone' }),
        (New-NvIdxRow 'claude' 'C:\h\gone.jsonl' @{ Title = 'A claude row not synced' }),
        (New-NvIdxRow 'copilotcli' '{D}\copilot\session-state\gone\events.jsonl' @{ Title = 'A copilot chat gone' }))
    New-NvIdxCase 'gemini, copilotcli: empty homes, their rows leave and another provider''s stays' @(
        (New-NvIdxStep @() @{ providers = @('gemini', 'copilotcli'); dirs = @('gemini', 'copilot'); index = $otherRow }),
        (New-NvIdxStep @() $both),
        (New-NvIdxStep @() @{ providers = @('gemini', 'copilotcli'); dirs = @('gemini/tmp/proj/chats', 'copilot/session-state/gone'); force = $true }))
    New-NvIdxCase 'gemini, copilotcli: missing homes, no index made, and rows of chats there were leave' @(
        (New-NvIdxStep @() $both),
        (New-NvIdxStep @() @{ providers = @('gemini', 'copilotcli'); index = $oldRows }),
        (New-NvIdxStep @() $both))

    # --- the bytes: a non-empty index as Save-ChatIndex writes it --------------
    New-NvIdxCase 'bytes: a non-empty index as Save-ChatIndex writes it' @((New-NvIdxStep @(
                (New-NvIdxFile 'c1' 'claude' 'proj-a' (& $id 1) @((& $user 'Say \"hi\", then go'), (& $user 'second, with a ''quote''' '2026-11-01T01:01:00.000Z'), (Get-NvIdxAi ('Titled ' + $hangul + ' ' + $e))) '2026-11-02T00:00:00.1234567Z'),
                (New-NvIdxFile 'c2' 'claude' 'proj-b' (& $id 2) @((& $user 'a subagent' '2026-11-01T02:00:00.000Z' ',"isSidechain":true')) '2026-11-02T01:00:00Z'),
                (New-NvIdxFile 'x1' 'codex' '2026/11/01' ('rollout-2026-11-01T00-59-00-' + (Get-NvIdxId 3)) @((Get-NvIdxMeta 'D:\\work\\app'), (Get-NvIdxTurn 'codex ask, "quoted"'), (Get-NvIdxTurn 'codex again' '2026-11-01T03:00:00.000Z')) '2026-11-02T02:00:00Z'),
                (New-NvIdxFile 'x2' 'codex' '2026/11/02' ('rollout-2026-11-02T00-59-00-' + (Get-NvIdxId 4)) @((Get-NvIdxMeta ''), (Get-NvIdxTurn 'no folder')) '2026-11-02T03:00:00Z')) @{
                names = [ordered]@{ text = ('{"id":"' + (Get-NvIdxId 3) + '","thread_name":"' + $hangul + '"}' + "`n") }
                index = (New-NvIdxIndex @((New-NvIdxRow 'gemini' 'C:\g\a.jsonl' @{ Title = 'Gemini "one"'; Cwd = 'D:\g'; First = "a$([char]0x1F)b"; Last = 'z' }), (New-NvIdxRow 'copilot' 'C:\c\b.json' @{ Cwd = ''; NoCwd = 'True' })))
            }))

    # --- tombstones ----------------------------------------------------------
    $stub = New-NvIdxFile 's' 'claude' 'proj-a' (& $id 7) @('{"type":"mode","mode":"default"}', (Get-NvIdxAi 'Ghost')) '2026-11-30T00:00:00Z'
    $stubPath = '{D}\claude\projects\proj-a\' + (& $id 7) + '.jsonl'
    $real = New-NvIdxFile 'r' 'claude' 'proj-a' (& $id 6) @((& $user 'a real chat'), $asst) '2026-11-30T00:00:00Z'
    $realPath = '{D}\claude\projects\proj-a\' + (& $id 6) + '.jsonl'
    $xstub = New-NvIdxFile 'xs' 'codex' '2026/11' ('rollout-2026-11-30T00-59-00-' + (Get-NvIdxId 5)) @((Get-NvIdxMeta), '{"timestamp":"2026-11-30T01:00:00.000Z","type":"event_msg"}') '2026-11-30T00:00:00Z'
    $xstubPath = '{D}\codex\sessions\2026\11\rollout-2026-11-30T00-59-00-' + (Get-NvIdxId 5) + '.jsonl'
    $xreal = New-NvIdxFile 'xr' 'codex' '2026/11' ('rollout-2026-11-30T00-59-00-' + (Get-NvIdxId 4)) @((Get-NvIdxMeta), (Get-NvIdxTurn 'a real ask')) '2026-11-30T00:00:00Z'
    $xrealPath = '{D}\codex\sessions\2026\11\rollout-2026-11-30T00-59-00-' + (Get-NvIdxId 4) + '.jsonl'
    $t = { param($when, $path) "$when`t$path" }
    $recent = '2026-11-30T10:00:00.0000000+09:00'
    New-NvIdxCase 'tomb: a stub the window wrote back is taken, its line kept' @((New-NvIdxStep @($stub, $real) @{ tomb = (Get-NvIdxTomb @((& $t $recent $stubPath))) }))
    New-NvIdxCase 'tomb: a chat with real content is left, its line dropped, and indexed' @((New-NvIdxStep @($real) @{ tomb = (Get-NvIdxTomb @((& $t $recent $realPath))) }))
    New-NvIdxCase 'tomb: a codex stub is taken and a codex chat with a turn is left' @((New-NvIdxStep @($xstub, $xreal) @{ tomb = (Get-NvIdxTomb @((& $t $recent $xstubPath), (& $t $recent $xrealPath))) }))
    New-NvIdxCase 'tomb: a line older than seven days is dropped, the stub stays and is indexed' @((New-NvIdxStep @($stub) @{ tomb = (Get-NvIdxTomb @((& $t '2026-11-24T02:59:59.0000000+09:00' $stubPath))) }))
    New-NvIdxCase 'tomb: a line of exactly seven days is kept, for a chat that is gone' @((New-NvIdxStep @() @{ tomb = (Get-NvIdxTomb @((& $t '2026-11-24T12:00:00.0000000+09:00' ('{D}\claude\projects\proj-a\' + (& $id 8) + '.jsonl')))) }))
    New-NvIdxCase 'tomb: a line for a chat that is gone is kept' @((New-NvIdxStep @() @{ tomb = (Get-NvIdxTomb @((& $t $recent $stubPath), (& $t $recent $xstubPath))) }))
    New-NvIdxCase 'tomb: a path no provider owns, gone, is kept' @((New-NvIdxStep @() @{ tomb = (Get-NvIdxTomb @((& $t $recent '{D}\elsewhere\x.jsonl'), (& $t $recent 'C:\no\such\place\a.json'))) }))
    New-NvIdxCase 'tomb: a line that is no stamp and path is dropped' @((New-NvIdxStep @() @{ tomb = (Get-NvIdxTomb @('no tab in this line', (& $t 'yesterday' $stubPath), (& $t '' $stubPath), (& $t $recent '{D}\elsewhere\kept.jsonl'))) }))
    New-NvIdxCase 'tomb: no line left deletes the file' @((New-NvIdxStep @($real) @{ tomb = (Get-NvIdxTomb @((& $t $recent $realPath), 'junk')) }))
    New-NvIdxCase 'tomb: a stub over 64 KB is no stub' @((New-NvIdxStep @((New-NvIdxFile 's' 'claude' 'proj-a' (& $id 7) @('{"type":"mode","mode":"default"}', (Get-NvIdxFiller 70000)) '2026-11-30T00:00:00Z')) @{ tomb = (Get-NvIdxTomb @((& $t $recent $stubPath))) }))
    New-NvIdxCase 'tomb: a codex stub over 64 KB is no stub' @((New-NvIdxStep @((New-NvIdxFile 'xs' 'codex' '2026/11' ('rollout-2026-11-30T00-59-00-' + (Get-NvIdxId 5)) @((Get-NvIdxMeta), (Get-NvIdxFiller 70000)) '2026-11-30T00:00:00Z')) @{ tomb = (Get-NvIdxTomb @((& $t $recent $xstubPath))) }))
    New-NvIdxCase 'tomb: a stub with only an assistant line is a chat' @((New-NvIdxStep @((New-NvIdxFile 's' 'claude' 'proj-a' (& $id 7) @($asst) '2026-11-30T00:00:00Z')) @{ tomb = (Get-NvIdxTomb @((& $t $recent $stubPath))) }))
    New-NvIdxCase 'tomb: LF line ends are read, and written back with CRLF' @((New-NvIdxStep @($stub, $real) @{ tomb = (Get-NvIdxTomb @((& $t $recent $stubPath), (& $t $recent $realPath), (& $t $recent '{D}\elsewhere\kept.jsonl')) "`n") }))
    New-NvIdxCase 'tomb: a taken stub is not indexed, a second pass finds nothing more' @((New-NvIdxStep @($stub, $real) @{ tomb = (Get-NvIdxTomb @((& $t $recent $stubPath))) }), (New-NvIdxStep @()))
    New-NvIdxCase 'tomb: the stub taken before the index is read' @((New-NvIdxStep @($real) @{ tomb = (Get-NvIdxTomb @((& $t $recent $stubPath))) }), (New-NvIdxStep @($stub)))
    # no IsEmpty of theirs: the line goes, whatever the sync was asked for
    $gPath = '{D}\gemini\tmp\proj\chats\session-2026-11-01T01-00-0a1b2c01.jsonl'
    $pPath = '{D}\copilot\session-state\' + (& $id 1) + '\events.jsonl'
    $gone = '{D}\gemini\tmp\proj\chats\session-gone.jsonl'
    $noStub = Get-NvIdxTomb @((& $t $recent $gPath), (& $t $recent $pPath), (& $t $recent $gone))
    New-NvIdxCase 'tomb: a gemini or copilotcli chat that is there ends its line, whichever providers are asked' @(
        (New-NvIdxStep @($g1, $p1) @{ providers = @('gemini', 'copilotcli'); tomb = $noStub }),
        (New-NvIdxStep @() @{ tomb = $noStub }))

    # --- Get-ChatIndex over what Rust writes -----------------------------------
    $rustRows = @(
        (New-NvIdxRow 'claude' 'C:\h\.claude\projects\p-1\aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa.jsonl' @{ Size = '1234'; Mtime = '639000000012345678'; Id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa'; Title = 'Say "hi", then go'; Titled = 'renamed'; Group = 'p-1'; When = '2026-12-06T14:03:11.1234567+09:00'; First = "one$([char]0x1F)two"; Last = 'x'; Cwd = '' }),
        (New-NvIdxRow 'codex' 'C:\h\.codex\sessions\r.jsonl' @{ Size = '5'; Mtime = '639000000000000000'; Id = 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb'; Title = ($hangul + ' ' + $e); Titled = 'thread name'; Group = 'repo'; Hidden = 'True'; When = '2026-12-06T14:03:11.0000000+09:00'; Cwd = 'D:\work\repo'; NoCwd = 'True' }))
    [ordered]@{ name = 'read: what Rust writes, a bare Cwd and an empty one'; input = [ordered]@{ kind = 'read'; zone = (Get-NvIdxZone); index = [ordered]@{ bom = $true; text = ((Get-NvIdxCsv $rustRows).Replace('"x","","False"', '"x",,"False"')) } } }
    [ordered]@{ name = 'read: the mark alone'; input = [ordered]@{ kind = 'read'; zone = (Get-NvIdxZone); index = [ordered]@{ bom = $true; text = '' } } }
    [ordered]@{ name = 'read: quotes, commas, a line end and a separator inside fields'; input = [ordered]@{ kind = 'read'; zone = (Get-NvIdxZone); index = [ordered]@{ bom = $true; text = (Get-NvIdxCsv @((New-NvIdxRow 'claude' 'C:\a b\c,d.jsonl' @{ Title = "a ""b"", c`r`nd"; First = "p$([char]0x1F)$([char]0x1F)q"; Last = "$([char]0x1F)r" }))) } } }
} -Expect {
    param($In, $Name)
    $data = Enter-NvData $Name
    if ([string]$In.kind -eq 'read') {
        Write-NvIdxText $script:ChatIndexPath $In.index $data
        $script:ChatIndexStamp = $null
        $script:ChatIndexCache = $null
        return [ordered]@{ rows = (ConvertTo-NvIdxRows @(Get-ChatIndex) $data) }
    }
    $wasClaude = $script:ChatClaudeHome
    $wasCodex = $script:ChatCodexHome
    $wasGemini = $script:ChatGeminiHome
    $wasCopilot = $script:ChatCopilotCliHome
    $wasRoots = @{}
    foreach ($n in 'claude', 'codex', 'gemini', 'copilotcli') { $wasRoots[$n] = $script:ChatProviders[$n].Root }
    $script:NvIdxFiles = [ordered]@{}
    $passes = New-Object System.Collections.Generic.List[object]
    Use-NvCulture 'en-US' {
        Use-NvTimeZone ([string]$In.zone.id) {
            $script:ChatClaudeHome = Join-Path $data 'claude'
            $script:ChatCodexHome = Join-Path $data 'codex'
            $script:ChatProviders['claude'].Root = Join-Path $script:ChatClaudeHome 'projects'
            $script:ChatProviders['codex'].Root = Join-Path $script:ChatCodexHome 'sessions'
            # not made here: a case's missing home stays missing
            $script:ChatGeminiHome = Join-Path $data 'gemini'
            $script:ChatCopilotCliHome = Join-Path $data 'copilot'
            $script:ChatProviders['gemini'].Root = Join-Path $script:ChatGeminiHome 'tmp'
            $script:ChatProviders['copilotcli'].Root = Join-Path $script:ChatCopilotCliHome 'session-state'
            $null = New-Item -ItemType Directory -Path $script:ChatClaudeHome, $script:ChatCodexHome -Force
            try {
                foreach ($step in @($In.steps)) { $passes.Add((Invoke-NvIdxStep $step $data ([string]$In.now))) }
            }
            finally {
                $script:ChatClaudeHome = $wasClaude
                $script:ChatCodexHome = $wasCodex
                $script:ChatGeminiHome = $wasGemini
                $script:ChatCopilotCliHome = $wasCopilot
                foreach ($n in @($wasRoots.Keys)) { $script:ChatProviders[$n].Root = $wasRoots[$n] }
                $script:ChatGeminiRoots = $null
                $script:ChatGeminiRootsAt = 0
                $script:ChatCodexNames = $null
                $script:ChatCodexNamesAt = $null
            }
        }
    }
    return [ordered]@{ passes = $passes.ToArray() }
}
