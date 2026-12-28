# tests/vectors/jobs-attach-sync.ps1: native/vectors/jobs-attach-sync.json -
# what New-ChatqJob (src/commands.ps1) does with the files that come with a
# prompt, as the console's Send gives them: Save-ChatqAttachSources and
# Add-ChatqAttachment (the staged files into the job's folder, the console's
# own copies moved, a copy that fails taking back what it did), and
# Register-ChatqJob's Sync-ChatqAttachments with Get-ChatqPromptLinks (the
# files the prompt links to in data/queue/ brought in and the links pointed
# at them, the ones that could not be - Missed - and the empty folder gone),
# with its jobs.log line (", n file(s)"). Rust: chatq-core's attachsync and
# jobstore::create_job_with, read by
# native/crates/chatq-core/tests/jobs_attach_sync_vectors.rs.
#
# An input is one call, on a fixed clock (2026-10-19 20:30:15 UTC, so the job
# is 20261019-203015-0c0c): prompt, kind (prompt or continue), title (the
# chat's, which is in the prompt file's header, and a link in it is a link),
# queue (what data/queue/ holds before: {name, text, hidden} - a name with a
# "/" after it is a folder, any other a file of that text; a name may have
# folders before it), stage (the same, under data/stage/, a folder beside the
# queue: where the console's staged copies are), files (the paths given as
# -Sources, each a name under data/stage/; one the stage does not hold is a
# file that is gone; "" is an empty one), move (-MoveSources), noLinks, and
# lock (names held open with no sharing for the whole call, "q:<name>" in the
# queue, "s:<name>" in the stage: a file nothing can move or copy). In the
# prompt and the files, %Q% is the queue folder's path, %QF% the same with
# "/" between its names, %S% the stage folder's.
#
# The answer is {err, files, missed, prompt, queue, stage, log}. err is
# {code, text} for a refusal or a copy that failed (New-ChatqJob's Code and
# Error), else null. files is the job's own folder as Get-ChatqAttachments
# lists it, {name, length}, in order; missed, the paths Sync-ChatqAttachments
# could not take in; prompt, the prompt file's text (the header too);
# queue and stage, every file and folder under them afterwards, by path with
# "/" between its names, sorted ordinally, a folder with a "/" after it, a
# file as path=text (the text left off for a .json and for the job's own
# prompt file); log, jobs.log's lines with the stamp cut off. Every path in
# the answer has %Q%, %QF% and %S% put back, and the job's id is as it is.
#
# What the vector leaves out, with the reason:
# - -Image and -Images of the sources (a pasted picture's bytes): the console
#   gives files only;
# - the order of two files in one job added within a clock tick: the order
#   goes by CreationTimeUtc = UtcNow, which PowerShell 5.1 reads at the
#   system timer's resolution (probed: 61 distinct values in 3000 reads) and
#   pwsh 7 and Rust at 100 ns. Two quick adds can tie in 5.1, and the tie goes
#   by Name, by the culture's collation (5.1 puts clip.png before clip-2.png,
#   as it was added; pwsh 7's ICU puts clip-2.png first, but never ties). So
#   no case has files whose Name order differs from the order they are
#   added in: its answer would depend on the clock. Rust lists in the order
#   added;
# - a source that is a folder, hidden or a link (a reparse point), a name Windows
#   reserves (CON), a link to a stream that is there ("dir\a.png:s"), and a path
#   past 259 characters: Windows PowerShell 5.1 and pwsh 7 differ there
#   (GetFullPath throws only in 5.1) or Copy-Item and Move-Item do something
#   else, and the port leaves such a Send to the step
#   (attachsync::leave_to_step). A ":" in a link's path that names no file, a
#   line number after a name, is a case: no link in either edition;
# - the words of a copy that failed for a reason other than a file gone or
#   locked: they are Windows' own, and chatq-core says the OS's.
#
# Where the editions differ the case holds both answers; none was found.

function New-NvJasFile([string]$Name, [string]$Text = 'x', [switch]$Hidden) {
    $f = [ordered]@{ name = $Name; text = $Text }
    if ($Hidden) { $f['hidden'] = $true }
    return $f
}

