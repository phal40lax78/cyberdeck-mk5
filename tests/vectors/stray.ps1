# tests/vectors/stray.ps1: native/vectors/stray.json - Clear-ChatqStrayFiles
# (src/queue.ps1), the sweep of the images VS Code saved into data/queue/ for
# a prompt tab that was then cancelled: a root file that is none of the
# queue's own, or a file in a folder that is no job's, that no prompt links
# to and that is a day old (by the newer of its creation and write times);
# the folders left empty and as old go too. Rust: chatq-core's stray::sweep,
# read by native/crates/chatq-core/tests/stray_vectors.rs.
#
# An input is a queue folder: queue is a list of {name, text, hex, hidden,
# created, written}. A name with a "/" after it is a folder, any other a file
# (its folders are made as needed); hex, when not empty, is the file's bytes
# (a prompt with a byte-order mark), else text is its UTF-8; created and
# written are the minutes before the pass's clock (2026-10-19 20:30:15 UTC,
# -Now) that the item's creation and write times are set to: 60 is new, 1800
# old, 1440 is exactly the 24 hours' cut. lock is the names held open with no
# sharing for the whole call; noQueue leaves the queue folder out.
#
# The answer is {removed, left}: the paths Clear-ChatqStrayFiles returned,
# and every file and folder under the queue afterwards (a folder with a "/"
# after it), both relative with "/" between names, sorted ordinally. File
# times are set first and folders' last, deepest first, since writing to a
# folder moves its own.
#
# What the vector leaves out, with the reason (stray.rs's unit tests hold it):
# - a link that attachsync::scan is unsure of, and a reparse point: Rust
#   stops the sweep or never follows it, where PowerShell 5.1 follows a
#   junction and pwsh 7 does not (SPEC M7 D1, D2).

function New-NvStrFile([string]$Name, [int]$Created, $Written = $null, [string]$Text = 'x', [string]$Hex = '', [switch]$Hidden) {
    return [ordered]@{ name = $Name; text = $Text; hex = $Hex; hidden = [bool]$Hidden; created = $Created; written = $(if ($null -eq $Written) { $Created } else { [int]$Written }) }
}

function New-NvStrDir([string]$Name, [int]$Created, $Written = $null) {
    return [ordered]@{ name = ($Name.TrimEnd('/') + '/'); text = ''; hex = ''; hidden = $false; created = $Created; written = $(if ($null -eq $Written) { $Created } else { [int]$Written }) }
}

function New-NvStrPrompt([string]$Name, [string]$Text, [string]$Encoding = 'utf8') {
    # a prompt file, old, in the bytes its encoding gives
    $u8 = New-Object System.Text.UTF8Encoding $false
    $bytes = switch ($Encoding) {
        'utf8' { $u8.GetBytes($Text) }
        'utf8bom' { [byte[]](0xEF, 0xBB, 0xBF) + $u8.GetBytes($Text) }
        'utf16le' { [byte[]](0xFF, 0xFE) + [System.Text.Encoding]::Unicode.GetBytes($Text) }
        'utf16be' { [byte[]](0xFE, 0xFF) + [System.Text.Encoding]::BigEndianUnicode.GetBytes($Text) }
        'badutf8' { $u8.GetBytes($Text.Substring(0, 3)) + [byte[]](0xC3, 0x28) + $u8.GetBytes($Text.Substring(3)) }
    }
    return New-NvStrFile $Name 1800 -Hex (ConvertTo-NvHex ([byte[]]$bytes))
}

function New-NvStrCase {
    param([Parameter(Mandatory)][string]$Name, $Queue, $Lock, [switch]$NoQueue)
    $q = @(foreach ($e in @($Queue)) { if ($null -eq $e) { continue }; if ($e -is [System.Collections.IDictionary]) { $e } else { foreach ($x in @($e)) { $x } } })
    return [ordered]@{ name = $Name; input = [ordered]@{ queue = $q; lock = @($Lock | Where-Object { $_ }); noQueue = [bool]$NoQueue } }
}

