# tests/vectors/overlay-recent.ps1: native/vectors/overlay-recent.json, the
# overlay's Recent list (native/overlay/collect/src/recent.rs). Six kinds of
# case, each in a zone (input.zone: its Windows id, and the offsets the Rust
# runner reads it by):
#
# - item: Read-ChatOverlayRecentItem of one transcript written from
#   input.files - {id, cwd, title, mtimeMs, activeAt} or null.
# - build: Update-ChatOverlayRecent over a Claude home of input.files, pass
#   by pass (input.passes: the pass's now, skip ids, overlay.recent, the
#   folders there, files touched or removed first); per pass the rows of
#   Recent and RecentMore, the transcripts read and listings taken, whether
#   the slice cut it, the folders kept, and the error a throw gives.
# - age: Get-ChatAge of now less input.ageSeconds ([datetime]::Now is not
#   the vectors' to pin, so ages sit far from the thresholds).
# - project: Split-Path ($cwd.TrimEnd('\', '/')) -Leaf, or its throw.
# - network: Test-ChatOverlayNetworkPath and Test-ChatOverlayFolder of
#   input.path, with the drive and folder seams input gives.
#
# A file is lines joined by input eol (LF, or CRLF), with a final one, after
# a BOM when input.bom; a line is a string or a recipe {head, repeat, count,
# tail}. Times are UTC stamps; answers hold epoch ms.

function Get-NvOverlayRecentKst { [ordered]@{ id = 'Korea Standard Time'; utcOffsetMinutes = 540 } }
function Get-NvOverlayRecentPacific { [ordered]@{ id = 'Pacific Standard Time'; change = '2026-11-01T09:00:00Z'; before = -420; after = -480 } }

function Get-NvOverlayRecentUser([string]$Text, [string]$Extra = '', [string]$Cwd = 'D:\\work\\proj') {
    '{"type":"user"' + $Extra + ',"cwd":"' + $Cwd + '","message":{"role":"user","content":"' + $Text + '"}}'
}
function Get-NvOverlayRecentReply([string]$Extra = '') { '{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"done"}]}' + $Extra + '}' }
function Get-NvOverlayRecentAi([string]$Text) { '{"type":"ai-title","aiTitle":"' + $Text + '","sessionId":"x"}' }
function Get-NvOverlayRecentRename([string]$Text) { '{"type":"custom-title","customTitle":"' + $Text + '","sessionId":"x"}' }
function Get-NvOverlayRecentStamp([string]$At) { ',"timestamp":"' + $At + '"' }

function New-NvOverlayRecentFile([string]$Id, $Lines, [string]$Mtime, $Extra) {
    $f = [ordered]@{ id = $Id; lines = @($Lines); mtime = $Mtime }
    if ($Extra) { foreach ($k in $Extra.Keys) { $f[$k] = $Extra[$k] } }
    return $f
}

function Get-NvOverlayRecentId([int]$N) { '0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c{0:x4}' -f $N }

function Get-NvOverlayRecentLine($L) {
    if ($L -is [string]) { return $L }
    return ([string]$L.head) + ([string]$L.repeat * [int]$L.count) + ([string]$L.tail)
}