function New-NvJasDir([string]$Name) {
    return [ordered]@{ name = ($Name.TrimEnd('/') + '/'); text = '' }
}

function New-NvJasJob([string]$Id, [string[]]$Files = @()) {
    # another job: its .json (done, so it takes no number) and its folder
    $t = '{"id":"' + $Id + '","kind":"prompt","state":"done","seq":1,"sessionId":null,"title":"an old job","promptFile":null,"createdAt":"2026-10-19T01:00:00.0000000Z","endedAt":null}'
    $out = @((New-NvJasFile "$Id.json" $t), (New-NvJasDir $Id))
    foreach ($f in $Files) { $out += , (New-NvJasFile "$Id/$f" "from $Id") }
    return $out
}

function ConvertTo-NvJasList($Items) {
    # one flat list: a job's entries (New-NvJasJob) sit among single ones
    return , @(foreach ($e in @($Items)) { if ($null -eq $e) { continue }; if ($e -is [System.Collections.IDictionary]) { $e } else { foreach ($x in @($e)) { $x } } })
}

function New-NvJasCase {
    param([Parameter(Mandatory)][string]$Name, [string]$Prompt = 'Please fix the build.', $Queue, $Stage, $Files, [switch]$Move, [switch]$NoLinks,
        $Lock, [string]$Title = 'Fix the build', [string]$Kind = 'prompt')
    $in = [ordered]@{
        prompt = $Prompt; kind = $Kind; title = $Title
        queue = (ConvertTo-NvJasList $Queue)
        stage = (ConvertTo-NvJasList $Stage)
        files = (ConvertTo-NvJasList $Files)
        move = [bool]$Move; noLinks = [bool]$NoLinks
        lock = (ConvertTo-NvJasList $Lock)
    }
    return [ordered]@{ name = $Name; input = $in }
}