function Get-NvStrTree([string]$Root) {
    $skip = $Root.TrimEnd('\').Length + 1
    $list = New-Object System.Collections.Generic.List[string]
    foreach ($i in @(Get-ChildItem -LiteralPath $Root -Recurse -Force -EA SilentlyContinue)) {
        $rel = $i.FullName.Substring($skip).Replace('\', '/')
        $list.Add($(if ($i.PSIsContainer) { $rel + '/' } else { $rel }))
    }
    $a = [string[]]$list.ToArray()
    [Array]::Sort($a, [StringComparer]::Ordinal)
    return , $a
}

Register-NvVector -Name 'stray' -About 'Clear-ChatqStrayFiles (src/queue.ps1): the sweep of data/queue/ for images VS Code saved for a cancelled prompt tab - a root file that is none of .md, .json, .cancel and .tmp (any case), or a file in a folder that is no job''s (not named as a job id, no <name>.json beside it), that no root prompt links to and whose newer of creation and write times is before the cut (24 hours before -Now); a folder that was old before the sweep goes once empty, deepest first; a prompt that cannot be read stops the sweep. input: queue ({name, text, hex, hidden, created, written}: a name with a slash after it is a folder; created and written are minutes before 2026-10-19T20:30:15Z), lock (names held open with no sharing), noQueue. expect: {removed, left}: the paths removed and every path left, relative, a folder with a slash after it, sorted ordinally. Rust: stray::sweep' -Cases {
    $smile = [char]::ConvertFromUtf32(0x1F600)
    $hangul = U '\ud55c\uae00'
    $arabic = U '\u0662\u0660\u0662\u0666\u0661\u0660\u0661\u0669-\u0662\u0660\u0663\u0660\u0661\u0665-x'

    New-NvStrCase 'no queue folder' -NoQueue
    New-NvStrCase 'an empty queue folder'

    # --- root files ----------------------------------------------------------------
    New-NvStrCase 'an old attachment goes, a new one stays' -Queue @((New-NvStrFile 'old.png' 1800), (New-NvStrFile 'new.png' 60))
    New-NvStrCase 'the cut: exactly 24 hours stays, a minute more goes' -Queue @((New-NvStrFile 'edge.png' 1440), (New-NvStrFile 'past.png' 1441))
    New-NvStrCase 'the newer of creation and write times: written new' -Queue @((New-NvStrFile 'a.png' 1800 60))
    New-NvStrCase 'the newer of creation and write times: created new' -Queue @((New-NvStrFile 'a.png' 60 1800))
    New-NvStrCase 'both times old' -Queue @((New-NvStrFile 'a.png' 1800 2000))
    New-NvStrCase 'the queue''s own files are never taken, in any case' -Queue @(
        (New-NvStrFile 'a.md' 1800), (New-NvStrFile 'b.json' 1800), (New-NvStrFile 'c.cancel' 1800), (New-NvStrFile 'd.tmp' 1800),
        (New-NvStrFile 'E.MD' 1800), (New-NvStrFile 'F.Json' 1800), (New-NvStrFile 'G.CANCEL' 1800), (New-NvStrFile 'H.Tmp' 1800))
    New-NvStrCase 'names that only look like the queue''s own are taken' -Queue @(
        (New-NvStrFile 'a.md.png' 1800), (New-NvStrFile 'b.mdx' 1800), (New-NvStrFile 'c.json.bak' 1800), (New-NvStrFile 'd.tmp.png' 1800), (New-NvStrFile 'noext' 1800),
        (New-NvStrFile 'dot.' 1800), (New-NvStrFile 'UP.PNG' 1800), (New-NvStrFile '.png' 1800), (New-NvStrFile 'e.cancelled' 1800))
    New-NvStrCase 'a name in Hangul, with an astral character and a space' -Queue @((New-NvStrFile "$hangul.png" 1800), (New-NvStrFile "a $smile b.png" 1800))
    New-NvStrCase 'a hidden old file at the root goes' -Queue @((New-NvStrFile 'h.png' 1800 -Hidden), (New-NvStrFile 'k.png' 60 -Hidden))

    # --- links -----------------------------------------------------------------------
    New-NvStrCase 'a linked attachment stays, an unlinked one goes' -Queue @((New-NvStrFile 'shot.png' 1800), (New-NvStrFile 'other.png' 1800), (New-NvStrPrompt 'p.md' 'see ![a](shot.png) now'))
    New-NvStrCase 'a link in capitals' -Queue @((New-NvStrFile 'shot.png' 1800), (New-NvStrFile 'other.png' 1800), (New-NvStrPrompt 'p.md' '![a](SHOT.PNG)'))
    New-NvStrCase 'a link with an escaped space, and one with angle brackets' -Queue @((New-NvStrFile 'my shot.png' 1800), (New-NvStrFile 'my pic.png' 1800), (New-NvStrFile 'other.png' 1800), (New-NvStrPrompt 'p.md' '![a](my%20shot.png) [b](<my pic.png>)'))
    New-NvStrCase 'a link with ./ and a title' -Queue @((New-NvStrFile 'shot.png' 1800), (New-NvStrPrompt 'p.md' '![a](./shot.png "the shot")'))
    New-NvStrCase 'a link to a name in Hangul' -Queue @((New-NvStrFile "$hangul.png" 1800), (New-NvStrFile 'other.png' 1800), (New-NvStrPrompt 'p.md' "![a]($hangul.png)"))
    New-NvStrCase 'a link to a file that is not there changes nothing' -Queue @((New-NvStrFile 'other.png' 1800), (New-NvStrPrompt 'p.md' '![a](gone.png)'))
    New-NvStrCase 'two prompts, each with a link' -Queue @((New-NvStrFile 'a.png' 1800), (New-NvStrFile 'b.png' 1800), (New-NvStrFile 'c.png' 1800), (New-NvStrPrompt 'p1.md' '![a](a.png)'), (New-NvStrPrompt 'P2.MD' '![b](b.png)'))
    New-NvStrCase 'a link in a file that is not a root .md is no link' -Queue @((New-NvStrFile 'a.png' 1800), (New-NvStrFile 'n.txt' 1800 -Text '![a](a.png)'), (New-NvStrFile 'j.json' 1800 -Text '![a](a.png)'))
    New-NvStrCase 'a hidden prompt is not read' -Queue @((New-NvStrFile 'a.png' 1800), (New-NvStrFile 'p.md' 1800 -Text '![a](a.png)' -Hidden))

    # --- prompts in other encodings ----------------------------------------------------
    New-NvStrCase 'a prompt with a UTF-8 byte-order mark' -Queue @((New-NvStrFile 'a.png' 1800), (New-NvStrFile 'b.png' 1800), (New-NvStrPrompt 'p.md' '![a](a.png)' 'utf8bom'))
    New-NvStrCase 'a UTF-16 LE prompt' -Queue @((New-NvStrFile 'a.png' 1800), (New-NvStrFile 'b.png' 1800), (New-NvStrPrompt 'p.md' '![a](a.png)' 'utf16le'))
    New-NvStrCase 'a UTF-16 BE prompt' -Queue @((New-NvStrFile 'a.png' 1800), (New-NvStrFile 'b.png' 1800), (New-NvStrPrompt 'p.md' '![a](a.png)' 'utf16be'))
    New-NvStrCase 'a prompt with invalid UTF-8' -Queue @((New-NvStrFile 'a.png' 1800), (New-NvStrFile 'b.png' 1800), (New-NvStrPrompt 'p.md' 'xy ![a](a.png)' 'badutf8'))

    # --- a prompt that cannot be read -----------------------------------------------------
    New-NvStrCase 'a prompt held open stops the sweep: nothing goes' -Queue @((New-NvStrFile 'a.png' 1800), (New-NvStrFile 'p.md' 1800 -Text '![a](a.png)'), (New-NvStrFile 'q.md' 1800 -Text 'no link')) -Lock @('p.md')

    # --- folders: a job's, and not --------------------------------------------------------
    New-NvStrCase 'a folder named as a job id is its job''s, whole' -Queue @((New-NvStrDir '20261019-203015-0c0c' 1800), (New-NvStrFile '20261019-203015-0c0c/a.png' 1800))
    New-NvStrCase 'a folder with a .json beside it is its job''s' -Queue @((New-NvStrDir 'proj' 1800), (New-NvStrFile 'proj/a.png' 1800), (New-NvStrFile 'proj.json' 60))
    New-NvStrCase 'a folder with a .json of other case beside it' -Queue @((New-NvStrDir 'proj' 1800), (New-NvStrFile 'proj/a.png' 1800), (New-NvStrFile 'PROJ.JSON' 60))
    New-NvStrCase 'a folder with a file of that name but another extension beside it' -Queue @((New-NvStrDir 'proj' 1800), (New-NvStrFile 'proj/a.png' 1800), (New-NvStrFile 'proj.md' 60))
    New-NvStrCase 'a folder named with Arabic-Indic digits is a job id' -Queue @((New-NvStrDir $arabic 1800), (New-NvStrFile "$arabic/a.png" 1800))
    New-NvStrCase 'a folder that is a job id with no more after it is not' -Queue @((New-NvStrDir '20261019-203015' 1800), (New-NvStrFile '20261019-203015/a.png' 1800))
    New-NvStrCase 'a folder of seven digits is not a job id' -Queue @((New-NvStrDir '2026101-203015-x' 1800), (New-NvStrFile '2026101-203015-x/a.png' 1800))
    New-NvStrCase 'a job id inside an orphan folder is no job''s' -Queue @((New-NvStrDir 'paste1' 1800), (New-NvStrDir 'paste1/20261019-203015-0c0c' 1800), (New-NvStrFile 'paste1/20261019-203015-0c0c/a.png' 1800))

    # --- orphan folders --------------------------------------------------------------------
    New-NvStrCase 'an old empty folder goes' -Queue @((New-NvStrDir 'paste1' 1800))
    New-NvStrCase 'a new empty folder stays' -Queue @((New-NvStrDir 'paste1' 60))
    New-NvStrCase 'an old folder with old files goes with them' -Queue @((New-NvStrDir 'paste1' 1800), (New-NvStrFile 'paste1/a.png' 1800), (New-NvStrFile 'paste1/b.png' 1800))
    New-NvStrCase 'an old folder with an old file and a new one: the folder stays' -Queue @((New-NvStrDir 'paste1' 1800), (New-NvStrFile 'paste1/a.png' 1800), (New-NvStrFile 'paste1/b.png' 60))
    New-NvStrCase 'a new folder with an old file: the file goes, the folder stays' -Queue @((New-NvStrDir 'paste1' 60), (New-NvStrFile 'paste1/a.png' 1800))
    New-NvStrCase 'a folder old only by its creation time stays' -Queue @((New-NvStrDir 'paste1' 1800 60), (New-NvStrFile 'paste1/a.png' 1800))
    New-NvStrCase 'hidden files in an orphan folder' -Queue @((New-NvStrDir 'paste1' 1800), (New-NvStrFile 'paste1/h.png' 1800 -Hidden), (New-NvStrFile 'paste1/k.png' 60 -Hidden))
    New-NvStrCase 'a hidden old file only: it goes, the folder with it' -Queue @((New-NvStrDir 'paste1' 1800), (New-NvStrFile 'paste1/h.png' 1800 -Hidden))
    New-NvStrCase 'a queue''s own name inside an orphan folder is taken' -Queue @((New-NvStrDir 'paste1' 1800), (New-NvStrFile 'paste1/a.md' 1800), (New-NvStrFile 'paste1/b.json' 1800), (New-NvStrFile 'paste1/c.tmp' 1800))
    New-NvStrCase 'a link into an orphan folder keeps its file and the folder' -Queue @((New-NvStrDir 'paste1' 1800), (New-NvStrFile 'paste1/image.png' 1800), (New-NvStrFile 'paste1/other.png' 1800), (New-NvStrPrompt 'p.md' '![a](paste1/image.png)'))
    New-NvStrCase 'a link into an orphan folder, by a backslash and capitals' -Queue @((New-NvStrDir 'paste1' 1800), (New-NvStrFile 'paste1/image.png' 1800), (New-NvStrPrompt 'p.md' '![a](PASTE1\Image.PNG)'))
    New-NvStrCase 'a link into a folder of a job is no matter: it is skipped' -Queue @((New-NvStrDir '20261019-203015-0c0c' 1800), (New-NvStrFile '20261019-203015-0c0c/a.png' 1800), (New-NvStrPrompt 'p.md' '![a](20261019-203015-0c0c/a.png)'))

    # --- nested folders -----------------------------------------------------------------------
    New-NvStrCase 'nested old folders go, deepest first' -Queue @((New-NvStrDir 'a' 1800), (New-NvStrDir 'a/b' 1800), (New-NvStrDir 'a/b/c' 1800), (New-NvStrFile 'a/b/c/f.png' 1800))
    New-NvStrCase 'a new folder inside an old one keeps both' -Queue @((New-NvStrDir 'a' 1800), (New-NvStrDir 'a/b' 60), (New-NvStrFile 'a/b/f.png' 60))
    New-NvStrCase 'an old folder inside a new one goes, the new one stays empty' -Queue @((New-NvStrDir 'a' 60), (New-NvStrDir 'a/b' 1800), (New-NvStrFile 'a/b/f.png' 1800))
    New-NvStrCase 'an old folder inside a new one with a linked file stays' -Queue @((New-NvStrDir 'a' 60), (New-NvStrDir 'a/b' 1800), (New-NvStrFile 'a/b/f.png' 1800), (New-NvStrFile 'a/g.png' 1800), (New-NvStrPrompt 'p.md' '![x](a/b/f.png)'))
    New-NvStrCase 'siblings of different depth' -Queue @((New-NvStrDir 'a' 1800), (New-NvStrDir 'a/b' 1800), (New-NvStrFile 'a/b/f.png' 1800), (New-NvStrDir 'a/c' 1800), (New-NvStrFile 'a/c/g.png' 60), (New-NvStrDir 'z' 1800))
    New-NvStrCase 'a folder emptied of old folders but kept by a new file' -Queue @((New-NvStrDir 'a' 1800), (New-NvStrDir 'a/b' 1800), (New-NvStrFile 'a/b/f.png' 1800), (New-NvStrFile 'a/new.png' 60))
    New-NvStrCase 'two orphan folders, one linked into' -Queue @((New-NvStrDir 'p1' 1800), (New-NvStrFile 'p1/a.png' 1800), (New-NvStrDir 'p2' 1800), (New-NvStrFile 'p2/b.png' 1800), (New-NvStrPrompt 'p.md' '![x](p2/b.png)'))
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    $q = $script:ChatqQueueDir
    if (-not $In.noQueue) { $null = New-Item -ItemType Directory -Path $q -Force }
    $now = [datetime]::Parse('2026-10-19T20:30:15.0000000Z', $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)
    $entries = @($In.queue)
    $hidden = @()
    foreach ($e in $entries) {
        $p = Join-Path $q (([string]$e.name).TrimEnd('/').Replace('/', '\'))
        if (([string]$e.name).EndsWith('/')) { $null = New-Item -ItemType Directory -Path $p -Force; continue }
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
        $bytes = if ([string]$e.hex) { ConvertFrom-NvHex ([string]$e.hex) } else { [byte[]]$script:NvUtf8.GetBytes([string]$e.text) }
        [IO.File]::WriteAllBytes($p, $bytes)
    }
    # times: files first, then folders, deepest first; a folder's moves with what is put in it
    foreach ($e in @($entries | Where-Object { -not ([string]$_.name).EndsWith('/') })) {
        $p = Join-Path $q (([string]$e.name).Replace('/', '\'))
        [IO.File]::SetCreationTimeUtc($p, $now.AddMinutes(-[int]$e.created))
        [IO.File]::SetLastWriteTimeUtc($p, $now.AddMinutes(-[int]$e.written))
        if ($e.hidden) { $hidden += $p }
    }
    foreach ($e in @($entries | Where-Object { ([string]$_.name).EndsWith('/') } | Sort-Object { ([string]$_.name).Length } -Descending)) {
        $p = Join-Path $q (([string]$e.name).TrimEnd('/').Replace('/', '\'))
        [IO.Directory]::SetCreationTimeUtc($p, $now.AddMinutes(-[int]$e.created))
        [IO.Directory]::SetLastWriteTimeUtc($p, $now.AddMinutes(-[int]$e.written))
    }
    foreach ($p in $hidden) { [IO.File]::SetAttributes($p, [IO.FileAttributes]::Hidden) }
    $held = @()
    $gone = @()
    try {
        foreach ($l in @($In.lock)) { $held += , [IO.File]::Open((Join-Path $q ([string]$l).Replace('/', '\')), 'Open', 'Read', 'None') }
        $gone = @(Clear-ChatqStrayFiles -Now $now)
    }
    finally { foreach ($h in $held) { $h.Dispose() } }
    $skip = $q.TrimEnd('\').Length + 1
    $removed = [string[]]@($gone | ForEach-Object { ([string]$_).Substring($skip).Replace('\', '/') })
    [Array]::Sort($removed, [StringComparer]::Ordinal)
    $left = if (Test-Path -LiteralPath $q) { Get-NvStrTree $q } else { , [string[]]@() }
    return [ordered]@{ removed = @($removed); left = @($left) }
}
