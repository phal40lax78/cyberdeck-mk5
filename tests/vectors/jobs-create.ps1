# tests/vectors/jobs-create.ps1: native/vectors/jobs-create.json - what
# New-ChatqJob (src/commands.ps1) writes for a chat already picked: the number
# (New-ChatqSeq), id and prompt file (New-ChatqJobSlot), the record
# (New-ChatqJobRecord with Set-ChatqProp), the .json, and the jobs.log line
# (Register-ChatqJob). Rust: chatq-core's jobstore::create_job, read by
# native/crates/chatq-core/tests/jobs_create_vectors.rs.
#
# An input is a call: zone (a Windows id) and utcOffsetMinutes, now (the fixed
# clock, a UTC stamp), the queue folder it starts with - files {name, text},
# written as UTF-8 (hidden: with the Hidden attribute), and dirs, folders;
# none given, no queue folder - and heldTitles, the text of data/held-titles.json; then New-ChatqJob's own
# arguments: row {provider, id, title, titled, group, path, when - the chat's
# time as the index holds it, an 'o' stamp in the zone's own offset, which is
# what chatWhen keeps as it is and a Rust writer makes from the instant}, info {cwd,
# mode, model, and when it has them, as Get-ChatqJobInfo gives a Codex chat's:
# sandbox, network, effort, sandboxUnknown}, kind (prompt or continue), prompt, rule, noLinks, set (an object:
# Set-ChatqProp's keys and values, in order), logNote, home (-JobHome, always
# given: null is "none"), and mode and model (-Mode, -Model), which only the
# refusals use. lockHeld holds data/job-numbers.lock open with no sharing for
# the whole call, so the call waits its 3 s out and takes the slot without it:
# that waits on the real clock, which no fixed clock can serve (Open-ChatqLock
# would never time out), so such a case's id, createdAt and history stamp are
# the real time's, and its answer says "<id>" and "<now>" for them.
#
# send is what the console's Send (Invoke-ChatConsoleSend) hands New-ChatqJob
# for its When choice: {when: next | turn | at | in, value: the box's text,
# notBefore: the instant as 'o' in UTC or null, first, sendNow}. The call's
# -NotBefore, -First and -SendNow are what ConvertFrom-ChatConsoleWhen answers
# for when and value, under the case's clock, zone and culture; the generator
# throws if that is not what notBefore, first and sendNow say, so they stay
# honest. A Rust writer puts the three on the record through `set` (they are
# in the 44, so each is replaced where it stands): first as the stamp the
# record's own createdAt has, notBefore and sendNow as given. Next is first
# and sendNow, In turn neither, At and In a notBefore. At is always a full
# date: a bare time is read on the PC's real day, which no clock seam reaches
# (jobs-when). Send's other arguments are rule 'picked', and for a Claude chat
# its mode and model, for a Codex chat its sandbox as mode and no model.
#
# shell marks what the shell's chatq hands New-ChatqJob beyond that: typed
# (-Typed), resolve {rule, score, runnerUp} (-Resolve, runnerUp the other
# chat's title), first and notBefore. The row's when is then given as it is
# written, whatever text the index holds. A Rust writer is given all of these
# as `chatqd job create` is (chatWhen, typed, score, runnerUp, first and
# notBefore through `set`, the resolve's rule as the rule); a whole score is
# the integer token from 5.1 and the float one from pwsh 7, as each writes it.
#
# The answer is {err, job, prompt, queue, log}. err is {code, text} for a
# refusal (New-ChatqJob's Code and Error), else null. job is the .json
# the call wrote, read back - its keys in the order written, which for the 44
# of New-ChatqJobRecord is the order of the record, then the keys -Set added
# (a Hashtable's order, which changes from one process to the next: here they
# are sorted ordinally, and a Rust writer holds them to that set, after the
# 44). Stamps are the strings written, which both
# PowerShells read back as strings here. prompt is the prompt file's text (it
# is UTF-8 with no mark, line breaks as given). queue is the queue folder's
# names, sorted ordinally (after the "<id>" of a lockHeld case is put in), a
# folder with a "/" after it. log is jobs.log cut
# at each "\n", the stamp (a time in 'o' form and two spaces) taken off the
# front of each line - a title with a line break in it leaves a line with none.
# A refusal writes nothing: queue is as it began, and log is empty.
#
# kind 'new' is New-ChatqJob -Kind new (the console's + New chat): input has no
# row and info but newChat {cwd, title, base, folders, files}: -Cwd and -Title,
# and what the case makes first - folders and files under <root>, the case's
# own folder, which cwd and base may name as "<root>" (a base is the folder
# [Environment]::CurrentDirectory is set to for the call: what a relative cwd is
# made absolute against), and the claude home, <root>\claude. Get-ChatqNewChatTarget
# picks the session id at random, and the id ends in its first four characters:
# the answer says "<sid>" for the one, "-<hex4>" for the other, and "<root>" and
# "<rootslug>" (Get-ChatSlug of it) for the folder wherever the case's own path
# is in it, in names too, before the queue folder's names are sorted. The
# generator throws unless the session id is a version 4 guid and the id ends in
# its first four characters. The answer has one more key, held: data/held-titles.json
# read back (null for none), its marks by the masked name, ordinally (the order
# the marks are written in is not held: pwsh 7 sorts them by culture text of a
# [datetime], see jobstore.rs) -
# Set-ChatqHeldTitleMark, which New-ChatqJob calls for a new job -Set put titleHeld
# on. Rust: create_new_chat_job, which also leaves to the step what it cannot be
# sure of (a network or device path, a drive-relative one, a name ending in a dot
# or a space, ...; a held-titles.json it would not write alike), so those are not
# cases; nor is the mark's cap of 200 (its answer would be 200 marks): a unit test
# holds it.
# newChat.sources are the console's staged files, names under <root>: -Sources
# @{ Files } with -MoveSources, so one that is not made is one that is gone. A case
# that has sources, or a link in its prompt or title that -NoLinks does not stop,
# answers three keys more - files, what the job's folder holds (name and length,
# Get-ChatqAttachments' order), and missed; with sources also left, those still
# where the case made them (none for a job made, all there were for a refusal).
# The editions differ in two places, which the answers hold apart: 5.1's Unicode table
# calls the soft hyphen U+00AD a dash, not a format character, so the title keeps it,
# and pwsh 7 reads a mark's stamp as a [datetime] and writes it back with its
# zero fraction digits cut ("...T00:00:00Z"), which 5.1 leaves a string.
# The case's folders need the drive C:\ for the drive's root.
#
# The ids are the clock's local time and the chat's first four characters; the
# default clock, 2026-10-19 20:30:15.25 UTC, is the next day in Seoul.
# What the vector leaves out: the chat with no id (its four digits are a
# guid's), a picked chat's attachments (jobs-attach-sync's), and a culture whose
# calendar is not the Gregorian (SPEC 'Differs on purpose').

# The oracle: ConvertFrom-ChatConsoleWhen, frozen from the WPF console's source
. (Join-Path $PSScriptRoot 'oracle\console.ps1')

function New-NvJobsCreateFile([string]$Name, [string]$Text, [switch]$Hidden) {
    $f = [ordered]@{ name = $Name; text = $Text }
    if ($Hidden) { $f['hidden'] = $true }
    return $f
}

function New-NvJobsCreateJob {
    # <File or Id>.json: a job as another process left it. $Seq and $Ended are
    # JSON text (4.5, "7", null); $Held puts titleHeld on it
    param([string]$Id, [string]$State = 'done', [string]$Seq = '1', [string]$PromptFile = '', [string]$Ended = 'null',
        [string]$Session = '', [string]$Title = 'an old job', [switch]$Held, [string]$Created = '2026-10-19T01:00:00.0000000Z', [string]$File)
    $t = '{"id":' + (ConvertTo-NvJson $Id -Compress) + ',"kind":"prompt","state":' + (ConvertTo-NvJson $State -Compress) + ',"seq":' + $Seq +
        ',"sessionId":' + $(if ($Session) { ConvertTo-NvJson $Session -Compress } else { 'null' }) +
        ',"title":' + (ConvertTo-NvJson $Title -Compress) +
        ',"promptFile":' + $(if ($PromptFile) { ConvertTo-NvJson $PromptFile -Compress } else { 'null' }) +
        ',"createdAt":"' + $Created + '","endedAt":' + $Ended
    if ($Held) { $t += ',"titleHeld":true' }
    return (New-NvJobsCreateFile $(if ($File) { $File } else { "$Id.json" }) ($t + '}'))
}

function New-NvJobsCreateCase {
    param([Parameter(Mandatory)][string]$Name, [string]$Zone = 'Korea Standard Time', [string]$Now = '2026-10-19T20:30:15.2500000Z',
        $Files, $Dirs, $HeldTitles, $Row, $Info, [string]$Kind = 'prompt', [string]$Prompt = 'Please fix the build.',
        $Rule, [switch]$NoLinks, $Set, $LogNote, $JobHome, $Mode, $Model, [switch]$LockHeld,
        [string]$When, [string]$WhenValue, [string]$NotBefore, [switch]$First, [switch]$SendNow, $NewChat,
        [switch]$Shell, $Typed, $Resolve)
    $in = [ordered]@{ zone = $Zone; utcOffsetMinutes = $(if ($Zone -eq 'UTC') { 0 } else { 540 }); now = $Now }
    if ($LockHeld) { $in['lockHeld'] = $true }
    if ($PSBoundParameters.ContainsKey('Files')) { $in['files'] = @($Files) }
    if ($PSBoundParameters.ContainsKey('Dirs')) { $in['dirs'] = @($Dirs) }
    if ($PSBoundParameters.ContainsKey('HeldTitles')) { $in['heldTitles'] = [string]$HeldTitles }
    if ($NewChat) { $in['newChat'] = $NewChat }
    else {
        $r = [ordered]@{
            provider = 'claude'; id = '0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001'; title = 'Fix the build'; titled = 'first message'
            group = 'D--work-proj'; path = 'C:\Users\x\.claude\projects\D--work-proj\0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001.jsonl'
            when = $(if ($Zone -eq 'UTC') { '2026-10-19T09:00:00.0000000+00:00' } else { '2026-10-19T18:00:00.0000000+09:00' })
        }
        if ($Row) { foreach ($k in @($Row.Keys)) { $r[$k] = $Row[$k] } }
        $in['row'] = $r
        $i = [ordered]@{ cwd = 'D:\work\proj'; mode = 'default'; model = 'claude-opus-4-1' }
        if ($Info) { foreach ($k in @($Info.Keys)) { $i[$k] = $Info[$k] } }
        $in['info'] = $i
    }
    $in['kind'] = $Kind
    $in['prompt'] = $Prompt
    $in['rule'] = $Rule
    $in['noLinks'] = [bool]$NoLinks
    if ($PSBoundParameters.ContainsKey('Set')) { $in['set'] = $Set }
    if ($PSBoundParameters.ContainsKey('LogNote')) { $in['logNote'] = [string]$LogNote }
    $in['home'] = $JobHome
    if ($Shell) {
        $in['shell'] = $true
        if ($null -ne $Typed) { $in['typed'] = [string]$Typed }
        if ($Resolve) { $in['resolve'] = $Resolve }
        if ($First) { $in['first'] = $true }
        if ($NotBefore) { $in['notBefore'] = $NotBefore }
    }
    if ($PSBoundParameters.ContainsKey('Mode')) { $in['mode'] = [string]$Mode }
    if ($PSBoundParameters.ContainsKey('Model')) { $in['model'] = [string]$Model }
    if ($When) {
        $in['send'] = [ordered]@{ when = $When; value = $(if ($PSBoundParameters.ContainsKey('WhenValue')) { $WhenValue } else { $null })
            notBefore = $(if ($NotBefore) { $NotBefore } else { $null }); first = [bool]$First; sendNow = [bool]$SendNow }
    }
    return [ordered]@{ name = $Name; input = $in }
}

