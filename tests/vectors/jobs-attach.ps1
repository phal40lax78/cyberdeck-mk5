# tests/vectors/jobs-attach.ps1: native/vectors/jobs-attach.json. The files a
# job carries and the line the console's attachments row says of them:
# Get-ChatqAttachments (data/queue/<job id>/, in the order they were added)
# and Format-ChatqAttachSummary (src/queue.ps1), called directly on fixture
# folders in the vector's data sandbox. Sync-ChatqAttachments (the link sync)
# is not ported (spec 4.3, C9). Rust: chatq-core's attach::list and
# attach::summary, read by native/crates/chatq-core/tests/jobs_attach_vectors.rs.
#
# input: id (the job's id), node (what is at data/queue/<id>: 'folder';
# 'missing': nothing; 'file': a file in its place, files[0], its hidden and
# system attributes too: a hidden one is not listed, as in a folder), files ({name, size,
# at, hidden, system}: size is the file's length in bytes (a file of zeros),
# at its creation time in 100 ns ticks after 2026-01-01 UTC, which the
# fixture sets, since the order goes by it and a clock could tie; hidden and
# system its attributes; each file left without `at` is a second after the
# one before), dirs (folders inside it) and culture ({name, groupSep,
# decimalSep, groupSizes}: the culture the summary is written in, with the
# separators the Rust port is given, which the case's answer then holds to).
# answer: {files: [{name, length}] in the order the function gave, summary}.
#
# The cases are the functions' own branches: no folder, a folder with
# nothing in it or only folders, a file in the folder's place (plain, hidden,
# system), one file and
# many, every shape of the summary (none; 1 file and n files; the names up
# to four and "+k more" from five; under 1 KB, a KB rounded half up, 1 KB as
# the least, 1 MB less a byte, which N0 writes as 1,024 KB, 1 MB, 1.25 MB,
# and a gigabyte, where the group separator is in the MB), the order by
# creation (reversed, one tick apart, equal), a hidden and a system file
# (Get-ChildItem leaves the hidden one out, not the system one), names of
# Hangul, an astral and a long one, and four cultures. The files' kind (a picture or not) makes no difference
# to either function, so a name with an image extension is only a name.
#
# Where the editions differ, and the case holds both answers: '{0:N1}' of the MB
# rounds an exact half (1.25 MB) up in 5.1 and to the even tenth in pwsh 7. The KB
# is [Math]::Max(1, $bytes / 1KB), bound to the int overload, so a half KB goes
# to the even number in both (2.5 KB is 2 KB). The port follows 5.1 for the console.
#
# Left out, with the reason:
# - files made in the same tick whose names differ by more than letters,
#   digits and a dot: Sort-Object compares names by the culture's collation,
#   which is NLS in 5.1 (a hyphen is skipped) and ICU in pwsh 7 (punctuation
#   in its own order), and is no table chatq-core holds. The port breaks such
#   a tie by the upper-cased names. The names here that tie are letters,
#   digits, a dot and Hangul, which both editions order alike;
# - a culture whose number format differs by edition (fr-FR groups with a
#   no-break space in 5.1 and a narrow one in pwsh 7; es-ES leaves a four
#   digit number ungrouped in pwsh 7 only);
# - an empty id (Join-Path gives the queue folder itself), and a name no file
#   system takes.

function New-NvJaFile([string]$Name, [int64]$Size = 1, $At, [switch]$Hidden, [switch]$System) {
    $f = [ordered]@{ name = $Name; size = $Size }
    if ($null -ne $At) { $f['at'] = [int64]$At }
    if ($Hidden) { $f['hidden'] = $true }
    if ($System) { $f['system'] = $true }
    return $f
}

function New-NvJaCulture([string]$Name) {
    # the separators as both PowerShells give them, written out
    switch ($Name) {
        'en-US' { return [ordered]@{ name = $Name; groupSep = ','; decimalSep = '.'; groupSizes = @(3) } }
        'de-DE' { return [ordered]@{ name = $Name; groupSep = '.'; decimalSep = ','; groupSizes = @(3) } }
        'ko-KR' { return [ordered]@{ name = $Name; groupSep = ','; decimalSep = '.'; groupSizes = @(3) } }
        'en-IN' { return [ordered]@{ name = $Name; groupSep = ','; decimalSep = '.'; groupSizes = @(3, 2) } }
    }
}