function Write-NvJasTree([string]$Root, $Entries) {
    $hidden = @()
    foreach ($e in @($Entries)) {
        $p = Join-Path $Root (([string]$e.name).TrimEnd('/').Replace('/', '\'))
        if (([string]$e.name).EndsWith('/')) { $null = New-Item -ItemType Directory -Path $p -Force; continue }
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $p) -Force
        [IO.File]::WriteAllBytes($p, [byte[]]$script:NvUtf8.GetBytes([string]$e.text))
        if ($e.hidden) { $hidden += $p }
    }
    # last: a hidden file is not opened again
    foreach ($p in $hidden) { [IO.File]::SetAttributes($p, [IO.FileAttributes]::Hidden) }
}

function Get-NvJasTree([string]$Root, [string]$Q, [string]$St) {
    $list = New-Object System.Collections.Generic.List[string]
    if (Test-Path -LiteralPath $Root) {
        $skip = $Root.TrimEnd('\').Length + 1
        foreach ($i in @(Get-ChildItem -LiteralPath $Root -Recurse -Force -EA SilentlyContinue)) {
            $rel = $i.FullName.Substring($skip).Replace('\', '/')
            if ($i.PSIsContainer) { $list.Add($rel + '/') }
            elseif ($i.Name -match '\.json$|^#') { $list.Add($rel) }
            else { $list.Add($rel + '=' + [IO.File]::ReadAllText($i.FullName, $script:NvUtf8)) }
        }
    }
    $a = [string[]]$list.ToArray()
    [Array]::Sort($a, [StringComparer]::Ordinal)
    return , $a
}

function ConvertTo-NvJasToken([string]$Text, [string]$Q, [string]$St) {
    return $Text.Replace($Q.Replace('\', '/'), '%QF%').Replace($Q, '%Q%').Replace($St, '%S%')
}

Register-NvVector -Name 'jobs-attach-sync' -About 'New-ChatqJob (src/commands.ps1) with files and links: Save-ChatqAttachSources and Add-ChatqAttachment (the staged files into the job''s folder under a name nothing else in it has and with no space, moved or copied, taken back when one fails), Register-ChatqJob with Sync-ChatqAttachments and Get-ChatqPromptLinks (the files a prompt links to in data/queue/ brought in, the links pointed at them, the ones that could not be taken in listed, the empty folder removed, the jobs.log line''s file count). input: prompt, kind, title, queue and stage (the files and folders before), files (the sources, names under the stage), move, noLinks, lock (names held open with no sharing); %Q%, %QF% and %S% in the text are the queue folder, the same with slashes, and the stage. expect: {err: {code, text} or null; files: [{name, length}] of the job''s folder in order; missed: [path]; prompt: the prompt file''s text; queue, stage: every path afterwards, a folder with a slash after it, a file as path=text; log: jobs.log''s lines without their stamp}. Rust: attachsync and jobstore::create_job_with' -Cases {
    $hangul = U '\ud55c\uae00'
    $smile = [char]::ConvertFromUtf32(0x1F600)
    $encHangul = '%ED%95%9C%EA%B8%80'

    # --- no files, no link ---------------------------------------------------------
    New-NvJasCase 'no link and no file'
    New-NvJasCase 'a prompt with a link to a site' -Prompt 'see [the doc](https://example.com/a.png) now'
    New-NvJasCase 'a continue with no file' -Kind 'continue' -Prompt ''

    # --- a link to a file in the queue folder ----------------------------------------
    New-NvJasCase 'a link to a file in the queue folder' -Prompt 'see ![shot](shot.png) now' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link that is no image' -Prompt 'read [the doc](notes.pdf)' -Queue @((New-NvJasFile 'notes.pdf' 'pdf'))
    New-NvJasCase 'a link to a file that is not there' -Prompt 'see ![x](gone.png)'
    New-NvJasCase 'a link to a file that is not there, a file that is' -Prompt '![x](gone.png) ![y](shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link with a dot-slash' -Prompt '![x](./shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link that goes down and comes back' -Prompt '![x](sub/../shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one'), (New-NvJasDir 'sub'))
    New-NvJasCase 'a link by the full path' -Prompt '![x](%Q%\shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link by the full path with slashes' -Prompt '![x](%QF%/shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link with a title' -Prompt '![x](shot.png "the shot")' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link with spaces round it' -Prompt '[x](  shot.png  )' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link in angle brackets with a space' -Prompt '![x](<my shot.png>)' -Queue @((New-NvJasFile 'my shot.png' 'one'))
    New-NvJasCase 'a link with a percent-encoded space' -Prompt '![x](my%20shot.png)' -Queue @((New-NvJasFile 'my shot.png' 'one'))
    New-NvJasCase 'a link with a percent-encoded Hangul name' -Prompt "![x]($encHangul.png)" -Queue @((New-NvJasFile "$hangul.png" 'one'))
    New-NvJasCase 'a link with a percent sign that is no escape' -Prompt '![x](a%zz.png)' -Queue @((New-NvJasFile 'a%zz.png' 'one'))
    New-NvJasCase 'a link with an invalid percent escape' -Prompt '![x](a%C3%28.png)' -Queue @((New-NvJasFile 'a%C3(.png' 'one'))
    New-NvJasCase 'a link with an encoded slash' -Prompt '![x](sub%2Fshot.png)' -Queue @((New-NvJasFile 'sub/shot.png' 'one'))
    New-NvJasCase 'a link with parentheses in the name' -Prompt '![x](shot(1).png)' -Queue @((New-NvJasFile 'shot(1).png' 'one'))
    New-NvJasCase 'a link in capitals for a file in small letters' -Prompt '![x](SHOT.PNG)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    # the key of "one file" is ToLowerInvariant, char by char: a capital sigma ending
    # a word is a plain sigma, never the final one. The names have no extension: with
    # ".png" after it the sigma is not at the word's end, and str::to_lowercase agrees
    $sigmaUp = U '\u0391\u03a3'
    $sigmaLow = U '\u03b1\u03c3'
    $sigmaFinal = U '\u03b1\u03c2'
    New-NvJasCase 'two spellings of one file, capital and small sigma' -Prompt "![a]($sigmaUp) ![b]($sigmaLow)" -Queue @((New-NvJasFile $sigmaLow 'one'))
    New-NvJasCase 'a capital sigma and a final sigma' -Prompt "![a]($sigmaUp) ![b]($sigmaFinal)" -Queue @((New-NvJasFile $sigmaFinal 'one'))
    New-NvJasCase 'a capital sigma and a final sigma, the file small sigma' -Prompt "![a]($sigmaUp) ![b]($sigmaFinal)" -Queue @((New-NvJasFile $sigmaLow 'one'))
    New-NvJasCase 'two spellings of one file, A and a with a diaeresis' -Prompt (U '![a](\u00c4.png) ![b](\u00e4.png)') -Queue @((New-NvJasFile (U '\u00e4.png') 'one'))
    New-NvJasCase 'a link whose path ends in a dot'-Prompt '![x](shot.png.)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link in a code span is a link' -Prompt 'type `![x](shot.png)` to see' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link with a line break in its text is none' -Prompt "![x`ny](shot.png)" -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link written with an escaped bracket' -Prompt '![x]\(shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link with a quoted word for a path' -Prompt '![x]( "t")' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link in the chat''s title' -Title 'see [x](shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one'))

    # --- the same file, twice ----------------------------------------------------------
    New-NvJasCase 'two links to one file' -Prompt '![a](shot.png) and ![b](shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'two spellings of one file' -Prompt '![a](shot.png) and ![b](./SHOT.PNG)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link to a file longer in the same file name' -Prompt '![a](shot.png) ![b](shot.png.bak)' -Queue @((New-NvJasFile 'shot.png' 'one'), (New-NvJasFile 'shot.png.bak' 'two'))
    New-NvJasCase 'two links in the order of their text' -Prompt '![a](a.png) ![b](b.png)' -Queue @((New-NvJasFile 'a.png' 'one'), (New-NvJasFile 'b.png' 'two'))

    # --- what is not looked at ---------------------------------------------------------
    New-NvJasCase 'a link out of the queue folder' -Prompt '![x](../stage/x.png)' -Stage @((New-NvJasFile 'x.png' 'one'))
    New-NvJasCase 'a link by a full path out of the queue folder' -Prompt '![x](%S%\x.png)' -Stage @((New-NvJasFile 'x.png' 'one'))
    New-NvJasCase 'links to a site, a file: URL, a mail, a share and a drive-relative path' -Queue @((New-NvJasFile 'shot.png' 'one')) `
        -Prompt '![a](https://e.com/shot.png) [b](file:///C:/x.png) [c](mailto:a@b.c) ![d](\\host\share\shot.png) ![e](//host/share/shot.png) ![f](C:shot.png) ![g](x+y.z:shot.png)'
    New-NvJasCase 'a link to a folder' -Prompt '![x](sub)' -Queue @((New-NvJasDir 'sub'))
    New-NvJasCase 'a link to a prompt, a job and a cancel of the queue' -Prompt '[a](note.md) [b](NOTE.JSON) [c](a.cancel) [d](shot.png)' `
        -Queue @((New-NvJasFile 'note.md' 'n'), (New-NvJasFile 'NOTE.JSON' '{}'), (New-NvJasFile 'a.cancel' 'c'), (New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link whose name has a character no file can' -Prompt '![x](a|b.png) ![y](a?b.png)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'an empty link' -Prompt '![x]()' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'angle brackets with nothing in them' -Prompt '![x](< >)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link with a line number after a project file' -Prompt 'see [x](src/main.rs:42)'
    New-NvJasCase 'a link with a line number after a full path in the queue folder, no such file' -Prompt 'see [x](%Q%\main.rs:42)'
    New-NvJasCase 'a link with a line number after a file in the queue folder' -Prompt 'see [x](%Q%\shot.png:42)' -Queue @((New-NvJasFile 'shot.png' 'one'))
    New-NvJasCase 'a link with a line number beside a link to a file' -Prompt '[x](src/main.rs:42) and ![y](shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one'))

    # --- a folder VS Code made, and another job's ---------------------------------------
    New-NvJasCase 'a link into a folder of its own: the folder goes' -Prompt '![x](paste1/image.png)' -Queue @((New-NvJasFile 'paste1/image.png' 'one'))
    New-NvJasCase 'a link into a folder with another file: the folder stays' -Prompt '![x](paste1/image.png)' -Queue @((New-NvJasFile 'paste1/image.png' 'one'), (New-NvJasFile 'paste1/other.png' 'two'))
    New-NvJasCase 'a link into a folder with a hidden file: the folder stays' -Prompt '![x](paste1/image.png)' -Queue @((New-NvJasFile 'paste1/image.png' 'one'), (New-NvJasFile 'paste1/h.txt' 'h' -Hidden))
    New-NvJasCase 'a link into a folder in a folder: only the inner one goes' -Prompt '![x](a/b/image.png)' -Queue @((New-NvJasFile 'a/b/image.png' 'one'))
    New-NvJasCase 'two links into one folder: it goes with the last' -Prompt '![x](paste1/a.png) ![y](paste1/b.png)' -Queue @((New-NvJasFile 'paste1/a.png' 'one'), (New-NvJasFile 'paste1/b.png' 'two'))
    New-NvJasCase 'a link into another job''s folder is copied' -Prompt '![x](old1/shot.png)' -Queue @(New-NvJasJob 'old1' @('shot.png'))
    New-NvJasCase 'a link deeper in another job''s folder is copied, its folder stays' -Prompt '![x](old1/sub/deep.png)' -Queue @((New-NvJasJob 'old1' @('shot.png')), (New-NvJasFile 'old1/sub/deep.png' 'deep'))
    New-NvJasCase 'a link into a folder named as a job with no .json is moved' -Prompt '![x](old1/shot.png)' -Queue @((New-NvJasFile 'old1/shot.png' 'one'))

    # --- the name a file goes in under ----------------------------------------------------
    New-NvJasCase 'a link to a hidden file in the queue folder' -Prompt '![x](h.png)' -Queue @((New-NvJasFile 'h.png' 'one' -Hidden))
    New-NvJasCase 'a link to a hidden file in a folder of its own' -Prompt '![x](paste1/h.png)' -Queue @((New-NvJasFile 'paste1/h.png' 'one' -Hidden))
    New-NvJasCase 'a name with spaces and brackets' -Prompt '![x](<my shot (1) [x].png>)' -Queue @((New-NvJasFile 'my shot (1) [x].png' 'one'))
    New-NvJasCase 'a name in Hangul' -Prompt "![x]($hangul.png)" -Queue @((New-NvJasFile "$hangul.png" 'one'))
    New-NvJasCase 'a name with an astral character' -Prompt "![x](a$smile.png)" -Queue @((New-NvJasFile "a$smile.png" 'one'))
    New-NvJasCase 'a name with two astral characters between letters' -Prompt "![x](a$smile${smile}b.png)" -Queue @((New-NvJasFile "a$smile${smile}b.png" 'one'))
    New-NvJasCase 'a name with accents, a dash and an underscore' -Prompt (U '![x](caf\u00e9_a-b.png)') -Queue @((New-NvJasFile (U 'caf\u00e9_a-b.png') 'one'))
    New-NvJasCase 'a name with marks that are not letters' -Prompt (U '![x](a\u00b2\u2160\u093e\u200db\u0301.png)') -Queue @((New-NvJasFile (U 'a\u00b2\u2160\u093e\u200db\u0301.png') 'one'))
    New-NvJasCase 'a name with no extension' -Prompt '![x](README)' -Queue @((New-NvJasFile 'README' 'one'))
    New-NvJasCase 'a name of two extensions' -Prompt '![x](a.tar.gz)' -Queue @((New-NvJasFile 'a.tar.gz' 'one'))
    New-NvJasCase 'a name of dashes and a dot' -Prompt '![x](-.-)' -Queue @((New-NvJasFile '-.-' 'one'))
    New-NvJasCase 'a name that is a dot file' -Prompt '![x](.env)' -Queue @((New-NvJasFile '.env' 'one'))

    # --- a name already in the job's folder -------------------------------------------------
    New-NvJasCase 'two names that become one' -Prompt '![a](<a b.png>) ![b](a-b.png)' -Queue @((New-NvJasFile 'a b.png' 'one'), (New-NvJasFile 'a-b.png' 'two'))
    New-NvJasCase 'a copy and a move of one name' -Prompt '![a](old1/shot.png) ![b](shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one'), (New-NvJasJob 'old1' @('shot.png')))
    New-NvJasCase 'three of one name' -Prompt '![a](x/shot.png) ![b](y/shot.png) ![c](shot.png)' -Queue @((New-NvJasFile 'x/shot.png' '1'), (New-NvJasFile 'y/shot.png' '2'), (New-NvJasFile 'shot.png' '3'))
    New-NvJasCase 'two dot files of one name' -Prompt '![a](x/.env) ![b](y/.env)' -Queue @((New-NvJasFile 'x/.env' '1'), (New-NvJasFile 'y/.env' '2'))
    New-NvJasCase 'a name with no extension twice' -Prompt '![a](x/README) ![b](y/README)' -Queue @((New-NvJasFile 'x/README' '1'), (New-NvJasFile 'y/README' '2'))

    # --- a file that cannot be taken in ---------------------------------------------------------
    New-NvJasCase 'a linked file that is open elsewhere' -Prompt '![x](shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one')) -Lock @('q:shot.png')
    New-NvJasCase 'one linked file open elsewhere, one not' -Prompt '![x](shot.png) ![y](b.png)' -Queue @((New-NvJasFile 'shot.png' 'one'), (New-NvJasFile 'b.png' 'two')) -Lock @('q:shot.png')
    New-NvJasCase 'a file open elsewhere linked twice is missed twice' -Prompt '![x](shot.png) ![y](shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one')) -Lock @('q:shot.png')
    New-NvJasCase 'a copied file open elsewhere' -Prompt '![x](old1/shot.png)' -Queue @(New-NvJasJob 'old1' @('shot.png')) -Lock @('q:old1/shot.png')
    New-NvJasCase 'a file open elsewhere in a folder of its own: the folder stays' -Prompt '![x](paste1/image.png)' -Queue @((New-NvJasFile 'paste1/image.png' 'one')) -Lock @('q:paste1/image.png')

    # --- no links -----------------------------------------------------------------------------------
    New-NvJasCase 'no links: a link is left as text' -Prompt 'see ![x](shot.png) now' -Queue @((New-NvJasFile 'shot.png' 'one')) -NoLinks
    New-NvJasCase 'no links, and a staged file' -Prompt 'see ![x](shot.png) now' -Queue @((New-NvJasFile 'shot.png' 'one')) -Stage @((New-NvJasFile 'a.png' 'staged')) -Files @('a.png') -NoLinks

    # --- staged files ---------------------------------------------------------------------------------
    New-NvJasCase 'a staged file, moved' -Stage @((New-NvJasFile 'a.png' 'one')) -Files @('a.png') -Move
    New-NvJasCase 'a staged file, copied' -Stage @((New-NvJasFile 'a.png' 'one')) -Files @('a.png')
    New-NvJasCase 'two staged files, moved, in the order given' -Stage @((New-NvJasFile 'a.png' 'one'), (New-NvJasFile 'b.png' 'two')) -Files @('a.png', 'b.png') -Move
    New-NvJasCase 'three staged files from three folders, one name' -Stage @((New-NvJasFile 's1/a.png' '1'), (New-NvJasFile 's2/a.png' '2'), (New-NvJasFile 's3/a.png' '3')) -Files @('s1/a.png', 's2/a.png', 's3/a.png') -Move
    New-NvJasCase 'a staged name with spaces' -Stage @((New-NvJasFile 'my shot (2).png' 'one')) -Files @('my shot (2).png') -Move
    New-NvJasCase 'a staged name in Hangul' -Stage @((New-NvJasFile "$hangul $hangul.png" 'one')) -Files @("$hangul $hangul.png") -Move
    New-NvJasCase 'a staged name with an astral character' -Stage @((New-NvJasFile "$smile pic.png" 'one')) -Files @("$smile pic.png") -Move
    New-NvJasCase 'a staged name of dashes and a dot' -Stage @((New-NvJasFile '-.-' 'one')) -Files @('-.-') -Move
    New-NvJasCase 'two staged dot files of one name' -Stage @((New-NvJasFile 's1/.env' '1'), (New-NvJasFile 's2/.env' '2')) -Files @('s1/.env', 's2/.env') -Move
    New-NvJasCase 'an empty name among the files' -Stage @((New-NvJasFile 'a.png' 'one')) -Files @('', 'a.png') -Move
    New-NvJasCase 'a staged file and a link of one name' -Prompt '![x](a.png)' -Queue @((New-NvJasFile 'a.png' 'linked')) -Stage @((New-NvJasFile 'a.png' 'staged')) -Files @('a.png') -Move
    New-NvJasCase 'staged files and links to others' -Prompt '![x](c.png) ![y](old1/d.png)' -Queue @((New-NvJasFile 'c.png' 'c'), (New-NvJasJob 'old1' @('d.png'))) `
        -Stage @((New-NvJasFile 'a.png' 'a'), (New-NvJasFile 'b.png' 'b')) -Files @('a.png', 'b.png') -Move
    New-NvJasCase 'five staged files' -Stage @(1..5 | ForEach-Object { New-NvJasFile "f$_.png" "t$_" }) -Files @(1..5 | ForEach-Object { "f$_.png" }) -Move
    New-NvJasCase 'a staged name that becomes the name of a linked file' -Prompt '![x](a-b.png)' -Queue @((New-NvJasFile 'a-b.png' 'linked')) -Stage @((New-NvJasFile 'a b.png' 'staged')) -Files @('a b.png') -Move
    New-NvJasCase 'a staged file and a title that is a link' -Title 'see [x](shot.png)' -Queue @((New-NvJasFile 'shot.png' 'linked')) -Stage @((New-NvJasFile 'a.png' 'staged')) -Files @('a.png') -Move

    # --- a copy that fails -------------------------------------------------------------------------------
    New-NvJasCase 'a staged file that is gone, moved' -Stage @((New-NvJasFile 'a.png' 'one')) -Files @('a.png', 'gone.png') -Move
    New-NvJasCase 'a staged file that is gone, copied' -Stage @((New-NvJasFile 'a.png' 'one')) -Files @('a.png', 'gone.png')
    New-NvJasCase 'a staged file that is gone, the first of two' -Stage @((New-NvJasFile 'b.png' 'one')) -Files @('gone.png', 'b.png') -Move
    New-NvJasCase 'a staged file that is gone, and a link in the prompt' -Prompt '![x](shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one')) -Files @('gone.png') -Move
    New-NvJasCase 'a staged file open elsewhere, moved' -Stage @((New-NvJasFile 'a.png' 'one'), (New-NvJasFile 'b.png' 'two')) -Files @('a.png', 'b.png') -Move -Lock @('s:b.png')
    New-NvJasCase 'a staged file open elsewhere, copied' -Stage @((New-NvJasFile 'a.png' 'one'), (New-NvJasFile 'b.png' 'two')) -Files @('a.png', 'b.png') -Lock @('s:b.png')
    New-NvJasCase 'a failed copy with other jobs in the queue' -Stage @((New-NvJasFile 'a.png' 'one')) -Files @('a.png', 'gone.png') -Move -Queue @(New-NvJasJob 'old1' @('shot.png'))

    # --- what is refused first -----------------------------------------------------------------------------------
    New-NvJasCase 'an empty prompt with a staged file: nothing is taken' -Prompt '  ' -Stage @((New-NvJasFile 'a.png' 'one')) -Files @('a.png') -Move
    New-NvJasCase 'a continue with a staged file' -Kind 'continue' -Prompt '' -Stage @((New-NvJasFile 'a.png' 'one')) -Files @('a.png') -Move
    New-NvJasCase 'a continue with a link in the chat''s title' -Kind 'continue' -Prompt '' -Title 'see [x](shot.png)' -Queue @((New-NvJasFile 'shot.png' 'one'))
} -Expect {
    param($In, $Name)
    $null = Enter-NvData $Name
    $q = $script:ChatqQueueDir
    $st = Join-Path (Split-Path -Parent $q) 'stage'
    $null = New-Item -ItemType Directory -Path $q, $st -Force
    Write-NvJasTree $st $In.stage
    Write-NvJasTree $q $In.queue
    $row = [pscustomobject]@{
        Provider = 'claude'; Id = '0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001'; Title = [string]$In.title; Titled = 'first message'
        Group = 'D--work-proj'; Path = 'C:\Users\x\.claude\projects\D--work-proj\0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001.jsonl'; When = '2026-10-19T18:00:00.0000000+09:00'
    }
    $info = @{ Cwd = 'D:\work\proj'; Mode = 'default'; Model = 'claude-opus-4-1'; CutOff = $false; Error = $null; Sandbox = $null; Network = $false; Effort = $null; SandboxUnknown = $null }
    $prompt = ([string]$In.prompt).Replace('%QF%', $q.Replace('\', '/')).Replace('%Q%', $q).Replace('%S%', $st)
    $call = @{ Row = $row; Info = $info; Kind = [string]$In.kind; Prompt = $prompt; Rule = 'picked'; JobHome = $null }
    $names = @(@($In.files) | ForEach-Object { [string]$_ })
    if ($names.Count) { $call['Sources'] = @{ Files = @($names | ForEach-Object { if ($_) { Join-Path $st ($_.Replace('/', '\')) } else { '' } }) } }
    if ($In.move) { $call['MoveSources'] = $true }
    if ($In.noLinks) { $call['NoLinks'] = $true }
    $held = @()
    try {
        foreach ($l in @($In.lock)) {
            $w = ([string]$l).Substring(2).Replace('/', '\')
            $path = Join-Path $(if (([string]$l).StartsWith('s:')) { $st } else { $q }) $w
            $held += , [IO.File]::Open($path, 'Open', 'Read', 'None')
        }
        $made = Use-NvCulture 'en-US' {
            Use-NvTimeZone 'UTC' {
                Use-NvClock '2026-10-19T20:30:15.2500000Z' { @(New-ChatqJob @call)[-1] }
            }
        }
    }
    finally { foreach ($h in $held) { $h.Dispose() } }
    $tok = { param($s) ConvertTo-NvJasToken ([string]$s) $q $st }
    $res = [ordered]@{ err = $null; files = @(); missed = @(); prompt = $null; queue = @(); stage = @(); log = @() }
    if ($made.Error) { $res.err = [ordered]@{ code = [string]$made.Code; text = (& $tok $made.Error) } }
    else {
        $res.files = @(foreach ($f in @($made.Files)) { [ordered]@{ name = [string]$f.Name; length = [int64]$f.Length } })
        $res.missed = @(foreach ($m in @($made.Missed)) { & $tok $m })
        $res.prompt = & $tok ([IO.File]::ReadAllText((Join-Path $q ([string]$made.Job.promptFile)), $script:NvUtf8))
    }
    $res.queue = @(foreach ($e in (Get-NvJasTree $q $q $st)) { & $tok $e })
    $res.stage = @(foreach ($e in (Get-NvJasTree $st $q $st)) { & $tok $e })
    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
    if (Test-Path -LiteralPath $lp) {
        $parts = [IO.File]::ReadAllText($lp, $script:NvUtf8).Split("`n")
        if ($parts[$parts.Count - 1] -eq '') { $parts = $parts[0..($parts.Count - 2)] }
        $res.log = @(foreach ($line in $parts) { [regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') })
    }
    return $res
}