function Get-NvJobsCreateChars([int[]]$Codes) {
    return (-join @(foreach ($c in $Codes) { [char]$c }))
}

function New-NvJobsCreateNewChat {
    # a new chat's input: cwd and base (the process's folder a relative cwd is
    # made absolute against) may hold <root>, the case's own folder; folders
    # and files are made under it first; sources are the staged files a Send
    # moves in, named under <root> too
    param([string]$Cwd, [string]$Title, [string]$Base, [string[]]$Folders, [string[]]$Files, [string[]]$Sources)
    $o = [ordered]@{ cwd = $Cwd; title = $Title; base = $Base; folders = @($Folders); files = @($Files) }
    if ($Sources) { $o['sources'] = @($Sources) }
    return $o
}

function ConvertTo-NvJobsCreateMasked {
    # $Value with every string - names too - put through the masks, each a
    # (from, to) pair, in order
    param($Value, $Masks)
    if ($Value -is [string]) {
        $s = $Value
        foreach ($m in $Masks) { $s = $s.Replace([string]$m[0], [string]$m[1]) }
        return $s
    }
    if ($Value -is [System.Collections.IDictionary]) {
        $o = [ordered]@{}
        foreach ($k in @($Value.Keys)) { $o[[string](ConvertTo-NvJobsCreateMasked ([string]$k) $Masks)] = ConvertTo-NvJobsCreateMasked $Value[$k] $Masks }
        return , $o
    }
    if ($Value -is [pscustomobject]) {
        $o = [ordered]@{}
        foreach ($p in $Value.PSObject.Properties) { $o[[string](ConvertTo-NvJobsCreateMasked ([string]$p.Name) $Masks)] = ConvertTo-NvJobsCreateMasked $p.Value $Masks }
        return , $o
    }
    if ($Value -is [System.Collections.IEnumerable]) {
        $a = New-Object System.Collections.Generic.List[object]
        foreach ($x in $Value) { $a.Add((ConvertTo-NvJobsCreateMasked $x $Masks)) }
        return , $a.ToArray()
    }
    return $Value
}