function New-NvJaCase([string]$Label, $Files = @(), [string]$Node = 'folder', $Dirs = @(), [string]$Culture = 'en-US') {
    $list = @()
    $i = 0
    foreach ($f in @($Files)) {
        $i++
        if (-not $f.Contains('at')) { $f['at'] = [int64]$i * 10000000 }
        $list += , $f
    }
    $in = [ordered]@{ id = 'job-attach-1'; node = $Node; files = @($list); dirs = @($Dirs); culture = (New-NvJaCulture $Culture) }
    return [ordered]@{ name = $Label; input = $in }
}

function New-NvJaNamed([string[]]$Names, [int64]$Size = 1) {
    # files of one size, a second apart, named in order
    return @(foreach ($n in $Names) { New-NvJaFile $n $Size })
}

Register-NvVector -Name 'jobs-attach' -About 'Get-ChatqAttachments and Format-ChatqAttachSummary (src/queue.ps1) over fixture job folders: the files of data/queue/<job id>/ in the order they were added (creation time, then name; hidden files left out, system ones not; a missing folder is none), and the console''s attachments line (n files (size): the first four names, +k more; KB under 1 MB, MB above, in the culture''s separators). input: id, node (folder | missing | file), files ({name, size, at, hidden, system}), dirs, culture ({name, groupSep, decimalSep, groupSizes}). expect: {files: [{name, length}], summary}. Rust: attach::list and attach::summary' -Cases {
    $hangul = U '\ud55c\uae00'
    $smile = U '\ud83d\ude00'
    $ga = U '\uac00'
    $na = U '\ub098'
    $da = U '\ub2e4'
    $KB = 1024
    $MB = 1048576

    # --- the folder --------------------------------------------------------------
    New-NvJaCase 'no folder' -Node 'missing'
    New-NvJaCase 'an empty folder'
    New-NvJaCase 'a folder of one folder' -Dirs @('shots')
    New-NvJaCase 'a folder of folders, and one file' @((New-NvJaFile 'a.png' 10)) -Dirs @('shots', 'old')
    New-NvJaCase 'a file where the folder should be' @((New-NvJaFile 'job-attach-1' 300)) -Node 'file'
    New-NvJaCase 'a hidden file where the folder should be' @((New-NvJaFile 'job-attach-1' 300 -Hidden)) -Node 'file'
    New-NvJaCase 'a system file where the folder should be' @((New-NvJaFile 'job-attach-1' 300 -System)) -Node 'file'
    New-NvJaCase 'a hidden and system file where the folder should be' @((New-NvJaFile 'job-attach-1' 300 -Hidden -System)) -Node 'file'
    New-NvJaCase 'a hidden file only' @((New-NvJaFile 'a.png' 10 -Hidden))
    New-NvJaCase 'a system file only' @((New-NvJaFile 'a.png' 10 -System))
    New-NvJaCase 'a hidden and system file only' @((New-NvJaFile 'a.png' 10 -Hidden -System))
    New-NvJaCase 'a hidden file among others' @((New-NvJaFile 'a.png' 1000), (New-NvJaFile 'b.png' 5000 -Hidden), (New-NvJaFile 'c.png' 2000))
    New-NvJaCase 'a system file among others' @((New-NvJaFile 'a.png' 1000), (New-NvJaFile 'b.png' 5000 -System), (New-NvJaFile 'c.png' 2000))

    # --- how many ----------------------------------------------------------------
    New-NvJaCase 'one file' @((New-NvJaFile 'shot.png' 2048))
    New-NvJaCase 'one file that is not a picture' @((New-NvJaFile 'notes.pdf' 2048))
    New-NvJaCase 'two files' (New-NvJaNamed @('a.png', 'b.pdf') 2048)
    New-NvJaCase 'three files' (New-NvJaNamed @('a.png', 'b.pdf', 'c.txt') 2048)
    New-NvJaCase 'four files, all named' (New-NvJaNamed @('a.png', 'b.pdf', 'c.txt', 'd.zip') 2048)
    New-NvJaCase 'five files, one more' (New-NvJaNamed @('a.png', 'b.pdf', 'c.txt', 'd.zip', 'e.jpg') 2048)
    New-NvJaCase 'six files, two more' (New-NvJaNamed @('a.png', 'b.pdf', 'c.txt', 'd.zip', 'e.jpg', 'f.gif') 2048)
    New-NvJaCase 'twelve files, eight more' (New-NvJaNamed @(1..12 | ForEach-Object { 'f' + ('{0:D2}' -f $_) + '.png' }) 1000)
    New-NvJaCase 'pictures and files mixed' @((New-NvJaFile 'a.png' 4000), (New-NvJaFile 'b.docx' 90000), (New-NvJaFile 'c.JPG' 12000), (New-NvJaFile 'd.webp' 8000), (New-NvJaFile 'e.log' 300))

    # --- the size ----------------------------------------------------------------
    New-NvJaCase 'a file of no bytes' @((New-NvJaFile 'empty.txt' 0))
    New-NvJaCase 'a file of one byte' @((New-NvJaFile 'a.txt' 1))
    New-NvJaCase 'a file of 511 bytes' @((New-NvJaFile 'a.txt' 511))
    New-NvJaCase 'a file of 512 bytes' @((New-NvJaFile 'a.txt' 512))
    New-NvJaCase 'a file of 1023 bytes' @((New-NvJaFile 'a.txt' 1023))
    New-NvJaCase 'a file of 1 KB' @((New-NvJaFile 'a.txt' $KB))
    New-NvJaCase 'a file of 1.5 KB' @((New-NvJaFile 'a.txt' 1536))
    New-NvJaCase 'a file of 2.5 KB' @((New-NvJaFile 'a.txt' 2560))
    New-NvJaCase 'a file of 3.4 KB' @((New-NvJaFile 'a.txt' 3481))
    New-NvJaCase 'a file of 500 KB' @((New-NvJaFile 'a.txt' (500 * $KB)))
    New-NvJaCase 'a file of 1 MB less a byte' @((New-NvJaFile 'a.bin' ($MB - 1)))
    New-NvJaCase 'a file of 1 MB less 513 bytes' @((New-NvJaFile 'a.bin' ($MB - 513)))
    New-NvJaCase 'a file of 1 MB less 512 bytes' @((New-NvJaFile 'a.bin' ($MB - 512)))
    New-NvJaCase 'a file of 1 MB' @((New-NvJaFile 'a.bin' $MB))
    New-NvJaCase 'a file of 1 MB and a byte' @((New-NvJaFile 'a.bin' ($MB + 1)))
    New-NvJaCase 'a file of 1.25 MB' @((New-NvJaFile 'a.bin' 1310720))
    New-NvJaCase 'a file of 1.04 MB' @((New-NvJaFile 'a.bin' 1090519))
    New-NvJaCase 'a file of 1.05 MB and a bit' @((New-NvJaFile 'a.bin' 1101004))
    New-NvJaCase 'a file of 9.96 MB' @((New-NvJaFile 'a.bin' 10444000))
    New-NvJaCase 'a file of 20 MB' @((New-NvJaFile 'a.bin' (20 * $MB)))
    New-NvJaCase 'a file of 100 MB and a byte' @((New-NvJaFile 'a.bin' (100 * $MB + 1)))
    New-NvJaCase 'two files, 1.2 MB between them' @((New-NvJaFile 'a.bin' (600 * $KB)), (New-NvJaFile 'b.bin' (600 * $KB)))
    New-NvJaCase 'two files, a byte under 1 MB between them' @((New-NvJaFile 'a.bin' 524288), (New-NvJaFile 'b.bin' 524287))
    New-NvJaCase 'many small files, 1 MB between them' (New-NvJaNamed @(1..8 | ForEach-Object { 'p' + $_ + '.png' }) (128 * $KB))
    New-NvJaCase 'several empty files' (New-NvJaNamed @('a.txt', 'b.txt', 'c.txt') 0)
    New-NvJaCase 'a file of 1.1 GB' @((New-NvJaFile 'big.mov' 1153433600))
    New-NvJaCase 'a file of 1000 MB' @((New-NvJaFile 'big.mov' (1000 * $MB)))
    New-NvJaCase 'a file of 999.95 MB' @((New-NvJaFile 'big.mov' 1048523571))

    # --- the culture -------------------------------------------------------------
    New-NvJaCase 'de-DE, under 1 MB, a group separator in the KB' @((New-NvJaFile 'a.bin' ($MB - 1))) -Culture 'de-DE'
    New-NvJaCase 'de-DE, a file of 1.25 MB' @((New-NvJaFile 'a.bin' 1310720)) -Culture 'de-DE'
    New-NvJaCase 'de-DE, a file of 1.1 GB' @((New-NvJaFile 'big.mov' 1153433600)) -Culture 'de-DE'
    New-NvJaCase 'de-DE, a few small files' (New-NvJaNamed @('a.txt', 'b.txt', 'c.txt') 700) -Culture 'de-DE'
    New-NvJaCase 'ko-KR, a file of 1.1 GB' @((New-NvJaFile 'big.mov' 1153433600)) -Culture 'ko-KR'
    New-NvJaCase 'ko-KR, Hangul names' @((New-NvJaFile ($hangul + '.txt') 3000), (New-NvJaFile ($ga + '.png') 4000)) -Culture 'ko-KR'
    New-NvJaCase 'en-IN, a file of 1.1 GB' @((New-NvJaFile 'big.mov' 1153433600)) -Culture 'en-IN'
    New-NvJaCase 'en-IN, a file of 1 MB less a byte' @((New-NvJaFile 'a.bin' ($MB - 1))) -Culture 'en-IN'

    # --- the order ---------------------------------------------------------------
    New-NvJaCase 'created in the order they are named' @((New-NvJaFile 'b.png' 10 -At 100), (New-NvJaFile 'a.png' 10 -At 200), (New-NvJaFile 'c.png' 10 -At 300))
    New-NvJaCase 'created against the order of the names' @((New-NvJaFile 'a.png' 10 -At 300), (New-NvJaFile 'b.png' 10 -At 200), (New-NvJaFile 'c.png' 10 -At 100))
    New-NvJaCase 'created a tick apart' @((New-NvJaFile 'a.png' 10 -At 5000000), (New-NvJaFile 'b.png' 10 -At 5000001), (New-NvJaFile 'c.png' 10 -At 4999999))
    New-NvJaCase 'created a tick apart, the later name first' @((New-NvJaFile 'z.png' 10 -At 5000000), (New-NvJaFile 'a.png' 10 -At 5000001))
    New-NvJaCase 'created in the same tick, by name' @((New-NvJaFile 'c.png' 10 -At 700), (New-NvJaFile 'a.png' 10 -At 700), (New-NvJaFile 'b.png' 10 -At 700))
    New-NvJaCase 'created in the same tick, a name and its extension' @((New-NvJaFile 'a.txt' 10 -At 700), (New-NvJaFile 'a.png' 10 -At 700), (New-NvJaFile 'ab.png' 10 -At 700), (New-NvJaFile 'a.zip' 10 -At 700))
    New-NvJaCase 'created in the same tick, digits and letters' @((New-NvJaFile 'a.txt' 10 -At 700), (New-NvJaFile '2.txt' 10 -At 700), (New-NvJaFile '10.txt' 10 -At 700), (New-NvJaFile '1.txt' 10 -At 700), (New-NvJaFile '9.txt' 10 -At 700))
    New-NvJaCase 'created in the same tick, a number in a name' @((New-NvJaFile 'file2.png' 10 -At 700), (New-NvJaFile 'file10.png' 10 -At 700), (New-NvJaFile 'file1.png' 10 -At 700))
    New-NvJaCase 'created in the same tick, capitals and small letters' @((New-NvJaFile 'b.png' 10 -At 700), (New-NvJaFile 'A.png' 10 -At 700), (New-NvJaFile 'C.png' 10 -At 700), (New-NvJaFile 'd.png' 10 -At 700))
    New-NvJaCase 'created in the same tick, Hangul names' @((New-NvJaFile ($da + '.png') 10 -At 700), (New-NvJaFile ($ga + '.png') 10 -At 700), (New-NvJaFile ($na + '.png') 10 -At 700))
    New-NvJaCase 'created in the same tick, a Hangul name among Latin ones' @((New-NvJaFile ($ga + '.png') 10 -At 700), (New-NvJaFile 'z.png' 10 -At 700), (New-NvJaFile 'a.png' 10 -At 700), (New-NvJaFile '5.png' 10 -At 700))
    New-NvJaCase 'two pairs, each pair in one tick' @((New-NvJaFile 'd.png' 10 -At 900), (New-NvJaFile 'c.png' 10 -At 900), (New-NvJaFile 'b.png' 10 -At 100), (New-NvJaFile 'a.png' 10 -At 100))
    New-NvJaCase 'created long ago and far on' @((New-NvJaFile 'late.png' 10 -At 90000000000000), (New-NvJaFile 'early.png' 10 -At (-15000000000000000)))
    New-NvJaCase 'created at the base and before it' @((New-NvJaFile 'a.png' 10 -At 0), (New-NvJaFile 'b.png' 10 -At (-1)), (New-NvJaFile 'c.png' 10 -At 1))

    # --- names -------------------------------------------------------------------
    New-NvJaCase 'a name in Hangul' @((New-NvJaFile ($hangul + '.png') 1500))
    New-NvJaCase 'a name with an astral character' @((New-NvJaFile ('shot-' + $smile + '.png') 1500))
    New-NvJaCase 'Hangul, an astral and Latin names' @((New-NvJaFile ($hangul + '.txt') 3000), (New-NvJaFile ($smile + '.png') 4000), (New-NvJaFile 'plain.txt' 100), (New-NvJaFile 'another.txt' 100), (New-NvJaFile 'fifth.txt' 100))
    New-NvJaCase 'a name with spaces and brackets' @((New-NvJaFile 'my shot (1) [x].png' 1500))
    New-NvJaCase 'a name of dots' @((New-NvJaFile 'a.b.c.tar.gz' 1500), (New-NvJaFile '.hidden-by-name' 1500), (New-NvJaFile 'noext' 1500))
    New-NvJaCase 'a name with a comma and a percent' @((New-NvJaFile 'a,b 100%.txt' 1500), (New-NvJaFile 'x+y=z.txt' 1500))
    New-NvJaCase 'a name of 100 characters' @((New-NvJaFile (('n' * 96) + '.png') 1500))
    New-NvJaCase 'names of 100 characters, five of them' @(1..5 | ForEach-Object { New-NvJaFile ((([string][char](96 + $_)) * 96) + '.png') 1500 })
    New-NvJaCase 'a name of wide Hangul letters' @((New-NvJaFile (($ga * 40) + '.png') 1500))
    New-NvJaCase 'a name with an image extension in capitals' @((New-NvJaFile 'PHOTO.PNG' 1500), (New-NvJaFile 'photo2.JPEG' 1500))
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    $queue = $script:ChatqQueueDir
    $null = New-Item -ItemType Directory -Path $queue -Force
    $dir = Join-Path $queue ([string]$In.id)
    $base = New-Object DateTime 2026, 1, 1, 0, 0, 0, ([DateTimeKind]::Utc)
    $set = @()
    # SetLength takes the disk it names: the 1.1 GB cases fail on a full one
    if ($In.node -eq 'file') {
        $f = @($In.files)[0]
        $fs = [IO.File]::Create($dir)
        try { $fs.SetLength([int64]$f.size) } finally { $fs.Dispose() }
        [IO.File]::SetCreationTimeUtc($dir, $base.AddTicks([int64]$f.at))
        $a = [IO.FileAttributes]::Normal
        if (Get-NvHas $f 'hidden') { $a = $a -bor [IO.FileAttributes]::Hidden }
        if (Get-NvHas $f 'system') { $a = $a -bor [IO.FileAttributes]::System }
        if ($a -ne [IO.FileAttributes]::Normal) { [IO.File]::SetAttributes($dir, $a) }
    }
    elseif ($In.node -eq 'folder') {
        $null = New-Item -ItemType Directory -Path $dir -Force
        foreach ($d in @($In.dirs)) { $null = New-Item -ItemType Directory -Path (Join-Path $dir ([string]$d)) -Force }
        foreach ($f in @($In.files)) {
            $p = Join-Path $dir ([string]$f.name)
            $fs = [IO.File]::Create($p)
            try { $fs.SetLength([int64]$f.size) } finally { $fs.Dispose() }
            [IO.File]::SetCreationTimeUtc($p, $base.AddTicks([int64]$f.at))
            $a = [IO.FileAttributes]::Normal
            if (Get-NvHas $f 'hidden') { $a = $a -bor [IO.FileAttributes]::Hidden }
            if (Get-NvHas $f 'system') { $a = $a -bor [IO.FileAttributes]::System }
            if ($a -ne [IO.FileAttributes]::Normal) { $set += , @($p, $a) }
        }
        # last: a hidden file is not opened again
        foreach ($s in $set) { [IO.File]::SetAttributes($s[0], $s[1]) }
    }
    $job = [pscustomobject]@{ id = [string]$In.id }
    $res = Use-NvCulture ([string]$In.culture.name) {
        $files = @(Get-ChatqAttachments $job)
        [pscustomobject]@{ Files = $files; Summary = (Format-ChatqAttachSummary $files) }
    }
    $list = @(foreach ($f in @($res.Files)) { [ordered]@{ name = [string]$f.Name; length = [int64]$f.Length } })
    return [ordered]@{ files = $list; summary = [string]$res.Summary }
}