function Write-NvOverlayRecentFiles([string]$Projects, $Files) {
    $utf8 = New-Object System.Text.UTF8Encoding $false
    foreach ($f in @($Files)) {
        $dirName = if ($f.PSObject.Properties['dir']) { [string]$f.dir } else { 'D--work-proj' }
        $dir = Join-Path $Projects $dirName
        $null = New-Item -ItemType Directory -Path $dir -Force
        $name = if ($f.PSObject.Properties['name']) { [string]$f.name } else { "$($f.id).jsonl" }
        $p = Join-Path $dir $name
        $eol = if ($f.PSObject.Properties['eol']) { [string]$f.eol } else { "`n" }
        $text = if (@($f.lines).Count) { (@(@($f.lines) | ForEach-Object { Get-NvOverlayRecentLine $_ }) -join $eol) + $eol } else { "" }
        $bytes = $utf8.GetBytes($text)
        if ($f.PSObject.Properties['bom'] -and $f.bom) { $bytes = [byte[]](@(0xEF, 0xBB, 0xBF) + $bytes) }
        [IO.File]::WriteAllBytes($p, $bytes)
        [IO.File]::SetLastWriteTimeUtc($p, [datetime]::Parse([string]$f.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
        if ($f.PSObject.Properties['sidecar']) {
            $sd = Join-Path $dir ([string]$f.id)
            $null = New-Item -ItemType Directory -Path $sd -Force
            [IO.File]::WriteAllText((Join-Path $sd 'custom-title.json'), [string]$f.sidecar, $utf8)
        }
    }
}

function Get-NvOverlayRecentPath([string]$Projects, $F) {
    $dirName = if ($F.PSObject.Properties['dir']) { [string]$F.dir } else { 'D--work-proj' }
    $name = if ($F.PSObject.Properties['name']) { [string]$F.name } else { "$($F.id).jsonl" }
    return (Join-Path (Join-Path $Projects $dirName) $name)
}

function ConvertTo-NvOverlayRecentRows($Rows) {
    # a title cut inside a surrogate pair goes as UTF-16 units (titleUnits)
    return , @(@($Rows) | Where-Object { $_ } | ForEach-Object {
            $r = [ordered]@{ key = [string]$_.key; kind = [string]$_.kind; provider = [string]$_.provider; status = [string]$_.status
                project = [string]$_.project; title = [string]$_.title; sessionId = [string]$_.sessionId; cwd = [string]$_.cwd
                stateText = [string]$_.stateText; since = [int64]$_.since }
            if ($r.title -match '[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]') { $r.Remove('title'); $r['titleUnits'] = ConvertTo-NvUnits ([string]$_.title) }
            $r
        })
}

Register-NvVector -Name 'overlay-recent' -About "The overlay's Recent list: Read-ChatOverlayRecentItem of one transcript, Update-ChatOverlayRecent over a Claude home pass by pass (rows, reads, listings, slice cuts, folders, errors), Get-ChatAge, the project leaf (Split-Path -Leaf), and Test-ChatOverlayNetworkPath / Test-ChatOverlayFolder" -Cases {
    $kst = Get-NvOverlayRecentKst
    $pac = Get-NvOverlayRecentPacific
    $m0 = '2026-10-20T01:00:00Z'
    $id = Get-NvOverlayRecentId 1
    $u = { param($t, $x = '', $c = 'D:\\work\\proj') Get-NvOverlayRecentUser $t $x $c }
    $a = { param($x = '') Get-NvOverlayRecentReply $x }
    $ai = { param($t) Get-NvOverlayRecentAi $t }
    $rn = { param($t) Get-NvOverlayRecentRename $t }
    $st = { param($t) Get-NvOverlayRecentStamp $t }
    $item = { param($n, $lines, $extra, $zone = $kst, $mtime = $m0)
        [ordered]@{ name = "item $n"; input = [ordered]@{ kind = 'item'; zone = $zone; files = @(New-NvOverlayRecentFile $id $lines $mtime $extra) } } }

    # --- one transcript ---------------------------------------------------
    & $item 'plain: Claude''s title and the last stamp' @((& $u 'hello world' (& $st '2026-10-19T10:00:00.123Z')), (& $a), (& $ai 'Claude title'))
    & $item 'a side chat on line 1' @((& $u 'side ask' ',"isSidechain":true'), (& $a))
    & $item 'a side chat, in capitals' @((& $u 'side ask' ',"ISSIDECHAIN":TRUE'), (& $a))
    & $item 'isSidechain on line 2 only' @((& $u 'main ask'), (& $u 'later' ',"isSidechain":true'), (& $a))
    & $item 'empty: 64 KB with no user or assistant record' @((& $ai 'A ghost'), '{"type":"mode","mode":"default","cwd":"D:\\work\\proj"}')
    & $item 'no user or assistant record, but past 64 KB' @('{"type":"mode","cwd":"D:\\work\\proj"}', [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = 70000; tail = '"}' }, (& $ai 'Big ghost'))
    & $item 'no cwd' @('{"type":"user","message":{"role":"user","content":"no folder"}}', (& $a))
    & $item 'the first cwd empty, a later one taken' @((& $u 'one' '' ''), (& $u 'two' '' 'D:\\later'), (& $a))
    & $item 'an escaped cwd' @((& $u 'caf' '' 'D:\\caf\u00e9\\x\"y'), (& $a))
    & $item 'a cwd spaced round its colon' @(('{"type":"user","cwd" :  "E:\\spaced","message":{"role":"user","content":"spaced"}}'), (& $a))
    & $item 'an unescaped cwd' @((& $u 'plain' '' '/Users/me/proj'), (& $a))
    & $item 'a rename beats Claude''s title' @((& $u 'ask'), (& $a), (& $ai 'Auto'), (& $rn 'Renamed'))
    & $item 'the sidecar beats Claude''s title' @((& $u 'ask'), (& $a), (& $ai 'Auto')) ([ordered]@{ sidecar = '{"customTitle":"From the panel"}' })
    & $item 'a rename record beats the sidecar' @((& $u 'ask'), (& $rn 'Record'), (& $a)) ([ordered]@{ sidecar = '{"customTitle":"Sidecar"}' })
    & $item 'a sidecar of spaces' @((& $u 'ask'), (& $a), (& $ai 'Auto')) ([ordered]@{ sidecar = '{"customTitle":"   "}' })
    & $item 'a sidecar that does not parse' @((& $u 'ask'), (& $a), (& $ai 'Auto')) ([ordered]@{ sidecar = '{"customTitle":' })
    & $item 'a sidecar list' @((& $u 'ask'), (& $a)) ([ordered]@{ sidecar = '[{"customTitle":"one"},{"customTitle":"two"}]' })
    & $item 'a sidecar number and a bool' @((& $u 'ask'), (& $a)) ([ordered]@{ sidecar = '{"customTitle":5,"x":true}' })
    & $item 'a sidecar bool' @((& $u 'ask'), (& $a)) ([ordered]@{ sidecar = '{"CUSTOMTITLE":true}' })
    & $item 'no title: the first real prompt past the noise' @((& $u '<command-name>/clear</command-name>'), (& $u 'Caveat: the messages below'), (& $u '[request interrupted by user]'), (& $u '  the real   ask  '), (& $a))
    & $item 'four noise lines: no prompt' @((& $u '<a>'), (& $u '<b>'), (& $u '<c>'), (& $u '<d>'), (& $u 'too late'), (& $a))
    # the session /clear starts: caveat (meta), the command, its empty stdout
    $clearLines = @((& $u '<local-command-caveat>Caveat: the messages below were generated by the user</local-command-caveat>' ',"isMeta":true'), (& $u '<command-name>/clear</command-name>'), (& $u '<local-command-stdout></local-command-stdout>'))
    & $item 'a /clear only: not listed' $clearLines
    & $item 'a /clear then a real prompt: listed with that title' @($clearLines + @((& $u 'fix the build'), (& $a)))
    & $item 'a real chat with a /clear inside it: still listed' @((& $u 'the first ask'), (& $a), (& $u '<command-name>/clear</command-name>'), (& $u '<local-command-stdout></local-command-stdout>'))
    & $item 'tool results, meta lines and reminders not counted' @(
        '{"type":"user","cwd":"D:\\w","message":{"role":"user","content":[{"type":"tool_result","content":"x"}]}}',
        (& $u 'meta' ',"isMeta":true'), (& $u '<system-reminder>r</system-reminder>'), (& $u 'x' '' 'D:\\w'), (& $u 'y'), (& $u 'z'), (& $u 'the fourth'), (& $a))
    & $item 'content as parts' @(('{"type":"user","cwd":"D:\\w","message":{"role":"user","content":[{"type":"text","text":"part one"},{"type":"image"},{"type":"TEXT","text":"two"}]}}'), (& $a))
    & $item 'parts with a text missing' @(('{"type":"user","cwd":"D:\\w","message":{"role":"user","content":[{"type":"text"},{"type":"text","text":"b"},{"type":"text","text":["c","d"]}]}}'), (& $a))
    & $item 'a type in capitals' @(('{"type":"USER","cwd":"D:\\w","message":{"role":"user","content":"shouted"}}'), (& $a))
    & $item 'the newest title empty, the one before taken' @((& $u 'ask'), (& $ai 'Older'), (& $a), (& $ai '  '))
    & $item 'two empty titles: no more tries' @((& $u 'ask'), (& $ai 'Oldest'), (& $ai ''), (& $a), (& $ai ''))
    & $item 'a title past 256 KB back' @((& $u 'early ask'), (& $ai 'Far back'), [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = 270000; tail = '"}' }, (& $a))
    & $item 'a last line past 256 KB' @((& $u 'ask' (& $st '2026-10-19T10:00:00Z')), (& $ai 'Hidden'), [ordered]@{ head = '{"type":"progress","data":"'; repeat = 'y'; count = 300000; tail = '"}' })
    & $item 'a title with runs of space' @((& $u 'ask'), (& $a), (& $ai 'a\n\t b   c '))
    & $item 'a title line with names differing by case' @((& $u 'ask'), (& $ai 'Before'), (& $a), ('{"type":"ai-title","aiTitle":"a","AITITLE":"b"}'))
    & $item 'a title line as a list' @((& $u 'ask'), (& $ai 'Before'), (& $a), ('[{"type":"ai-title","aiTitle":"listed"}]'))
    & $item 'a Hangul title' @((& $u 'ask'), (& $a), (& $ai ([regex]::Unescape('\uD55C\uAE00 \uC81C\uBAA9'))))
    & $item 'a title that reads as a date' @((& $u 'ask'), (& $a), (& $ai '2026-01-02T03:04:05Z'))
    & $item 'a prompt that reads as a date' @((& $u '2026-01-02T03:04:05'), (& $a))
    & $item 'stamps: an offset' @((& $u 'ask' (& $st '2026-10-19T19:00:00+09:00')), (& $a))
    & $item 'stamps: no zone' @((& $u 'ask' (& $st '2026-10-19T10:00:00')), (& $a))
    & $item 'stamps: seven digits' @((& $u 'ask' (& $st '2026-10-19T10:00:00.1234567Z')), (& $a))
    & $item 'stamps: the last does not parse' @((& $u 'ask' (& $st '2026-10-19T10:00:00Z')), (& $a (& $st 'yesterday')))
    & $item 'stamps: an offset past 14 hours' @((& $u 'ask' (& $st '2026-10-19T10:00:00Z')), (& $a (& $st '2026-10-19T10:00:00+15:00')))
    & $item 'stamps: a number is no stamp' @((& $u 'ask' (& $st '2026-10-19T10:00:00Z')), (& $a ',"timestamp":12345'))
    & $item 'stamps: one in a nested object counts' @((& $u 'ask' (& $st '2026-10-19T10:00:00Z')), (& $a ',"toolUseResult":{"timestamp":"2026-10-19T11:00:00Z"}'))
    & $item 'stamps: spaced' @((& $u 'ask' ',"timestamp" : "2026-10-19T12:00:00Z"'), (& $a))
    & $item 'stamps: a date only' @((& $u 'ask' (& $st '2026-10-19')), (& $a))
    & $item 'a BOM before a user line' @((& $u 'bom ask'), (& $a)) ([ordered]@{ bom = $true })
    & $item 'a BOM before Claude''s title' @((& $ai 'Bom title'), (& $u 'ask'), (& $a)) ([ordered]@{ bom = $true })
    & $item 'CRLF with a title' @((& $u 'crlf ask'), (& $a), (& $ai 'CRLF title')) ([ordered]@{ eol = "`r`n" })
    & $item 'CRLF with no title' @((& $u 'crlf ask'), (& $a)) ([ordered]@{ eol = "`r`n" })
    & $item 'CRLF, a side chat on line 2' @((& $u 'crlf ask'), (& $u 'side' ',"isSidechain":true'), (& $a)) ([ordered]@{ eol = "`r`n" })
    & $item 'one line, no title' @(, (& $u 'only line')) ([ordered]@{ eol = "`r`n" })
    & $item 'the Pacific fall-back hour' @((& $u 'ask' (& $st '2026-11-01T08:30:00Z')), (& $a)) $null $pac '2026-11-01T08:45:00Z'
    & $item 'the Pacific, outside the hour' @((& $u 'ask' (& $st '2026-11-01T10:30:00Z')), (& $a)) $null $pac '2026-11-01T07:45:00Z'
    & $item 'an empty file' @() $null

    # --- builds -----------------------------------------------------------
    $now0 = '2026-10-20T03:00:00Z'
    $mins = { param($k) ([datetime]::Parse('2026-10-20T03:00:00Z', $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)).AddMinutes(-$k).ToString('yyyy-MM-ddTHH:mm:ssZ', $script:NvInv) }
    $secs = { param($k) ([datetime]::Parse('2026-10-20T03:00:00Z', $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind)).AddSeconds($k).ToString('yyyy-MM-ddTHH:mm:ssZ', $script:NvInv) }
    $chat = { param($n, $minsAgo, $saidAgo = $null, $cwd = 'D:\\work\\proj', $title = $null, $extra = $null)
        $lines = @((& $u "ask $n" $(if ($null -ne $saidAgo) { & $st (& $mins $saidAgo) } else { '' }) $cwd), (& $a))
        if ($title) { $lines += (& $ai $title) }
        New-NvOverlayRecentFile (Get-NvOverlayRecentId $n) $lines (& $mins $minsAgo) $extra }
    $build = { param($n, $files, $passes, $o)
        $in = [ordered]@{ kind = 'build'; zone = $kst; recent = 5; pool = $false; whole = $false; slice = 60000; folders = @('D:\work\proj'); net = @(); files = @($files); passes = @($passes) }
        if ($o) { foreach ($k in $o.Keys) { $in[$k] = $o[$k] } }
        [ordered]@{ name = "build $n"; input = $in } }
    $pass = { param($at, $o) $p = [ordered]@{ now = $at; skip = @() }; if ($o) { foreach ($k in $o.Keys) { $p[$k] = $o[$k] } }; $p }
    $one = @(& $pass $now0)

    & $build 'what it last said beats the write time' @((& $chat 1 1 300), (& $chat 2 2 5), (& $chat 3 3)) $one
    $six = @((& $chat 1 1 600), (& $chat 2 2 500), (& $chat 3 3 400), (& $chat 4 4 300), (& $chat 5 5 200), (& $chat 6 6 2))
    & $build 'the pool picks by what was said' $six $one ([ordered]@{ recent = 2; pool = $true })
    & $build 'without the pool, the newest written first' $six $one ([ordered]@{ recent = 2 })
    & $build 'overlay.recent 0: nothing read' $six $one ([ordered]@{ recent = 0 })
    & $build 'overlay.recent 0 with the pool' $six $one ([ordered]@{ recent = 0; pool = $true })
    & $build 'overlay.recent -1' $six $one ([ordered]@{ recent = -1 })
    & $build 'a skip id in other case' @((& $chat 1 1), (& $chat 2 2)) @(& $pass $now0 ([ordered]@{ skip = @((Get-NvOverlayRecentId 1).ToUpperInvariant(), '') }))
    $grow = [ordered]@{ id = (Get-NvOverlayRecentId 2); add = @((& $ai 'Grown title')); mtime = (& $secs 50) }
    & $build 'built once a minute; listed again a minute on, or when the skip changes' @((& $chat 1 1), (& $chat 2 2), (& $chat 3 3)) @(
        (& $pass $now0), (& $pass (& $secs 30)), (& $pass (& $secs 61)), (& $pass (& $secs 65) ([ordered]@{ skip = @((Get-NvOverlayRecentId 3)) })),
        (& $pass (& $secs 70) ([ordered]@{ skip = @((Get-NvOverlayRecentId 3)); touch = @($grow) })),
        (& $pass (& $secs 126) ([ordered]@{ skip = @((Get-NvOverlayRecentId 3)) })), (& $pass (& $secs 200) ([ordered]@{ skip = @((Get-NvOverlayRecentId 3)) })))
    & $build 'the pool split again as the count changes, nothing read' $six @(
        (& $pass $now0 ([ordered]@{ recent = 2 })), (& $pass (& $secs 10) ([ordered]@{ recent = 4 })), (& $pass (& $secs 20) ([ordered]@{ recent = 0 })), (& $pass (& $secs 30) ([ordered]@{ recent = 9 }))) ([ordered]@{ pool = $true })
    & $build 'a slice spent at once: one read a pass, from one listing' @((& $chat 1 1), (& $chat 2 2), (& $chat 3 3), (& $chat 4 4)) @(
        (& $pass $now0), (& $pass (& $secs 2)), (& $pass (& $secs 4) ([ordered]@{ touch = @([ordered]@{ id = (Get-NvOverlayRecentId 1); add = @((& $ai 'Moved')); mtime = (& $secs 3) }) })),
        (& $pass (& $secs 6)), (& $pass (& $secs 8)), (& $pass (& $secs 70)), (& $pass (& $secs 72)), (& $pass (& $secs 74))) ([ordered]@{ slice = -1 })
    $gone = [ordered]@{ folders = @() }
    & $build 'a folder asked once in three minutes; gone, then back' @((& $chat 1 1 $null 'D:\\a'), (& $chat 2 2 $null 'D:\\b')) @(
        (& $pass $now0 ([ordered]@{ folders = @('D:\a', 'D:\b') })), (& $pass (& $secs 179) $gone), (& $pass (& $secs 240) $gone),
        (& $pass (& $secs 300) ([ordered]@{ folders = @('d:\A', 'D:\b') })), (& $pass (& $secs 421) ([ordered]@{ folders = @('d:\A', 'D:\b') })),
        (& $pass (& $secs 200) ([ordered]@{ folders = @('D:\a'); skip = @('x') })), (& $pass (& $secs 900) ([ordered]@{ folders = @('D:\a', 'D:\b'); skip = @((Get-NvOverlayRecentId 2)) })),
        (& $pass (& $secs 1300) ([ordered]@{ folders = @('D:\a', 'D:\b'); skip = @((Get-NvOverlayRecentId 2), 'y') })))
    & $build 'folders on another machine never asked' @((& $chat 1 1 $null '\\\\nas\\share\\p'), (& $chat 2 2 $null '//nas/share/q'), (& $chat 3 3 $null 'Q:\\mapped'), (& $chat 4 4 $null 'R:\\local')) $one ([ordered]@{ folders = @(); net = @('Q') })
    & $build 'what is no transcript' @(
        (& $chat 1 1), (New-NvOverlayRecentFile 'notes' @((& $u 'notes')) (& $mins 0) ([ordered]@{ name = 'notes.jsonl' })),
        (New-NvOverlayRecentFile (Get-NvOverlayRecentId 2) @((& $u 'upper')) (& $mins 2) ([ordered]@{ name = "$((Get-NvOverlayRecentId 2).ToUpperInvariant()).JSONL" })),
        (New-NvOverlayRecentFile (Get-NvOverlayRecentId 3) @((& $u 'sub')) (& $mins 0) ([ordered]@{ dir = "D--work-proj\$(Get-NvOverlayRecentId 1)\subagents" })),
        (New-NvOverlayRecentFile ('-' * 36) @((& $u 'dashes')) (& $mins 3) $null),
        (New-NvOverlayRecentFile (Get-NvOverlayRecentId 4) @((& $u 'txt')) (& $mins 0) ([ordered]@{ name = "$(Get-NvOverlayRecentId 4).json" })),
        (New-NvOverlayRecentFile (Get-NvOverlayRecentId 5) @((& $u 'other dir')) (& $mins 4) ([ordered]@{ dir = 'C--other' }))) $one
    $tied = @(foreach ($k in 1..18) { & $chat $k (10 + $k) 1 })
    & $build 'eighteen said at once, with the pool' $tied $one ([ordered]@{ recent = 3; pool = $true })
    $written = @(foreach ($k in 1..18) { & $chat $k 1 (100 + $k) })
    & $build 'eighteen written at once, five taken' $written $one ([ordered]@{ recent = 5 })
    & $build 'twenty-two written and said at once, with the pool' @(foreach ($k in 1..22) { & $chat $k 1 1 }) $one ([ordered]@{ recent = 4; pool = $true })
    & $build 'a cwd of a root slash throws' @((& $chat 1 1 $null '\\'), (& $chat 2 2)) $one ([ordered]@{ folders = @('\') })
    & $build 'titles as rows show them' @((& $chat 1 1 $null 'D:\\work\\proj' ('x' * 79 + ([regex]::Unescape('\uD55C')) + ' tail end')), (& $chat 2 2 $null 'D:\\work\\proj\\' ('y' * 79 + ([regex]::Unescape('\uD83D\uDE00')) + 'z')),
        (& $chat 3 3 $null 'Q:\\' $null ([ordered]@{ sidecar = '{"customTitle":" \t "}' })), (New-NvOverlayRecentFile (Get-NvOverlayRecentId 4) @('{"type":"assistant","cwd":"D:\\work\\proj"}') (& $mins 4) $null)) $one ([ordered]@{ folders = @('D:\work\proj', 'D:\work\proj\', 'Q:\') })
    & $build 'removed, then listed again' @((& $chat 1 1), (& $chat 2 2)) @((& $pass $now0), (& $pass (& $secs 61) ([ordered]@{ remove = @((Get-NvOverlayRecentId 1)) })))
    & $build 'whole: no slice' @((& $chat 1 1), (& $chat 2 2), (& $chat 3 3)) $one ([ordered]@{ slice = -1; whole = $true })

    # --- ages, leaves, network --------------------------------------------
    foreach ($s in -100, 30, 150, 3000, 7300, 259250, 5616000, 34560000) { [ordered]@{ name = "age $s s"; input = [ordered]@{ kind = 'age'; ageSeconds = $s } } }
    # a bare drive's leaf is that drive's current folder's, and a drive
    # there is named in capitals, one not there as given: Q, a drive no one
    # is on, in capitals, has its root. The '.', '..' and drive-relative
    # cases need a drive that exists (C:, always there), while Q: must be
    # one that is not.
    foreach ($c in 'D:\work\proj', 'D:\work\proj\', 'Q:\','D:/a/b', '\\nas\share', '\\nas\share\', '\\nas\share\x', '//nas/share', '\\nas', '/Users/x/y',
        'proj', 'a\b ', 'C:\work\..', 'C:\work\.', 'C:foo', '\', '/') {
        [ordered]@{ name = "project [$c]"; input = [ordered]@{ kind = 'project'; cwd = $c } }
    }
    foreach ($c in @(
            @('UNC', '\\nas\share', @('D:\x'), $null, $true), @('slashes', '//nas/share', @(), $null, $true), @('one slash', '\x', @('\x'), @(), $true),
            @('mapped by the seam', 'q:\x', @(), @('Q'), $true), @('local by the seam', 'D:\x', @('d:\X'), @('Q'), $true), @('local, gone', 'D:\y', @('D:\x'), @('Q'), $true),
            @('a letter off Windows', 'Q:\x', @('Q:\x'), $null, $false), @('no drive', 'x:y', @(), @('X'), $true), @('empty', '', @(''), @(), $true))) {
        [ordered]@{ name = "network $($c[0])"; input = [ordered]@{ kind = 'network'; path = $c[1]; folders = @($c[2]); net = $c[3]; windows = $c[4] } }
    }
} -Expect {
    param($In, $Name)
    $kind = [string]$In.kind
    if ($kind -eq 'age') { return (Get-ChatAge ([datetime]::Now.AddSeconds(-[double]$In.ageSeconds))) }
    if ($kind -eq 'project') {
        try { return [ordered]@{ leaf = [string](Split-Path ([string]$In.cwd).TrimEnd('\', '/') -Leaf) } } catch { return [ordered]@{ throws = $true } }
    }
    if ($kind -eq 'network') {
        $wasNet = $script:ChatOverlayNetDriveSeam; $wasFolder = $script:ChatOverlayFolderSeam; $wasWin = $script:ChatqIsWindows
        $cfg = @{ folders = @($In.folders); net = $In.net }
        try {
            $script:ChatOverlayNetDriveSeam = if ($null -ne $cfg.net) { { param($l) @($cfg.net) -contains $l }.GetNewClosure() } else { $null }
            $script:ChatOverlayFolderSeam = { param($p) @($cfg.folders) -contains $p }.GetNewClosure()
            $script:ChatqIsWindows = [bool]$In.windows
            return [ordered]@{ network = [bool](Test-ChatOverlayNetworkPath ([string]$In.path)); folder = [bool](Test-ChatOverlayFolder ([string]$In.path)) }
        }
        finally { $script:ChatOverlayNetDriveSeam = $wasNet; $script:ChatOverlayFolderSeam = $wasFolder; $script:ChatqIsWindows = $wasWin }
    }
    Use-NvTimeZone ([string]$In.zone.id) {
        $data = Enter-NvData $Name
        $hm = Join-Path $data 'claude'
        $projects = Join-Path $hm 'projects'
        Write-NvOverlayRecentFiles $projects $In.files
        if ($kind -eq 'item') {
            $r = Read-ChatOverlayRecentItem ([IO.FileInfo]::new((Get-NvOverlayRecentPath $projects @($In.files)[0])))
            if (-not $r) { return $null }
            return [ordered]@{ id = [string]$r.Id; cwd = [string]$r.Cwd; title = $(if ($null -eq $r.Title) { $null } else { [string]$r.Title })
                mtimeMs = (ConvertTo-ChatOverlayMs $r.Mtime); activeAt = $(if ($null -eq $r.ActiveAt) { $null } else { [int64]$r.ActiveAt })
            }
        }
        $wasNet = $script:ChatOverlayNetDriveSeam; $wasFolder = $script:ChatOverlayFolderSeam; $wasSlice = $script:ChatOverlaySliceMs
        $cfg = @{ folders = @($In.folders); net = @($In.net) }
        try {
            $script:ChatOverlayNetDriveSeam = { param($l) @($cfg.net) -contains $l }.GetNewClosure()
            $script:ChatOverlayFolderSeam = { param($p) @($cfg.folders) -contains $p }.GetNewClosure()
            $script:ChatOverlaySliceMs = [int]$In.slice
            $ctx = New-ChatOverlayContext $hm
            $ctx.RecentPool = [bool]$In.pool
            $ctx.RecentWhole = [bool]$In.whole
            $ctx.Config.recent = [int]$In.recent
            $out = New-Object System.Collections.Generic.List[object]
            foreach ($p in @($In.passes)) {
                if ($p.PSObject.Properties['recent']) { $ctx.Config.recent = [int]$p.recent }
                if ($p.PSObject.Properties['folders']) { $cfg.folders = @($p.folders) }
                if ($p.PSObject.Properties['touch']) {
                    foreach ($t in @($p.touch)) {
                        $tp = Get-NvOverlayRecentPath $projects ([pscustomobject]@{ id = [string]$t.id })
                        [IO.File]::AppendAllText($tp, ((@(@($t.add) | ForEach-Object { Get-NvOverlayRecentLine $_ }) -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding $false))
                        [IO.File]::SetLastWriteTimeUtc($tp, [datetime]::Parse([string]$t.mtime, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind))
                    }
                }
                if ($p.PSObject.Properties['remove']) {
                    foreach ($x in @($p.remove)) { Remove-Item -LiteralPath (Get-NvOverlayRecentPath $projects ([pscustomobject]@{ id = [string]$x })) -Force }
                }
                $reads = $script:ChatOverlayRecentReads; $lists = $script:ChatOverlayRecentLists
                $now = [datetime]::Parse([string]$p.now, $script:NvInv, [System.Globalization.DateTimeStyles]::RoundtripKind).ToLocalTime()
                $err = $null
                try { Update-ChatOverlayRecent $ctx @($p.skip | ForEach-Object { [string]$_ }) $now } catch { $err = $_.Exception.Message }
                $fk = [string[]]@($ctx.Folders.Keys)
                [Array]::Sort($fk, [StringComparer]::Ordinal)
                $out.Add([ordered]@{
                        recent = (ConvertTo-NvOverlayRecentRows $ctx.Recent); more = (ConvertTo-NvOverlayRecentRows $ctx.RecentMore)
                        reads = [int]($script:ChatOverlayRecentReads - $reads); lists = [int]($script:ChatOverlayRecentLists - $lists)
                        cut = ($ctx.RecentAt -eq [datetime]::MinValue); folders = @($fk); error = $err
                    })
            }
            return , $out.ToArray()
        }
        finally { $script:ChatOverlayNetDriveSeam = $wasNet; $script:ChatOverlayFolderSeam = $wasFolder; $script:ChatOverlaySliceMs = $wasSlice }
    }
}