Register-NvVector -Name 'jobs-create' -About 'New-ChatqJob (src/commands.ps1) for a chat already picked, with -Info: New-ChatqSeq, New-ChatqJobSlot, New-ChatqJobRecord, Set-ChatqProp, Register-ChatqJob, Get-ChatqSafeName and Get-ChatqHeldTitle (src/queue.ps1) as it runs them. input: the clock (now, zone), the queue folder it starts with (files, dirs), data/held-titles.json (heldTitles), and the call (row, info, kind, prompt, rule, noLinks, set, logNote, home, and mode and model, which only the refusals use). lockHeld holds data/job-numbers.lock for the call, which waits its 3 s on the real clock, so its id and stamps answer "<id>" and "<now>". expect: {err: {code, text} for a refusal, else null; job: the .json written, read back, its keys in the order written - the 44 of New-ChatqJobRecord, then the -Set keys that are new, sorted ordinally (their real order is a Hashtable''s, so only the set is held to); prompt: the prompt file''s text; queue: the queue folder''s names, sorted ordinally after "<id>" is put in, a folder with a slash after it; log: jobs.log''s lines split at the line break, a leading stamp (a time and two spaces) cut off}. kind new (input.newChat: the folder, title, base, folders and files the case makes, and sources, the staged files under <root> that -Sources @{ Files } -MoveSources moves in; no row, info) is New-ChatqJob -Kind new: Get-ChatqNewChatTarget, Format-ChatqNewChatTitle, Format-ChatTitle, Get-ChatSlug and Set-ChatqHeldTitleMark, its session id, id''s last four characters and the case''s folder masked as <sid>, -<hex4>, <root> and <rootslug>, and expect.held the marks file read back; a case with sources, or with a link -NoLinks does not stop, has files (name, length: the job''s folder) and missed too, and with sources left (those still there). Rust: jobstore::create_job, and for kind new jobstore::create_new_chat_job' -Cases {
    $chat = '0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001'
    $emoji = [char]::ConvertFromUtf32(0x1F600)
    $hangul = Get-NvJobsCreateChars 0xD55C, 0xAE00
    $x48 = 'x' * 48

    # the clock and the zone: ids are local time, stamps are UTC
    New-NvJobsCreateCase 'an empty queue'
    New-NvJobsCreateCase 'an empty queue, UTC' -Zone 'UTC'
    New-NvJobsCreateCase 'a clock of 100 ns ticks' -Now '2026-10-19T20:30:15.1234567Z'
    New-NvJobsCreateCase 'a clock on a whole second, UTC' -Zone 'UTC' -Now '2026-10-19T20:30:15.0000000Z'
    New-NvJobsCreateCase 'a clock at local midnight' -Now '2026-12-31T15:00:00.0000000Z'
    New-NvJobsCreateCase 'a clock at 13:05:09 in the afternoon, UTC' -Zone 'UTC' -Now '2026-03-04T13:05:09.5000000Z'

    # the number: open jobs, and the prompt files nothing claims
    New-NvJobsCreateCase 'queued, running, needs-input and done jobs' -Files @(
        (New-NvJobsCreateJob 'j-queued' 'queued' '3'),
        (New-NvJobsCreateJob 'j-running' 'running' '7'),
        (New-NvJobsCreateJob 'j-needs' 'needs-input' '5'),
        (New-NvJobsCreateJob 'j-done' 'done' '20'))
    New-NvJobsCreateCase 'a done job is no number, its prompt file claimed' -Files @(
        (New-NvJobsCreateJob 'j-done' 'done' '9' '#9 old.md'),
        (New-NvJobsCreateFile '#9 old.md' 'sent'))
    New-NvJobsCreateCase 'a claim is read in any case' -Files @(
        (New-NvJobsCreateJob 'j-done' 'done' '4' '#4 FIX THE BUILD.md'),
        (New-NvJobsCreateFile '#4 Fix the build.md' 'sent'))
    New-NvJobsCreateCase 'a prompt file no job claims' -Files @(
        (New-NvJobsCreateJob 'j-done' 'done' '3' '#3 old.md'),
        (New-NvJobsCreateFile '#9 orphan.md' 'an editor tab is open on it'))
    New-NvJobsCreateCase 'a file claimed by an open job counts through the job' -Files @(
        (New-NvJobsCreateJob 'j-queued' 'queued' '4' '#4 a.md'),
        (New-NvJobsCreateFile '#4 a.md' 'x'),
        (New-NvJobsCreateFile '#12 orphan.md' 'x'))
    New-NvJobsCreateCase 'names that are no number' -Files @(
        (New-NvJobsCreateFile '#x notes.md' 'x'),
        (New-NvJobsCreateFile '#1234567890 ten digits.md' 'x'),
        (New-NvJobsCreateFile '#12.md' 'x'),
        (New-NvJobsCreateFile '# 3 spaced.md' 'x'),
        (New-NvJobsCreateFile 'no hash 50 a.md' 'x')) -Dirs @('#8 a folder')
    # Get-ChildItem without -Force leaves a Hidden file out
    New-NvJobsCreateCase 'a hidden prompt file is no number' -Files @(
        (New-NvJobsCreateFile '#9 hidden.md' 'x' -Hidden),
        (New-NvJobsCreateFile '#4 shown.md' 'x'))
    New-NvJobsCreateCase 'names that are a number' -Files @(
        (New-NvJobsCreateFile '#007 zeros.md' 'x'),
        (New-NvJobsCreateFile '#5  two spaces.md' 'x'),
        (New-NvJobsCreateFile '#3 a.txt' 'x'))
    New-NvJobsCreateCase 'a nine-digit number' -Files @((New-NvJobsCreateFile '#999999999 big.md' 'x'))
    New-NvJobsCreateCase 'an open job''s seq as a string' -Files @((New-NvJobsCreateJob 'j-queued' 'queued' '"7"'))
    New-NvJobsCreateCase 'an open job''s seq as 4.5' -Files @((New-NvJobsCreateJob 'j-queued' 'queued' '4.5'))
    New-NvJobsCreateCase 'an open job''s seq as 5.5' -Files @((New-NvJobsCreateJob 'j-queued' 'queued' '5.5'))
    New-NvJobsCreateCase 'an open job''s seq as the string 2.5' -Files @((New-NvJobsCreateJob 'j-queued' 'queued' '"2.5"'))
    New-NvJobsCreateCase 'a done job''s seq as a string' -Files @((New-NvJobsCreateJob 'j-done' 'done' '"7"'))

    # a failed job holds its number for 12 h after it ended
    New-NvJobsCreateCase 'failed, ended inside 12 h' -Files @((New-NvJobsCreateJob 'j-failed' 'failed' '6' '' '"2026-10-19T08:30:16.2500000Z"'))
    New-NvJobsCreateCase 'failed, ended exactly 12 h ago' -Files @((New-NvJobsCreateJob 'j-failed' 'failed' '6' '' '"2026-10-19T08:30:15.2500000Z"'))
    New-NvJobsCreateCase 'failed, ended outside 12 h' -Files @((New-NvJobsCreateJob 'j-failed' 'failed' '6' '' '"2026-10-19T08:30:14.2500000Z"'))
    New-NvJobsCreateCase 'failed, ended inside 12 h, UTC' -Zone 'UTC' -Files @((New-NvJobsCreateJob 'j-failed' 'failed' '6' '' '"2026-10-19T08:30:16.2500000Z"'))
    New-NvJobsCreateCase 'failed, ended outside 12 h, UTC' -Zone 'UTC' -Files @((New-NvJobsCreateJob 'j-failed' 'failed' '6' '' '"2026-10-19T08:30:14.2500000Z"'))
    New-NvJobsCreateCase 'failed, ended inside 12 h by an offset time' -Files @((New-NvJobsCreateJob 'j-failed' 'failed' '6' '' '"2026-10-19T17:30:16.2500000+09:00"'))
    New-NvJobsCreateCase 'failed, no end time' -Files @((New-NvJobsCreateJob 'j-failed' 'failed' '6'))
    New-NvJobsCreateCase 'failed, an end time that is no time' -Files @((New-NvJobsCreateJob 'j-failed' 'failed' '6' '' '"not a time"'))
    New-NvJobsCreateCase 'failed, ended in the future' -Files @((New-NvJobsCreateJob 'j-failed' 'failed' '6' '' '"2026-10-20T08:00:00.0000000Z"'))

    # the files in the queue folder that are no job
    New-NvJobsCreateCase 'a job file that does not parse' -Files @(
        (New-NvJobsCreateFile 'broken.json' '{"id":"broken","seq":99'),
        (New-NvJobsCreateJob 'j-queued' 'queued' '2'))
    New-NvJobsCreateCase 'a folder named like a job file' -Dirs @('j-folder.json') -Files @((New-NvJobsCreateJob 'j-queued' 'queued' '2'))

    # the id: the clock and four characters, then -2, -3
    New-NvJobsCreateCase 'an id taken by a job file' -Files @((New-NvJobsCreateJob '20261020-053015-0c0c' 'done' '3'))
    New-NvJobsCreateCase 'an id taken by a job file named otherwise' -Files @((New-NvJobsCreateJob 'other' 'done' '3' -File '20261020-053015-0c0c.json'))
    New-NvJobsCreateCase 'an id taken by a folder' -Dirs @('20261020-053015-0c0c')
    New-NvJobsCreateCase 'an id and -2 taken, so -3' -Dirs @('20261020-053015-0c0c-2') -Files @((New-NvJobsCreateJob '20261020-053015-0c0c' 'done' '3'))
    New-NvJobsCreateCase 'an id taken, UTC' -Zone 'UTC' -Files @((New-NvJobsCreateJob '20261019-203015-0c0c' 'done' '3'))
    New-NvJobsCreateCase 'an id of another second is free' -Files @((New-NvJobsCreateJob '20261020-053014-0c0c' 'done' '3'))
    New-NvJobsCreateCase 'a chat id of two characters' -Row @{ id = 'ab' }
    New-NvJobsCreateCase 'a chat id of four characters' -Row @{ id = 'wxyz' }
    New-NvJobsCreateCase 'a chat id in capitals' -Row @{ id = 'ABCD-EF01' }
    New-NvJobsCreateCase 'a chat id that is no hex' -Row @{ id = 'ses_sion-1' }

    # the prompt file: a done job keeps its file, so the new one is (2), then (3)
    New-NvJobsCreateCase 'a prompt file taken' -Files @(
        (New-NvJobsCreateJob 'j-done' 'done' '1' '#1 Fix the build.md'),
        (New-NvJobsCreateFile '#1 Fix the build.md' 'sent'))
    New-NvJobsCreateCase 'a prompt file taken, and the next' -Files @(
        (New-NvJobsCreateJob 'j-done1' 'done' '1' '#1 Fix the build.md'),
        (New-NvJobsCreateFile '#1 Fix the build.md' 'sent'),
        (New-NvJobsCreateJob 'j-done2' 'done' '1' '#1 Fix the build (2).md'),
        (New-NvJobsCreateFile '#1 Fix the build (2).md' 'sent'))
    New-NvJobsCreateCase 'a prompt file taken, in another case' -Files @(
        (New-NvJobsCreateJob 'j-done' 'done' '1' '#1 fix the build.md'),
        (New-NvJobsCreateFile '#1 fix the build.md' 'sent'))
    New-NvJobsCreateCase 'a prompt file taken of another name is free' -Files @(
        (New-NvJobsCreateJob 'j-done' 'done' '1' '#1 Another chat.md'),
        (New-NvJobsCreateFile '#1 Another chat.md' 'sent'))

    # Get-ChatqSafeName: the file's name from the chat's title
    New-NvJobsCreateCase 'a title of every reserved character' -Row @{ title = 'a\b/c:d*e?f"g<h>i|j%k^l&m!n' }
    New-NvJobsCreateCase 'a title with apostrophes, brackets and a hash' -Row @{ title = "it's [a] (b) #c {d} ~e `$f @g +h =i ;j ,k" }
    New-NvJobsCreateCase 'a title with controls' -Row @{ title = ('a' + (Get-NvJobsCreateChars 0, 1, 0x1F) + 'b' + [char]0x7F + 'c') }
    New-NvJobsCreateCase 'a title with tabs and line breaks' -Row @{ title = "a`tb`r`nc`nd`ve`ff" }
    New-NvJobsCreateCase 'a title with runs of spaces' -Row @{ title = 'a   b    c  d' }
    New-NvJobsCreateCase 'a title with no-break and ideographic spaces' -Row @{ title = ('a' + (Get-NvJobsCreateChars 0xA0) + 'b' + (Get-NvJobsCreateChars 0x3000, 0x3000) + 'c' + (Get-NvJobsCreateChars 0xA0, 0x20, 0x3000) + 'd') }
    New-NvJobsCreateCase 'a title with the other Unicode spaces' -Row @{ title = ('a' + (Get-NvJobsCreateChars 0x85) + 'b' + (Get-NvJobsCreateChars 0x2028) + 'c' + (Get-NvJobsCreateChars 0x2029) + 'd' + (Get-NvJobsCreateChars 0x2003, 0x2009) + 'e' + (Get-NvJobsCreateChars 0x202F, 0x205F, 0x1680) + 'f') }
    New-NvJobsCreateCase 'a title with spaces at its ends' -Row @{ title = ((Get-NvJobsCreateChars 0xA0, 0x20, 0x3000) + 'padded title' + (Get-NvJobsCreateChars 0x3000, 0x20, 0xA0)) }
    New-NvJobsCreateCase 'a title with characters that are no space' -Row @{ title = ('a' + (Get-NvJobsCreateChars 0x200B) + 'b' + (Get-NvJobsCreateChars 0xFEFF) + 'c' + (Get-NvJobsCreateChars 0x2060, 0xAD) + 'd') }
    New-NvJobsCreateCase 'a title of 60 characters' -Row @{ title = ('abcdefghij' * 6) }
    New-NvJobsCreateCase 'a title of 50 characters' -Row @{ title = ('abcdefghij' * 5) }
    New-NvJobsCreateCase 'a title of 51 characters' -Row @{ title = (('abcdefghij' * 5) + 'k') }
    New-NvJobsCreateCase 'a title cut before a space' -Row @{ title = (('x' * 49) + ' tail') }
    New-NvJobsCreateCase 'a title cut after dots' -Row @{ title = (('x' * 47) + '....tail') }
    New-NvJobsCreateCase 'a title cut after dots and spaces' -Row @{ title = (('x' * 46) + '. . . . tail') }
    New-NvJobsCreateCase 'a title ending in dots and spaces' -Row @{ title = 'Fix the build. . .' }
    New-NvJobsCreateCase 'a title of dots' -Row @{ title = '...' }
    New-NvJobsCreateCase 'an empty title' -Row @{ title = '' }
    New-NvJobsCreateCase 'a title with spaces at its ends, as it is' -Row @{ title = '  padded title  ' }
    New-NvJobsCreateCase 'a title with an emoji ending at the cut' -Row @{ title = ($x48 + $emoji + 'tail') }
    New-NvJobsCreateCase 'a title with emoji before the cut' -Row @{ title = (($emoji * 10) + ('y' * 40) + 'tail') }
    New-NvJobsCreateCase 'a Korean title' -Row @{ title = ($hangul + ' ' + (Get-NvJobsCreateChars 0xC81C, 0xBAA9)) }
    New-NvJobsCreateCase 'a Korean title of 60 characters' -Row @{ title = ($hangul * 30) }
    New-NvJobsCreateCase 'a title with a double dash' -Row @{ title = 'fix -- the build --> now' }
    New-NvJobsCreateCase 'a title of dashes' -Row @{ title = 'a-b--c---d----e' }
    New-NvJobsCreateCase 'a title with a double dash, a Korean prompt' -Row @{ title = 'a--b' } -Prompt ($hangul + ' ' + $emoji)

    # the prompt
    New-NvJobsCreateCase 'a prompt with line breaks, Korean and an emoji' -Prompt ("First line`r`nsecond line`n`n  third`tline`n" + $hangul + ' ' + $emoji + "`n")
    New-NvJobsCreateCase 'a prompt with a link kept' -Prompt 'see [the doc](https://example.com/a) and ![img](https://example.com/b.png)'
    New-NvJobsCreateCase 'a prompt with a link, no links' -NoLinks -Prompt 'see [the doc](https://example.com/a) and ![img](x.png) and a](b'
    New-NvJobsCreateCase 'a prompt of a zero-width space' -Prompt (Get-NvJobsCreateChars 0x200B)
    # .NET's white space ends at U+0085, U+00A0 and the Z categories: the
    # separators U+001C to U+001F are not in it, so these are a prompt
    New-NvJobsCreateCase 'a prompt of separator controls' -Prompt (Get-NvJobsCreateChars 0x1C, 0x1D, 0x1E, 0x1F)
    New-NvJobsCreateCase 'a prompt of one character' -Prompt 'x'

    # the kind and the rule
    New-NvJobsCreateCase 'a continue' -Kind 'continue' -Prompt '' -Rule 'continue'
    New-NvJobsCreateCase 'a continue with a prompt and no links' -Kind 'continue' -Prompt 'ignored ](x' -NoLinks -Rule 'continue'
    New-NvJobsCreateCase 'a continue, UTC' -Kind 'continue' -Prompt '' -Rule 'continue' -Zone 'UTC'
    New-NvJobsCreateCase 'a prompt with a rule' -Rule 'phone'
    New-NvJobsCreateCase 'a prompt with an empty rule' -Rule ''

    # a restart's prompt
    New-NvJobsCreateCase 'a restart with links' -Rule 'restart' -NoLinks -Set ([ordered]@{ restartUuid = 'u-123' }) -LogNote 'after a restart' `
        -Prompt ("The restart cut these off:`n- [a](b)`n- ![shot](shot.png)`n- plain](text`n")
    New-NvJobsCreateCase 'a restart with no uuid' -Rule 'restart' -NoLinks -Set ([ordered]@{}) -LogNote 'after a restart' -Prompt 'A background agent did not come back.'

    # an auto-continue's keys: the four are in the record, so they replace
    $auto = [ordered]@{ auto = $true; cutUuid = 'cut-9'; deferUntil = '2026-10-19T21:00:00.0000000Z'; deferWhy = 'vscode' }
    New-NvJobsCreateCase 'an auto continue' -Kind 'continue' -Prompt '' -Rule 'auto' -Set $auto -LogNote 'auto - limit 12:40, resets 13:00'
    New-NvJobsCreateCase 'an auto continue, nulls' -Kind 'continue' -Prompt '' -Rule 'auto' -Set ([ordered]@{ auto = $true; cutUuid = $null; deferUntil = $null; deferWhy = $null })
    New-NvJobsCreateCase 'keys set in another case' -Set ([ordered]@{ AUTO = $true; Cutuuid = 'c'; DEFERWHY = 'background' })
    New-NvJobsCreateCase 'a key set that the record has first' -Set ([ordered]@{ title = 'renamed'; sendNow = $true; attempts = 2; history = @() })
    New-NvJobsCreateCase 'keys set that are new' -Set ([ordered]@{ zeta = 1; alpha = 'x' })
    New-NvJobsCreateCase 'a key set that is new, of each kind' -Set ([ordered]@{ flag = $false; count = 3; words = 'a b'; nothing = $null })
    New-NvJobsCreateCase 'a key set in an empty set' -Set ([ordered]@{})
    New-NvJobsCreateCase 'keys set, replaced and new' -Set ([ordered]@{ Title = 'Renamed'; extra = 'e' })

    # the log line's note
    New-NvJobsCreateCase 'a log note' -LogNote 'a note, with a comma'
    New-NvJobsCreateCase 'an empty log note' -LogNote ''

    # the home
    New-NvJobsCreateCase 'a home' -JobHome 'C:\Users\x\.claude-work'
    New-NvJobsCreateCase 'an empty home' -JobHome ''
    New-NvJobsCreateCase 'a home with a Korean name' -JobHome ('C:\Users\' + $hangul)

    # the chat
    New-NvJobsCreateCase 'no chat time' -Row @{ when = $null }
    New-NvJobsCreateCase 'a chat time of another day with ticks' -Row @{ when = '2026-10-18T23:45:10.1234567+09:00' }
    New-NvJobsCreateCase 'a chat time, UTC' -Zone 'UTC' -Row @{ when = '2026-10-18T23:45:10.1234567+00:00' }
    New-NvJobsCreateCase 'a chat path of nothing' -Row @{ path = '' }
    New-NvJobsCreateCase 'a chat group of nothing' -Row @{ group = '' }
    New-NvJobsCreateCase 'no model' -Info @{ model = $null }
    New-NvJobsCreateCase 'no mode' -Info @{ mode = $null }
    New-NvJobsCreateCase 'a mode and a model of their own' -Info @{ mode = 'acceptEdits'; model = 'claude-sonnet-4-5' }
    New-NvJobsCreateCase 'a working folder with a Korean name' -Info @{ cwd = ('D:\work\' + $hangul) }
    New-NvJobsCreateCase 'a codex chat' -Row @{ provider = 'codex'; titled = 'thread name'; path = 'C:\Users\x\.codex\sessions\rollout-1.jsonl' } -Info @{ mode = 'workspace-write'; model = 'gpt-5' } -JobHome 'C:\Users\x\.codex'
    New-NvJobsCreateCase 'a codex chat with its sandbox, network and effort' -Row @{ provider = 'codex'; titled = 'thread name'; path = 'C:\Users\x\.codex\sessions\rollout-1.jsonl' } `
        -Info ([ordered]@{ mode = 'danger-full-access'; sandbox = 'danger-full-access'; network = $true; effort = 'high'; model = 'gpt-5' }) -JobHome 'C:\Users\x\.codex'
    New-NvJobsCreateCase 'a codex chat whose sandbox codex does not take' -Row @{ provider = 'codex'; titled = 'thread name' } `
        -Info ([ordered]@{ mode = 'workspace-write'; sandbox = 'workspace-write'; sandboxUnknown = 'managed'; effort = ''; model = $null })
    New-NvJobsCreateCase 'a codex chat run in a sandbox of its own' -Row @{ provider = 'codex'; titled = 'thread name' } -Mode 'read-only' `
        -Info ([ordered]@{ mode = 'workspace-write'; sandbox = 'workspace-write'; effort = 'low' })
    New-NvJobsCreateCase 'a claude chat named in capitals' -Row @{ provider = 'Claude' }
    $tr = 'C:\Users\x\.gemini\antigravity\brain\0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001\.system_generated\logs\transcript.jsonl'
    New-NvJobsCreateCase 'an antigravity chat' -Row @{ provider = 'antigravity'; titled = 'first message'; path = $tr } -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false; model = $null }) -JobHome $null
    New-NvJobsCreateCase 'an antigravity chat in capitals' -Row @{ provider = 'Antigravity'; path = $tr } -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false }) -JobHome $null
    New-NvJobsCreateCase 'an antigravity chat with a model' -Row @{ provider = 'antigravity'; path = $tr } -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false; model = 'gemini-3-pro' }) -JobHome $null
    New-NvJobsCreateCase 'an antigravity chat run in plan' -Row @{ provider = 'antigravity'; path = $tr } -Mode 'plan' -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false }) -JobHome $null
    New-NvJobsCreateCase 'an antigravity chat run in acceptEdits' -Row @{ provider = 'antigravity'; path = $tr } -Mode 'acceptEdits' -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false }) -JobHome $null
    New-NvJobsCreateCase 'an antigravity chat, a model of its own' -Row @{ provider = 'antigravity'; path = $tr } -Model '  gemini-3-flash  ' -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false; model = 'gemini-3-pro' }) -JobHome $null
    New-NvJobsCreateCase 'an antigravity chat, a working folder with a Korean name' -Row @{ provider = 'antigravity'; path = $tr } -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false; cwd = ('D:\work\' + $hangul) }) -JobHome $null
    New-NvJobsCreateCase 'an antigravity chat, no path' -Row @{ provider = 'antigravity' } -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false }) -JobHome $null

    # Get-ChatqHeldTitle: a phone-made chat keeps its neutral title
    New-NvJobsCreateCase 'a held title from a job' -Files @((New-NvJobsCreateJob 'j-held' 'queued' '1' '' 'null' $chat 'phone chat 14:02' -Held))
    New-NvJobsCreateCase 'a held title from a done job' -Files @((New-NvJobsCreateJob 'j-held' 'done' '1' '' 'null' $chat 'phone chat 14:02' -Held))
    New-NvJobsCreateCase 'a held title from a job, a continue' -Kind 'continue' -Prompt '' -Rule 'continue' -Files @((New-NvJobsCreateJob 'j-held' 'queued' '1' '' 'null' $chat 'phone chat 14:02' -Held))
    New-NvJobsCreateCase 'a held title from a job, in another case of the id' -Files @((New-NvJobsCreateJob 'j-held' 'queued' '1' '' 'null' $chat.ToUpper() 'phone chat 14:02' -Held))
    New-NvJobsCreateCase 'a held title from the older of two jobs' -Files @(
        (New-NvJobsCreateJob 'j-a' 'done' '2' '' 'null' $chat 'second' -Held -Created '2026-10-19T03:00:00.0000000Z'),
        (New-NvJobsCreateJob 'j-b' 'done' '1' '' 'null' $chat 'first' -Held -Created '2026-10-19T02:00:00.0000000Z'))
    New-NvJobsCreateCase 'a held title with an auto set' -Kind 'continue' -Prompt '' -Rule 'auto' -Set $auto `
        -Files @((New-NvJobsCreateJob 'j-held' 'queued' '1' '' 'null' $chat 'phone chat 14:02' -Held))
    New-NvJobsCreateCase 'a held title from the file' -HeldTitles ('{"' + $chat + '":{"title":"phone chat 09:00","at":"2026-10-19T00:00:00.0000000Z"}}')
    New-NvJobsCreateCase 'a held title from the file, in another case of the id' -HeldTitles ('{"' + $chat.ToUpper() + '":{"title":"phone chat 09:00","at":"2026-10-19T00:00:00.0000000Z"}}')
    New-NvJobsCreateCase 'a held title from a job before the file' -HeldTitles ('{"' + $chat + '":{"title":"from the file","at":"2026-10-19T00:00:00.0000000Z"}}') `
        -Files @((New-NvJobsCreateJob 'j-held' 'queued' '1' '' 'null' $chat 'from the job' -Held))
    New-NvJobsCreateCase 'a held title of the file with no title' -HeldTitles ('{"' + $chat + '":{"title":"","at":"2026-10-19T00:00:00.0000000Z"}}')
    New-NvJobsCreateCase 'a held title of the file for another chat' -HeldTitles '{"another-chat":{"title":"phone chat 09:00","at":"2026-10-19T00:00:00.0000000Z"}}'
    New-NvJobsCreateCase 'a held title of a file that does not parse' -HeldTitles '{"x":'
    New-NvJobsCreateCase 'a chat Claude titled, a job holds one' -Row @{ titled = 'auto' } -Files @((New-NvJobsCreateJob 'j-held' 'queued' '1' '' 'null' $chat 'phone chat 14:02' -Held))
    New-NvJobsCreateCase 'a chat renamed, the file holds one' -Row @{ titled = 'renamed' } -HeldTitles ('{"' + $chat + '":{"title":"phone chat 09:00","at":"2026-10-19T00:00:00.0000000Z"}}')
    New-NvJobsCreateCase 'a job that holds no title' -Files @((New-NvJobsCreateJob 'j-plain' 'queued' '1' '' 'null' $chat 'plain title'))
    New-NvJobsCreateCase 'a job of another chat holds a title' -Files @((New-NvJobsCreateJob 'j-held' 'queued' '1' '' 'null' 'another-chat' 'phone chat 14:02' -Held))
    New-NvJobsCreateCase 'a codex chat holds no title' -Row @{ provider = 'codex' } -Info @{ mode = 'workspace-write' } `
        -HeldTitles ('{"' + $chat + '":{"title":"phone chat 09:00","at":"2026-10-19T00:00:00.0000000Z"}}') `
        -Files @((New-NvJobsCreateJob 'j-held' 'queued' '1' '' 'null' $chat 'phone chat 14:02' -Held))
    New-NvJobsCreateCase 'a held title with dashes' -HeldTitles ('{"' + $chat + '":{"title":"phone -- chat","at":"2026-10-19T00:00:00.0000000Z"}}')

    # what is refused, in the order it is checked
    $seed = @((New-NvJobsCreateJob 'j-done' 'done' '3'))
    New-NvJobsCreateCase 'refused: a model with a space' -Model 'opus 4' -Files $seed
    New-NvJobsCreateCase 'refused: a model with a quote' -Model 'opus"4' -Files $seed
    New-NvJobsCreateCase 'refused: a model with a percent sign' -Model 'opus%4' -Files $seed
    New-NvJobsCreateCase 'refused: a model with a tab and spaces round it' -Model " a`tb " -Files $seed
    New-NvJobsCreateCase 'refused: a model, before the provider' -Model 'opus 4' -Row @{ provider = 'gemini' } -Files $seed
    New-NvJobsCreateCase 'refused: a provider' -Row @{ provider = 'gemini' } -Files $seed
    New-NvJobsCreateCase 'refused: a provider of nothing' -Row @{ provider = '' } -Files $seed
    New-NvJobsCreateCase 'refused: a provider, before the mode' -Row @{ provider = 'gemini' } -Mode 'plan' -Files $seed
    New-NvJobsCreateCase 'refused: a codex sandbox for a claude chat' -Mode 'workspace-write' -Files $seed
    New-NvJobsCreateCase 'refused: a claude mode for a codex chat' -Row @{ provider = 'codex' } -Mode 'plan' -Files $seed
    New-NvJobsCreateCase 'refused: a sandbox in another case for a codex chat' -Row @{ provider = 'codex' } -Mode 'Read-Only' -Files $seed
    New-NvJobsCreateCase 'refused: a claude mode for an antigravity chat' -Row @{ provider = 'antigravity' } -Mode 'bypassPermissions' -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false }) -JobHome $null -Files $seed
    New-NvJobsCreateCase 'refused: a codex sandbox for an antigravity chat' -Row @{ provider = 'antigravity' } -Mode 'read-only' -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false }) -JobHome $null -Files $seed
    New-NvJobsCreateCase 'refused: a model with a space, for an antigravity chat' -Row @{ provider = 'antigravity' } -Model 'gemini 3' -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false }) -JobHome $null -Files $seed
    New-NvJobsCreateCase 'refused: a provider the walk finds and nothing can run' -Row @{ provider = 'gemini' } -Mode 'plan' -Files $seed
    New-NvJobsCreateCase 'refused: a mode, before the prompt' -Mode 'workspace-write' -Prompt '' -Files $seed
    New-NvJobsCreateCase 'refused: an empty prompt' -Prompt '' -Files $seed
    New-NvJobsCreateCase 'refused: a prompt of white space' -Prompt " `t`r`n " -Files $seed
    New-NvJobsCreateCase 'refused: a prompt of Unicode spaces' -Prompt (Get-NvJobsCreateChars 0xA0, 0x3000, 0x2003, 0x85, 0x2028) -Files $seed
    New-NvJobsCreateCase 'refused: an empty prompt with no queue' -Prompt ''

    # Send's When choices (Invoke-ChatConsoleSend, ConvertFrom-ChatConsoleWhen), as
    # the console hands them to New-ChatqJob: rule 'picked', then the three.
    # No At: the Slint console has no At choice (D27 of docs/console-slint-spec.md),
    # so it never sends one; the WPF console kept At, and chatq -At
    # stays in jobs-when.
    $mc = @{ Mode = 'acceptEdits'; Model = 'opus' }
    New-NvJobsCreateCase 'send next' -Rule 'picked' -When 'next' -First -SendNow
    New-NvJobsCreateCase 'send next, UTC' -Zone 'UTC' -Rule 'picked' -When 'next' -First -SendNow
    New-NvJobsCreateCase 'send next, the older word now' -Rule 'picked' -When 'now' -First -SendNow
    New-NvJobsCreateCase 'send next, a mode and a model' -Rule 'picked' -When 'next' -First -SendNow @mc
    New-NvJobsCreateCase 'send next, a model with spaces round it' -Rule 'picked' -When 'next' -First -SendNow -Model '  sonnet  '
    New-NvJobsCreateCase 'send in turn' -Rule 'picked' -When 'turn'
    New-NvJobsCreateCase 'send in turn, a mode and a model' -Rule 'picked' -When 'turn' @mc
    New-NvJobsCreateCase 'send in turn, no mode and no model' -Rule 'picked' -When 'turn' -Mode '' -Model ''
    New-NvJobsCreateCase 'send in 2h' -Rule 'picked' -When 'in' -WhenValue '2h' -NotBefore '2026-10-19T22:30:15.2500000Z'
    New-NvJobsCreateCase 'send in 2h, UTC' -Zone 'UTC' -Rule 'picked' -When 'in' -WhenValue '2h' -NotBefore '2026-10-19T22:30:15.2500000Z'
    New-NvJobsCreateCase 'send in 90m' -Rule 'picked' -When 'in' -WhenValue '90m' -NotBefore '2026-10-19T22:00:15.2500000Z'
    New-NvJobsCreateCase 'send in 1d' -Rule 'picked' -When 'in' -WhenValue '1d' -NotBefore '2026-10-20T20:30:15.2500000Z'
    New-NvJobsCreateCase 'send in 1.5h, a clock of 100 ns ticks' -Now '2026-10-19T20:30:15.1234567Z' -Rule 'picked' -When 'in' -WhenValue '1.5h' -NotBefore '2026-10-19T22:00:15.1234567Z'
    New-NvJobsCreateCase 'send in 2h, a mode and a model' -Rule 'picked' -When 'in' -WhenValue '2h' -NotBefore '2026-10-19T22:30:15.2500000Z' @mc
    New-NvJobsCreateCase 'send next into a codex chat, a sandbox' -Rule 'picked' -When 'next' -First -SendNow -Mode 'read-only' -Model '' `
        -Row @{ provider = 'codex'; titled = 'thread name' } -Info ([ordered]@{ mode = 'workspace-write'; sandbox = 'workspace-write'; effort = 'low'; model = 'gpt-5' }) -JobHome 'C:\Users\x\.codex'
    New-NvJobsCreateCase 'send in 2h into a codex chat, the sandbox it last used' -Rule 'picked' -When 'in' -WhenValue '2h' -NotBefore '2026-10-19T22:30:15.2500000Z' -Mode '' -Model '' `
        -Row @{ provider = 'codex'; titled = 'thread name' } -Info ([ordered]@{ mode = 'danger-full-access'; sandbox = 'danger-full-access'; network = $true; effort = 'high'; model = 'gpt-5' }) -JobHome 'C:\Users\x\.codex'
    New-NvJobsCreateCase 'send in turn into a phone chat, its held title' -Rule 'picked' -When 'turn' -HeldTitles ('{"' + $chat + '":{"title":"phone chat 09:00","at":"2026-10-19T00:00:00.0000000Z"}}')
    New-NvJobsCreateCase 'send next with a link kept' -Rule 'picked' -When 'next' -First -SendNow -Prompt 'see [the doc](https://example.com/a)'
    New-NvJobsCreateCase 'send next among queued jobs' -Rule 'picked' -When 'next' -First -SendNow -Files @(
        (New-NvJobsCreateJob 'j-queued' 'queued' '3'), (New-NvJobsCreateJob 'j-running' 'running' '7'))

    # data/job-numbers.lock held: the slot is taken without it, as New-ChatqJobSlot does
    New-NvJobsCreateCase 'the number lock held by another process' -LockHeld -Files @((New-NvJobsCreateJob 'j-queued' 'queued' '3'))

    # -Kind new: a brand-new chat in a folder (Get-ChatqNewChatTarget, Format-ChatqNewChatTitle,
    # Set-ChatqHeldTitleMark). The folder is the case's own, <root> in the input.
    $nc = { param([string]$Cwd, [string]$Title = '', [string]$Base = '<root>\work', [string[]]$Folders = @('work\proj'), [string[]]$Files = @(), [string[]]$Sources = @()) New-NvJobsCreateNewChat $Cwd $Title $Base $Folders $Files $Sources }
    $proj = '<root>\work\proj'
    $held = ('{"' + $chat + '":{"title":"phone chat 09:00","at":"2026-10-19T00:00:00.0000000Z"}}')
    New-NvJobsCreateCase 'a new chat, titled by its prompt' -Kind 'new' -NewChat (& $nc $proj) -Prompt "Fix the build, please`nthen the tests"
    New-NvJobsCreateCase 'a new chat, titled by its prompt, UTC' -Kind 'new' -Zone 'UTC' -NewChat (& $nc $proj) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a title given' -Kind 'new' -NewChat (& $nc $proj 'My new chat') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a long title given is kept whole' -Kind 'new' -NewChat (& $nc $proj ('t' * 80)) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a title given with spaces and dashes' -Kind 'new' -NewChat (& $nc $proj 'a  b -- c') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, blank lines before the first line' -Kind 'new' -NewChat (& $nc $proj) -Prompt "`r`n  `t`r`n   Fix   the`tbuild  `r`nlater"
    New-NvJobsCreateCase 'a new chat, controls in the first line' -Kind 'new' -NewChat (& $nc $proj) `
        -Prompt ('a' + (Get-NvJobsCreateChars 0x1B) + '[31mb' + (Get-NvJobsCreateChars 7) + 'c' + (Get-NvJobsCreateChars 0x200B, 0xFEFF, 0xAD) + 'd' + (Get-NvJobsCreateChars 0x1C, 0x7F, 0x85) + 'e')
    New-NvJobsCreateCase 'a new chat, format characters in the first line' -Kind 'new' -NewChat (& $nc $proj) `
        -Prompt ('a' + (Get-NvJobsCreateChars 0x200D) + 'b' + (Get-NvJobsCreateChars 0x200E) + 'c' + (Get-NvJobsCreateChars 0x202E) + 'd' + (Get-NvJobsCreateChars 0x2060) + 'e' + (Get-NvJobsCreateChars 0x200C, 0x200F, 0x202A) + 'f')
    New-NvJobsCreateCase 'a new chat, a first line of controls only' -Kind 'new' -NewChat (& $nc $proj) -Prompt ((Get-NvJobsCreateChars 7, 0x1B) + "`nsecond")
    New-NvJobsCreateCase 'a new chat, a first line of 60 characters' -Kind 'new' -NewChat (& $nc $proj) -Prompt ('abcdefghij' * 6)
    New-NvJobsCreateCase 'a new chat, a first line of 61 characters' -Kind 'new' -NewChat (& $nc $proj) -Prompt (('abcdefghij' * 6) + 'k')
    New-NvJobsCreateCase 'a new chat, a long line cut before a space' -Kind 'new' -NewChat (& $nc $proj) -Prompt (('x' * 59) + ' tail of the line')
    New-NvJobsCreateCase 'a new chat, a long line with runs of spaces' -Kind 'new' -NewChat (& $nc $proj) -Prompt (('word   ' * 20) + 'end')
    New-NvJobsCreateCase 'a new chat, an emoji at the cut' -Kind 'new' -NewChat (& $nc $proj) -Prompt (('z' * 59) + $emoji + 'tail')
    New-NvJobsCreateCase 'a new chat, an emoji before the cut' -Kind 'new' -NewChat (& $nc $proj) -Prompt (($emoji * 10) + ('y' * 50) + 'tail')
    # an astral format character (a flag's tags, U+E0020..E007F, are \p{Cf}) is two surrogates to .NET's regex: kept, in both editions
    $flag = [char]::ConvertFromUtf32(0x1F3F4) + (-join @(foreach ($t in 0xE0067, 0xE0062, 0xE0065, 0xE006E, 0xE0067, 0xE007F) { [char]::ConvertFromUtf32($t) }))
    New-NvJobsCreateCase 'a new chat, a flag emoji with tag characters in the first line' -Kind 'new' -NewChat (& $nc $proj) -Prompt ('England ' + $flag + ' and U+E0001 ' + [char]::ConvertFromUtf32(0xE0001) + ' ' + [char]::ConvertFromUtf32(0x1D173) + 'end')
    New-NvJobsCreateCase 'a new chat, a Korean first line of 61 characters' -Kind 'new' -NewChat (& $nc $proj) -Prompt (($hangul * 30) + (Get-NvJobsCreateChars 0xC81C) + "`nsecond")
    New-NvJobsCreateCase 'a new chat, a first line with every reserved file character' -Kind 'new' -NewChat (& $nc $proj) -Prompt 'a\b/c:d*e?f"g<h>i|j%k^l&m!n.'

    # the folder: made absolute, trailing separators cut, a drive's root as it is
    New-NvJobsCreateCase 'a new chat, a trailing backslash' -Kind 'new' -NewChat (& $nc ($proj + '\')) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, two trailing separators' -Kind 'new' -NewChat (& $nc ($proj + '\/')) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, forward slashes' -Kind 'new' -NewChat (& $nc '<root>/work/proj/') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, dots in the path' -Kind 'new' -NewChat (& $nc '<root>\work\.\other\..\proj') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a relative folder' -Kind 'new' -NewChat (& $nc 'proj') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a relative folder with a dot' -Kind 'new' -NewChat (& $nc '.\proj\') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a relative folder up and down' -Kind 'new' -NewChat (& $nc '..\work\proj') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a relative folder with forward slashes' -Kind 'new' -NewChat (& $nc 'sub/deep' '' '<root>\work' @('work\sub\deep')) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a folder with spaces and a Korean name' -Kind 'new' -NewChat (& $nc ('<root>\my work\' + $hangul + ' x') '' '<root>\work' @(('my work\' + $hangul + ' x'))) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a folder with dots, dashes and underscores' -Kind 'new' -NewChat (& $nc '<root>\a.b-c_d\e.f' '' '<root>\work' @('a.b-c_d\e.f')) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, the drive''s root' -Kind 'new' -NewChat (& $nc 'C:\') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, the drive''s root with a slash' -Kind 'new' -NewChat (& $nc 'C:/') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a drive in small letters' -Kind 'new' -NewChat (& $nc 'c:\') -Prompt 'Fix the build'

    # what is refused, in the order it is checked: the model, the folder, the prompt, the mode
    New-NvJobsCreateCase 'a new chat refused: a folder that is not there' -Kind 'new' -NewChat (& $nc '<root>\work\gone') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat refused: a relative folder that is not there' -Kind 'new' -NewChat (& $nc 'gone\deeper') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat refused: a file, not a folder' -Kind 'new' -NewChat (& $nc '<root>\work\file.txt' '' '<root>\work' @('work\proj') @('work\file.txt')) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat refused: no folder given' -Kind 'new' -NewChat (& $nc '') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat refused: an empty prompt' -Kind 'new' -NewChat (& $nc $proj) -Prompt ''
    New-NvJobsCreateCase 'a new chat refused: a prompt of white space' -Kind 'new' -NewChat (& $nc $proj) -Prompt " `t`r`n "
    New-NvJobsCreateCase 'a new chat refused: a prompt of Unicode spaces' -Kind 'new' -NewChat (& $nc $proj) -Prompt (Get-NvJobsCreateChars 0xA0, 0x3000, 0x2003, 0x85, 0x2028)
    New-NvJobsCreateCase 'a new chat refused: a folder, before the prompt' -Kind 'new' -NewChat (& $nc '<root>\work\gone') -Prompt ''
    New-NvJobsCreateCase 'a new chat refused: a model, before the folder' -Kind 'new' -NewChat (& $nc '<root>\work\gone') -Prompt '' -Model 'opus 4'
    New-NvJobsCreateCase 'a new chat refused: a model with a percent sign' -Kind 'new' -NewChat (& $nc $proj) -Prompt 'Fix the build' -Model 'opus%4'
    New-NvJobsCreateCase 'a new chat refused: the prompt, before the mode' -Kind 'new' -NewChat (& $nc $proj) -Prompt '' -Mode 'workspace-write'
    New-NvJobsCreateCase 'a new chat refused: a codex sandbox' -Kind 'new' -NewChat (& $nc $proj) -Prompt 'Fix the build' -Mode 'workspace-write'

    # the chips and the job's own fields
    New-NvJobsCreateCase 'a new chat, a mode and a model' -Kind 'new' -NewChat (& $nc $proj) -Prompt 'Fix the build' -Mode 'plan' -Model '  opus  '
    New-NvJobsCreateCase 'a new chat, no mode and no model' -Kind 'new' -NewChat (& $nc $proj) -Prompt 'Fix the build' -Mode '' -Model ''
    New-NvJobsCreateCase 'a new chat, a rule given' -Kind 'new' -Rule 'phone' -NewChat (& $nc $proj) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, an empty rule' -Kind 'new' -Rule '' -NewChat (& $nc $proj) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a home and a log note' -Kind 'new' -JobHome 'C:\Users\x\.claude-work' -LogNote 'a note' -NewChat (& $nc $proj) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a prompt with a link and no links' -Kind 'new' -NoLinks -NewChat (& $nc $proj) -Prompt 'see [the doc](https://example.com/a) and a](b'
    New-NvJobsCreateCase 'a new chat, a prompt with line breaks, Korean and an emoji' -Kind 'new' -NewChat (& $nc $proj) -Prompt ("First line`r`nsecond line`n`n  third`tline`n" + $hangul + ' ' + $emoji + "`n")
    New-NvJobsCreateCase 'a new chat, keys set' -Kind 'new' -NewChat (& $nc $proj) -Prompt 'Fix the build' -Set ([ordered]@{ restartUuid = 'u-1'; sendNow = $true })
    New-NvJobsCreateCase 'a new chat among queued jobs' -Kind 'new' -NewChat (& $nc $proj) -Prompt 'Fix the build' -Files @(
        (New-NvJobsCreateJob 'j-queued' 'queued' '3'), (New-NvJobsCreateJob 'j-running' 'running' '7'))
    New-NvJobsCreateCase 'a new chat, send next' -Kind 'new' -Rule 'new' -When 'next' -First -SendNow -NewChat (& $nc $proj) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, send in turn, a mode and a model' -Kind 'new' -When 'turn' @mc -NewChat (& $nc $proj 'Named') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, send in 2h' -Kind 'new' -When 'in' -WhenValue '2h' -NotBefore '2026-10-19T22:30:15.2500000Z' -NewChat (& $nc $proj) -Prompt 'Fix the build'

    # Set-ChatqHeldTitleMark: a new chat a phone made keeps its neutral title
    $holding = [ordered]@{ titleHeld = $true }
    New-NvJobsCreateCase 'a new chat held, no marks yet' -Kind 'new' -Set $holding -NewChat (& $nc $proj) -Prompt 'A phone chat'
    New-NvJobsCreateCase 'a new chat held, beside another chat''s mark' -Kind 'new' -Set $holding -HeldTitles $held -NewChat (& $nc $proj) -Prompt 'A phone chat'
    New-NvJobsCreateCase 'a new chat held, beside two marks' -Kind 'new' -Set $holding -NewChat (& $nc $proj 'Named by the phone') -Prompt 'A phone chat' -HeldTitles `
        ('{"a-chat":{"title":"first","at":"2026-10-18T00:00:00.0000000Z"},"b-chat":{"title":"second","at":"2026-10-19T00:00:00.0000000Z"}}')
    New-NvJobsCreateCase 'a new chat held, beside marks with fractions' -Kind 'new' -Set $holding -NewChat (& $nc $proj) -Prompt 'A phone chat' -HeldTitles `
        ('{"a-chat":{"title":"first","at":"2026-10-18T00:00:00.2500000Z"},"b-chat":{"title":"second","at":"2026-10-19T00:00:00.1234567Z"},"c-chat":{"title":"third","at":"2026-10-17T12:30:00.0100000Z"}}')
    New-NvJobsCreateCase 'a new chat held, a title with dashes' -Kind 'new' -Set $holding -NewChat (& $nc $proj 'phone -- chat') -Prompt 'A phone chat'
    New-NvJobsCreateCase 'a new chat held, a title of nothing, no mark' -Kind 'new' -Set $holding -NewChat (& $nc $proj) -Prompt (Get-NvJobsCreateChars 7)
    New-NvJobsCreateCase 'a new chat not held, a mark there stays' -Kind 'new' -HeldTitles $held -NewChat (& $nc $proj) -Prompt 'A phone chat'
    New-NvJobsCreateCase 'a new chat with titleHeld false' -Kind 'new' -Set ([ordered]@{ titleHeld = $false }) -HeldTitles $held -NewChat (& $nc $proj) -Prompt 'A phone chat'
    New-NvJobsCreateCase 'a new chat held, an older chat''s job holds a title' -Kind 'new' -Set $holding -NewChat (& $nc $proj) -Prompt 'A phone chat' `
        -Files @((New-NvJobsCreateJob 'j-held' 'queued' '1' '' 'null' $chat 'phone chat 14:02' -Held))

    # a new chat's files: the staged ones move into the job's folder, and the ones
    # its prompt or title links to in the queue folder are brought in
    $made = @('work\proj', 'stage', 'stage\s1', 'stage\s2')
    $staged = { param([string[]]$Sources, [string[]]$Files = $Sources, [string]$Title = '', [string]$Cwd = $proj) & $nc $Cwd $Title '<root>\work' $made $Files $Sources }
    $shot = New-NvJobsCreateFile 'shot.png' 'one'
    New-NvJobsCreateCase 'a new chat with a staged file' -Kind 'new' -NewChat (& $staged @('stage\a.png')) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat with two staged files' -Kind 'new' -NewChat (& $staged @('stage\a.png', 'stage\b.txt')) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat with two staged files of one name' -Kind 'new' -NewChat (& $staged @('stage\s1\a.png', 'stage\s2\a.png')) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat with a staged file and a name that is a link' -Kind 'new' -Files @($shot) -NewChat (& $staged @('stage\a.png') -Title 'see [x](shot.png)') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a name that is a link' -Kind 'new' -Files @($shot) -NewChat (& $nc $proj 'see [x](shot.png)') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat, a link in the prompt to a queue file, a name given' -Kind 'new' -Files @($shot) -NewChat (& $nc $proj 'Named') -Prompt 'see ![shot](shot.png) now'
    New-NvJobsCreateCase 'a new chat, a link in the first line, no name given' -Kind 'new' -Files @($shot) -NewChat (& $nc $proj) -Prompt 'see ![shot](shot.png) now'
    New-NvJobsCreateCase 'a new chat refused: a staged file that is gone' -Kind 'new' -NewChat (& $staged @('stage\a.png', 'stage\gone.png') @('stage\a.png')) -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat refused: a folder that is not there, with a file' -Kind 'new' -NewChat (& $staged @('stage\a.png') -Cwd '<root>\work\gone') -Prompt 'Fix the build'
    New-NvJobsCreateCase 'a new chat refused: an empty prompt, with a file' -Kind 'new' -NewChat (& $staged @('stage\a.png')) -Prompt ''

    # what the shell's chatq adds: how the chat was picked, and its own flags
    $picked = { param([string]$Rule, $Score, [string]$Runner) [ordered]@{ rule = $Rule; score = $Score; runnerUp = $(if ($Runner) { $Runner } else { $null }) } }
    $byScore = & $picked 'contains/relevance' ([double]0.731) 'Fix the other build'
    New-NvJobsCreateCase 'shell: typed, picked by relevance, a runner-up' -Shell -Typed 'fix' -Resolve $byScore
    New-NvJobsCreateCase 'shell: picked by the exact title, no score' -Shell -Typed 'Fix the build' -Resolve (& $picked 'exact' $null '')
    New-NvJobsCreateCase 'shell: a score of one' -Shell -Typed 'fix' -Resolve (& $picked 'words/relevance' ([double]1) 'Fix the other build')
    New-NvJobsCreateCase 'shell: a score of nothing' -Shell -Typed 'x' -Resolve (& $picked 'none/relevance' ([double]0) 'Fix the other build')
    New-NvJobsCreateCase 'shell: every' -Shell -Typed 'fix' -Resolve $byScore -Set ([ordered]@{ every = 'weekdays 09:00' })
    New-NvJobsCreateCase 'shell: a saved prompt, every' -Shell -Typed 'fix' -Set ([ordered]@{ every = '1d 09:00'; use = 'morning check' })
    New-NvJobsCreateCase 'shell: when spare' -Shell -Typed 'fix' -Set ([ordered]@{ whenSpare = 30 })
    New-NvJobsCreateCase 'shell: every, a saved prompt and when spare' -Shell -Typed 'fix' -Set ([ordered]@{ every = '1d 09:00'; use = 'morning check'; whenSpare = 45 })
    New-NvJobsCreateCase 'shell: first' -Shell -Typed 'fix' -First
    New-NvJobsCreateCase 'shell: first, not before' -Shell -Typed 'fix' -First -NotBefore '2026-10-19T23:00:00.0000000Z'
    New-NvJobsCreateCase 'shell: a continue, typed and picked' -Shell -Kind 'continue' -Prompt '' -Typed 'fix' -Resolve (& $picked 'contains' $null '')
    New-NvJobsCreateCase 'shell: a continue given a rule alone' -Shell -Kind 'continue' -Prompt '' -Rule 'continue'
    $tree = [ordered]@{ from = 'D:\work\proj'; repo = 'D:\work'; sub = 'proj' }
    New-NvJobsCreateCase 'shell: a new chat in a worktree, when spare' -Shell -Kind 'new' -NewChat (& $nc $proj) -Prompt 'Fix the build' -Set ([ordered]@{ worktree = $tree; whenSpare = 30 })
    New-NvJobsCreateCase 'shell: a codex chat, its home' -Shell -Typed 'fix' -Row @{ provider = 'codex'; titled = 'thread name' } -Info ([ordered]@{ mode = 'workspace-write'; sandbox = 'workspace-write'; model = 'gpt-5' }) -JobHome 'C:\Users\x\.codex'
    New-NvJobsCreateCase 'shell: an antigravity chat, a home given' -Shell -Typed 'fix' -Row @{ provider = 'antigravity'; path = $tr } -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false }) -JobHome 'C:\Users\x\.agy'
    New-NvJobsCreateCase 'shell: a copilot cli chat, its home' -Shell -Typed 'fix' -Row @{ provider = 'copilotcli' } -Info ([ordered]@{ mode = 'default'; sandbox = $null; network = $false }) -JobHome 'C:\Users\x\.copilot'
    New-NvJobsCreateCase 'shell: the chat''s time with an offset' -Shell -Row @{ when = '2026-10-19T18:00:00.1234567+09:00' }
    New-NvJobsCreateCase 'shell: the chat''s time at no offset' -Shell -Row @{ when = '2026-10-19T09:00:00.0000000+00:00' }
    New-NvJobsCreateCase 'shell: the chat''s time as UTC' -Shell -Row @{ when = '2026-10-19T09:00:00.0000000Z' }
    New-NvJobsCreateCase 'shell: the chat''s time empty' -Shell -Row @{ when = '' }
    New-NvJobsCreateCase 'shell: the chat with no time' -Shell -Row @{ when = $null }
} -Expect {
    param($In, $Name)
    $root = Enter-NvData $Name
    $q = $script:ChatqQueueDir
    $isNew = [string]$In.kind -ceq 'new'
    $hasFiles = Get-NvHas $In 'files'
    $hasDirs = Get-NvHas $In 'dirs'
    if ($hasFiles -or $hasDirs) { $null = New-Item -ItemType Directory -Path $q -Force }
    if ($hasDirs) { foreach ($d in @($In.dirs)) { $null = New-Item -ItemType Directory -Path (Join-Path $q ([string]$d)) -Force } }
    if ($hasFiles) {
        foreach ($f in @($In.files)) {
            $fp = Join-Path $q ([string]$f.name)
            [IO.File]::WriteAllBytes($fp, [byte[]]$script:NvUtf8.GetBytes([string]$f.text))
            if ($f.hidden) { [IO.File]::SetAttributes($fp, [IO.FileAttributes]::Hidden) }
        }
    }
    if (Get-NvHas $In 'heldTitles') { [IO.File]::WriteAllBytes($script:ChatqHeldTitlesPath, [byte[]]$script:NvUtf8.GetBytes([string]$In.heldTitles)) }
    $call = @{ Kind = [string]$In.kind; Prompt = [string]$In.prompt; JobHome = $(if ($null -ne $In.home) { [string]$In.home } else { $null }) }
    # -Kind new: the folders the case has (<root> is the case's own folder),
    # the claude home and the process's folder it is made absolute against
    $ncBase = $null
    if ($isNew) {
        $nc = $In.newChat
        foreach ($d in @($nc.folders)) { $null = New-Item -ItemType Directory -Path (Join-Path $root ([string]$d)) -Force }
        foreach ($f in @($nc.files)) { [IO.File]::WriteAllBytes((Join-Path $root ([string]$f)), [byte[]]$script:NvUtf8.GetBytes('x')) }
        $call['Cwd'] = ([string]$nc.cwd).Replace('<root>', $root)
        $call['Title'] = [string]$nc.title
        if (Get-NvHas $nc 'sources') {
            $call['Sources'] = @{ Files = @(foreach ($s in @($nc.sources)) { Join-Path $root ([string]$s) }) }
            $call['MoveSources'] = $true
        }
        $ncBase = ([string]$nc.base).Replace('<root>', $root)
    }
    else {
        $r = $In.row
        $call['Row'] = [pscustomobject]@{
            Provider = [string]$r.provider; Id = [string]$r.id; Title = [string]$r.title; Titled = [string]$r.titled
            Group = [string]$r.group; Path = [string]$r.path; When = $(if ($null -ne $r.when) { [string]$r.when } else { $null })
        }
        $inf = $In.info
        $call['Info'] = @{
            Cwd = [string]$inf.cwd; Mode = $(if ($null -ne $inf.mode) { [string]$inf.mode } else { $null })
            Model = $(if ($null -ne $inf.model) { [string]$inf.model } else { $null }); CutOff = $false; Error = $null
            Sandbox = $(if (Get-NvHas $inf 'sandbox') { [string]$inf.sandbox } else { $null }); Network = ((Get-NvHas $inf 'network') -and [bool]$inf.network)
            Effort = $(if (Get-NvHas $inf 'effort') { [string]$inf.effort } else { $null })
            SandboxUnknown = $(if (Get-NvHas $inf 'sandboxUnknown') { [string]$inf.sandboxUnknown } else { $null })
        }
    }
    if ($null -ne $In.rule) { $call['Rule'] = [string]$In.rule }
    if ($In.shell) {
        if (Get-NvHas $In 'typed') { $call['Typed'] = [string]$In.typed }
        if (Get-NvHas $In 'resolve') {
            $rs = $In.resolve
            $call['Resolve'] = [pscustomobject]@{
                Rule = [string]$rs.rule; Score = $(if ($null -ne $rs.score) { [double]$rs.score } else { $null })
                RunnerUp = $(if ($null -ne $rs.runnerUp) { [pscustomobject]@{ Title = [string]$rs.runnerUp } } else { $null })
            }
        }
        if ($In.first) { $call['First'] = $true }
        # a stamp read back from a vector is a string or, under pwsh 7, a date
        if (Get-NvHas $In 'notBefore') { $call['NotBefore'] = ConvertTo-ChatqDate $In.notBefore }
    }
    if ($In.noLinks) { $call['NoLinks'] = $true }
    if (Get-NvHas $In 'set') {
        $set = @{}
        foreach ($p in $In.set.PSObject.Properties) { $set[$p.Name] = $p.Value }
        $call['Set'] = $set
    }
    if (Get-NvHas $In 'logNote') { $call['LogNote'] = [string]$In.logNote }
    if (Get-NvHas $In 'mode') { $call['Mode'] = [string]$In.mode }
    if (Get-NvHas $In 'model') { $call['Model'] = [string]$In.model }
    $locked = Get-NvHas $In 'lockHeld'
    $holder = $null
    if ($locked) { $holder = [System.IO.File]::Open($script:ChatqSeqLockPath, 'OpenOrCreate', 'ReadWrite', 'None') }
    # Send's three, as ConvertFrom-ChatConsoleWhen answers them under the clock
    $send = if (Get-NvHas $In 'send') { $In.send } else { $null }
    $run = {
        if ($send) {
            $plan = ConvertFrom-ChatConsoleWhen ([string]$send.when) $(if ($null -ne $send.value) { [string]$send.value } else { '' })
            $nb = if ($plan.NotBefore) { ([datetime]$plan.NotBefore).ToUniversalTime().ToString('o') } else { $null }
            if ($plan.Error -or $nb -ne $send.notBefore -or [bool]$plan.First -ne [bool]$send.first -or [bool]$plan.SendNow -ne [bool]$send.sendNow) {
                throw "send '$($send.when)' '$($send.value)': ConvertFrom-ChatConsoleWhen gives error '$($plan.Error)', notBefore '$nb', first $($plan.First), sendNow $($plan.SendNow)"
            }
            $call['NotBefore'] = $plan.NotBefore
            $call['First'] = [bool]$plan.First
            $call['SendNow'] = [bool]$plan.SendNow
        }
        @(New-ChatqJob @call)[-1]
    }
    $savedHome = $script:ChatClaudeHome
    $savedDir = [Environment]::CurrentDirectory
    try {
        if ($isNew) {
            $null = New-Item -ItemType Directory -Path $ncBase -Force
            $script:ChatClaudeHome = Join-Path $root 'claude'
            [Environment]::CurrentDirectory = $ncBase
        }
        $made = Use-NvCulture 'en-US' {
            Use-NvTimeZone ([string]$In.zone) {
                if ($locked) { & $run }
                else { Use-NvClock ([string]$In.now) { & $run } }
            }
        }
    }
    finally {
        if ($holder) { $holder.Dispose() }
        $script:ChatClaudeHome = $savedHome
        [Environment]::CurrentDirectory = $savedDir
    }
    # a new chat's session id is random, its id ends in the id's first four
    # characters, and the folders are under the case's own: all of them masked
    $masks = New-Object System.Collections.Generic.List[object]
    if ($isNew) {
        if (-not $made.Error) {
            $sid = [string]$made.Job.sessionId
            $hex4 = $sid.Substring(0, 4)
            if ($sid -cnotmatch '^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$') { throw "a new chat's session id is '$sid', no version 4 guid" }
            if (([string]$made.Job.id) -cnotmatch ('^\d{8}-\d{6}-' + $hex4 + '(-\d+)?$')) { throw "a new chat's id '$($made.Job.id)' does not end in its session id's first four characters" }
            $masks.Add(@($sid, '<sid>'))
            $idMasked = ([string]$made.Job.id) -creplace ('-' + $hex4 + '(?=(-\d+)?$)'), '-<hex4>'
            $masks.Add(@([string]$made.Job.id, $idMasked))
        }
        $masks.Add(@($root, '<root>'))
        $masks.Add(@((Get-ChatSlug $root), '<rootslug>'))
    }

    $res = [ordered]@{ err = $null; job = $null; prompt = $null; queue = @(); log = @() }
    if ($made.Error) { $res.err = [ordered]@{ code = [string]$made.Code; text = [string]$made.Error } }
    else {
        $id = [string]$made.Job.id
        $job = (Read-NvJson ([IO.File]::ReadAllText((Join-Path $q "$id.json"), $script:NvUtf8)))
        $res.prompt = [IO.File]::ReadAllText((Join-Path $q ([string]$job.promptFile)), $script:NvUtf8)
        if ($locked) {
            $job.id = '<id>'
            $job.createdAt = '<now>'
            $job.history[0].at = '<now>'
        }
        # the keys -Set added come in a Hashtable's order, which differs from one
        # process to the next: sorted, they are the set a Rust writer holds to
        $props = @($job.PSObject.Properties)
        $kept = [ordered]@{}
        for ($n = 0; $n -lt [Math]::Min(44, $props.Count); $n++) { $kept[$props[$n].Name] = $props[$n].Value }
        if ($props.Count -gt 44) {
            $more = [string[]]@($props[44..($props.Count - 1)] | ForEach-Object { $_.Name })
            [Array]::Sort($more, [StringComparer]::Ordinal)
            foreach ($m in $more) { $kept[$m] = $job.PSObject.Properties[$m].Value }
        }
        $res.job = $kept
    }
    $staged = $isNew -and (Get-NvHas $In.newChat 'sources')
    if ($isNew -and ($staged -or ((-not $In.noLinks) -and (([string]$In.prompt).Contains('](') -or ([string]$In.newChat.title).Contains('](')))))  {
        $res['files'] = @(foreach ($f in @($made.Files)) { if ($f) { [ordered]@{ name = [string]$f.Name; length = [long]$f.Length } } })
        $res['missed'] = @(foreach ($x in @($made.Missed)) { if ($x) { [string]$x } })
        if ($staged) { $res['left'] = @(foreach ($s in @($In.newChat.sources)) { if (Test-Path -LiteralPath (Join-Path $root ([string]$s))) { [string]$s } }) }
    }
    $names = [string[]]@(Get-ChildItem -LiteralPath $q -Force -EA SilentlyContinue | ForEach-Object { if ($_.PSIsContainer) { $_.Name + '/' } else { $_.Name } })
    if ($locked -and -not $made.Error) { $names = [string[]]@($names | ForEach-Object { $_.Replace($id, '<id>') }) }
    if ($isNew) { $names = [string[]]@($names | ForEach-Object { ConvertTo-NvJobsCreateMasked $_ $masks }) }
    [Array]::Sort($names, [StringComparer]::Ordinal)
    $res.queue = @($names)
    $lp = Join-Path $script:ChatqLogDir 'jobs.log'
    if (Test-Path -LiteralPath $lp) {
        $parts = [IO.File]::ReadAllText($lp, $script:NvUtf8).Split("`n")
        if ($parts[$parts.Count - 1] -eq '') { $parts = $parts[0..($parts.Count - 2)] }
        $res.log = @(foreach ($line in $parts) { [regex]::Replace($line, '^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  ', '') })
    }
    if ($isNew) {
        # data/held-titles.json read back, its marks by the masked name, ordinally
        $marks = $null
        if (Test-Path -LiteralPath $script:ChatqHeldTitlesPath) {
            $o = Read-NvJson ([IO.File]::ReadAllText($script:ChatqHeldTitlesPath, $script:NvUtf8))
            $hv = New-Object 'System.Collections.Generic.Dictionary[string,object]' ([StringComparer]::Ordinal)
            foreach ($p in $o.PSObject.Properties) { $hv[[string](ConvertTo-NvJobsCreateMasked $p.Name $masks)] = ConvertTo-NvJobsCreateMasked $p.Value $masks }
            $ka = [string[]]@($hv.Keys)
            [Array]::Sort($ka, [StringComparer]::Ordinal)
            $marks = [ordered]@{}
            foreach ($k in $ka) { $marks[$k] = $hv[$k] }
        }
        $res = ConvertTo-NvJobsCreateMasked $res $masks
        $res['held'] = $marks
    }
    return $res
}
