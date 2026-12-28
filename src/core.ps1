# Cyberdeck Mk.5, src/core.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

$script:ChatPreview = 3
$script:ChatClaudeHome = if ($env:CLAUDE_CONFIG_DIR) { $env:CLAUDE_CONFIG_DIR } else { Join-Path $HOME '.claude' }
$script:ChatCodexHome = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $HOME '.codex' }
# Copilot CLI's: chats under session-state. chatq only ever reads here
$script:ChatCopilotCliHome = if ($env:COPILOT_HOME) { $env:COPILOT_HOME } else { Join-Path $HOME '.copilot' }
# Gemini CLI: GEMINI_CLI_HOME is the PARENT of .gemini, not the folder itself
$script:ChatGeminiHome = Join-Path $(if ($env:GEMINI_CLI_HOME) { $env:GEMINI_CLI_HOME } else { $HOME }) '.gemini'
# Antigravity's CLI (agy) keeps its chats beside Gemini CLI's, under .gemini. agy
# itself ignores GEMINI_CLI_HOME; chatq's reads follow it, so the tests can point them.
$script:ChatAgyHome = Join-Path $script:ChatGeminiHome 'antigravity-cli'
# The homes agy keeps chats in: its CLI's, the one chatq reads, and the VS Code
# sidebar's (both read; a new chat is made in the CLI's alone)
$script:ChatAgyStores = [ordered]@{ 'antigravity-cli' = $script:ChatAgyHome; antigravity = (Join-Path $script:ChatGeminiHome 'antigravity') }
# $IsMacOS exists only on pwsh 6+. On 5.1 it is undefined, and under StrictMode
# reading an undefined variable throws outright rather than yielding $false -
# this file is dot-sourced into whatever session the user already has, so it
# cannot assume strict mode is off. Get-Variable answers without touching it.
$script:ChatIsMac = [bool](Get-Variable -Name IsMacOS -ValueOnly -EA SilentlyContinue)

# VS Code's user dir moves per platform: APPDATA on Windows, Application Support
# on macOS, XDG on Linux. Without the middle branch a Mac falls to the Linux path
# and the copilot provider quietly finds nothing at all. CHAT_CODE_USER points
# it somewhere else - the tests and the demo use it so no real chat is read.
$script:ChatCodeUser =
if ($env:CHAT_CODE_USER) { $env:CHAT_CODE_USER }
elseif ($env:APPDATA) { Join-Path $env:APPDATA 'Code\User' }
elseif ($script:ChatIsMac) { Join-Path $HOME 'Library/Application Support/Code/User' }
else { Join-Path $HOME '.config/Code/User' }
$script:ChatWorkspaceNames = @{}
$script:ChatIndexPath = Join-Path (Join-Path $script:ChatRoot 'data') 'chat-index.csv'
$script:ChatTombPath = Join-Path (Join-Path $script:ChatRoot 'data') 'rewritten.txt'
# what the last chatinstall put in the profile. The file gets overwritten by an
# update, so its own version says what just landed and this says what it replaced.
$script:ChatVersionPath = Join-Path (Join-Path $script:ChatRoot 'data') 'version.txt'
# read by the optional VS Code extension in extension/, which is the only thing
# able to run reloadWindow - no CLI flag, URL or toast button can reach it
$script:ChatReloadPath = Join-Path (Join-Path $script:ChatRoot 'data') 'reload-request'
# the overlay's open chip asks the same extension to show one chat, in a file
# of its own, so a run's request and a click's never overwrite each other
$script:ChatOpenPath = Join-Path (Join-Path $script:ChatRoot 'data') 'open-request'
# each holds the newest request, and under earlier the few written just
# before it - at most this many, none older than this (Save-ChatRequest):
# the extension polls every 2 s, and two requests inside one poll left the
# first unseen. signal.lock is held from the read to the write.
# 99 is only a bound on the file: runs side by side have no limit, and each
# that ends within a minute of the others keeps its request and show-hold.
# Fewer than extension.js's SEEN_KEEP, and the same as signals::CARRY_MAX.
$script:ChatSignalCarryMax = 99
$script:ChatSignalCarrySeconds = 60
$script:ChatSignalLockPath = Join-Path (Join-Path $script:ChatRoot 'data') 'signal.lock'
# how long after either request the next run into its chat waits, while the
# window shows it (Get-ChatShowHold): the extension acts on one by itself for
# 20 s (its timing.judgedMaxAge), and polls every 2
$script:ChatShowHoldSeconds = 30
# the queued run going on now, for the extension (Write-ChatRunState): one
# file per job, run-states/<jobId>.json, and the slot run-state, which each
# write also replaces - the last write's, whichever job - and which windows
# that predate the folder read. Each window a
# handover asks answers in run-ack/<its ext host pid>.json
# (Wait-ChatHandoverAnswer).
$script:ChatRunStatePath = Join-Path (Join-Path $script:ChatRoot 'data') 'run-state'
$script:ChatRunStatesDir = Join-Path (Join-Path $script:ChatRoot 'data') 'run-states'
# an ended job file is pruned at the next write once its `at` is this old
$script:ChatRunStateKeepHours = 24
$script:ChatRunAckDir = Join-Path (Join-Path $script:ChatRoot 'data') 'run-ack'
# The chats each VS Code window's idle process was ended for, by its ext
# host's pid (Add-ChatIdleEnded): a view there may still show one with no
# process of the window under it, and a reload of that window waits on a
# claude -p going into it (Get-ChatHostWork).
$script:ChatIdleEndedPath = Join-Path (Join-Path $script:ChatRoot 'data') 'idle-ended.json'
# A reload a window asks about, unanswered: reload-pending/<its ext host
# pid>.json, which the overlay shows as a banner (Read-ChatReloadPending);
# its reload or later goes back in reload-answer/<pid>.json
# (Write-ChatReloadAnswer).
$script:ChatReloadPendingDir = Join-Path (Join-Path $script:ChatRoot 'data') 'reload-pending'
$script:ChatReloadAnswerDir = Join-Path (Join-Path $script:ChatRoot 'data') 'reload-answer'
# The VS Code tasks each window runs or has queued, or that ended there and
# are not read yet: tasks/<its ext host pid>.json, which the overlay shows
# as rows (collect's tasks.rs) and cyberdeck -Print as lines.
$script:ChatTasksDir = Join-Path (Join-Path $script:ChatRoot 'data') 'tasks'
# The handover's waits (Invoke-ChatqHandover): for the windows to answer, and
# for a chat whose tab is closing to let go of its process - Claude Code ends
# it about 7 s after the tab closes. The tests shorten them, and turn the
# handover off (ChatHandoverOff) everywhere but their own section.
$script:ChatHandoverAckSeconds = 3
$script:ChatHandoverLeaveSeconds = 15
$script:ChatHandoverPollMs = 250
$script:ChatHandoverOff = $false
# tests: called with each run-state as it is written - the extension's part
$script:ChatRunStateSeam = $null
# A delete's ask to close a tab whose label another chat shares
# (Request-ChatTabClose): data/close-request, answered in
# close-ack/<ext host pid>.json. The wait is on a real clock.
$script:ChatCloseRequestPath = Join-Path (Join-Path $script:ChatRoot 'data') 'close-request'
$script:ChatCloseAckDir = Join-Path (Join-Path $script:ChatRoot 'data') 'close-ack'
$script:ChatCloseAckSeconds = 4
$script:ChatCloseAckPollMs = 250
# tests: called with the close request as it is written - the extension's part
$script:ChatCloseRequestSeam = $null
# tests: stands in for Show-ChatFresh -GraceSeconds' sleep, given the
# milliseconds; the seam can take the process away as a closed tab would
$script:ChatGraceSleepSeam = $null

# Caches and flags read before anything sets them. This file is dot-sourced
# into whatever session the user already has, and under Set-StrictMode
# -Version Latest reading an unset variable throws - at load, or inside a key
# handler, which then leaves the key dead. Every command also turns StrictMode
# off for itself; these cover everything that runs outside one.
$script:ChatIndexStamp = $null
$script:ChatIndexCache = @()
$script:ChatCodexNames = $null
$script:ChatCodexNamesAt = 0
$script:ChatGeminiRoots = $null
$script:ChatGeminiRootsAt = 0
# Antigravity's summaries (Get-AgySummaries) and the stamp each was read at,
# by home: one per store
$script:ChatAgySums = @{}
$script:ChatAgySumsAt = @{}
$script:ChatColors = $null
$script:ChatGhostWatcher = $null
$script:ChatNoIndex = $false
# kept across a second load: Get-ChatArrowWas needs what the first recorded
$script:ChatArrowWas = $ExecutionContext.SessionState.PSVariable.GetValue('ChatArrowWas')
if ($script:ChatArrowWas -isnot [hashtable]) { $script:ChatArrowWas = @{} }
# set by the tests: a FileSystemWatcher event firing between their statements
# would delete fixtures out from under them
$script:ChatNoGhostWatch = $false

#region index -----------------------------------------------------------------
# Reading 2000+ transcripts takes ~30s, so nothing does it twice. The index
# holds everything a search needs - title, group, previews, last activity - and
# a file is only re-read when its size or mtime changed. Searches and tab
# completion both run off it.

$script:ChatIndexSep = [char]0x1F   # unit separator: never appears in prompt text

# The index's rows from its CSV. Self-contained - it names nothing else in
# this file - as it was when the WPF console ran it in a runspace of its own;
# the Slint console reads the CSV itself (native/overlay/collect/src/index).
$script:ChatIndexRead = {
    param([string]$Path, [string]$Sep)
    @(Import-Csv -LiteralPath $Path | ForEach-Object {
            [pscustomobject]@{
                Provider = $_.Provider
                Path     = $_.Path
                Size     = [int64]$_.Size
                Mtime    = [int64]$_.Mtime
                Id       = $_.Id
                Title    = $_.Title
                Titled   = $_.Titled
                Group    = $_.Group
                # an index an older build wrote has no Cwd column at all
                Cwd      = $(if ($_.PSObject.Properties['Cwd']) { $_.Cwd } else { $null })
                NoCwd    = $(if ($_.PSObject.Properties['NoCwd']) { $_.NoCwd -eq 'True' } else { $false })
                Hidden   = $_.Hidden -eq 'True'
                When     = $_.When
                First    = @($_.First -split $Sep | Where-Object { $_ })
                Last     = @($_.Last -split $Sep | Where-Object { $_ })
            }
        })
}

function Get-ChatIndexStamp {
    # the index file's version: its time and length, or $null
    try {
        $fi = [System.IO.FileInfo]::new($script:ChatIndexPath)
        if ($fi.Exists) { "$($fi.LastWriteTimeUtc.Ticks):$($fi.Length)" } else { $null }
    }
    catch { $null }
}

function Get-ChatIndex {
    # CSV, not JSON: ConvertTo-Json on a few thousand rows costs tens of seconds.
    # Kept in memory too, so repeated Tab presses re-parse nothing.
    if (-not (Test-Path -LiteralPath $script:ChatIndexPath)) { return @() }
    $stamp = Get-ChatIndexStamp
    if ($stamp -and $stamp -eq $script:ChatIndexStamp) { return $script:ChatIndexCache }
    try {
        $rows = @(& $script:ChatIndexRead $script:ChatIndexPath $script:ChatIndexSep)
        $script:ChatIndexCache = $rows
        $script:ChatIndexStamp = $stamp
        return $rows
    }
    catch { return @() }
}

function Save-ChatIndex {
    # Written beside the index and swapped in whole: the overlay's console
    # reads it while a shell - or its own background sync - writes it, and
    # half a CSV parses as a shorter list without complaint.
    param([object[]]$Rows)
    try {
        New-ChatqDir (Split-Path $script:ChatIndexPath -Parent)
        $tmp = "$($script:ChatIndexPath).tmp"
        $csvRows = $Rows | ForEach-Object {
            [pscustomobject]@{
                Provider = $_.Provider; Path = $_.Path; Size = $_.Size; Mtime = $_.Mtime
                Id = $_.Id; Title = $_.Title; Titled = $_.Titled; Group = $_.Group
                Hidden = $_.Hidden; When = $_.When
                First = (@($_.First) -join $script:ChatIndexSep)
                Last = (@($_.Last) -join $script:ChatIndexSep)
                # an older build reads columns by name and passes this one by
                Cwd = Get-ChatField $_ 'Cwd'
                NoCwd = [bool](Get-ChatField $_ 'NoCwd')
            }
        }
        # 5.1 needs -NoTypeInformation to drop the #TYPE line; pwsh 7 drops it
        # by default and warns that the switch is obsolete. Same bytes either way.
        if ($PSVersionTable.PSVersion.Major -ge 6) { $csvRows | Export-Csv -LiteralPath $tmp -Encoding UTF8 }
        else { $csvRows | Export-Csv -LiteralPath $tmp -NoTypeInformation -Encoding UTF8 }
        # A reader holding the index open - the overlay's console, another
        # shell's Tab, a virus scan - fails the swap with a sharing violation.
        # That was swallowed whole, so the old index stayed with no word: a
        # restored chat Tab could not find until the next sync. Such a hold
        # lasts milliseconds, so a few tries, then a warning.
        for ($try = 1; ; $try++) {
            try {
                # [NullString], not $null: PowerShell hands .NET an empty string
                # for $null, and an empty backup path throws
                if (Test-Path -LiteralPath $script:ChatIndexPath) { [System.IO.File]::Replace($tmp, $script:ChatIndexPath, [NullString]::Value) }
                else { [System.IO.File]::Move($tmp, $script:ChatIndexPath) }
                break
            }
            catch {
                if ($try -ge 5) { throw }
                Start-Sleep -Milliseconds (40 * $try)
            }
        }
    }
    catch { Write-Warning "the chat index was not saved: $($_.Exception.Message)" }
}

function Open-ChatIndexLock {
    # data/index.lock, held by each writer of the index from its read to its
    # write - index::sync_in and drop_index_row (native/overlay/collect) take
    # the same file - or $null when it is not had in 3 s: the caller writes
    # all the same, the index being a cache the next sync repairs. The lock is
    # not re-entrant, so Save-ChatIndex, called with it held, never takes it.
    # Deferred: DEFERRED.md "The chat index's lock is a best effort"
    try {
        # its own folder, which a first write has not made: a lock that cannot
        # be made is waited for to the end
        $dir = Split-Path $script:ChatIndexPath -Parent
        New-ChatqDir $dir
        Open-ChatqLock (Join-Path $dir 'index.lock')
    }
    catch { $null }
}

function Remove-ChatIndexRow {
    # A deleted chat has to leave the index too. Without this Tab went on
    # completing a title whose transcript was gone, and the search behind it
    # then found nothing - so the completion led straight to "no chat titled
    # like that". The index is what Tab reads; deleting the file is only half.
    #
    # Rewriting the CSV is also what drops the in-memory copy: Get-ChatIndex
    # caches against the file's mtime and length, and Save-ChatIndex leaves the
    # stamp alone, so the next read sees a new stamp and re-parses.
    param([string]$Path)
    try {
        if (-not $Path -or -not (Test-Path -LiteralPath $script:ChatIndexPath)) { return }
        # from the read to the write, so a sync's save does not come between
        $lock = Open-ChatIndexLock
        try {
            $rows = @(Get-ChatIndex)
            if (-not $rows) { return }
            # -ne on paths is case-insensitive, which is what Windows needs
            $keep = @($rows | Where-Object { $_.Path -ne $Path })
            if ($keep.Count -eq $rows.Count) { return }
            Save-ChatIndex $keep
        }
        finally { if ($lock) { $lock.Dispose() } }
    }
    catch {}
}

# Deferred: DEFERRED.md "Copilot chats scoped by the folder's leaf name"
function Test-ChatIndexRowCurrent {
    # Whether an unchanged file's row can be kept as it is. A Codex row from
    # before the index kept the chat's folder has only the leaf name, which
    # two sibling repos can share, so it is read again once even though its
    # rollout did not move. A rollout with no cwd at all has nothing more to
    # give, so it is kept - else it would be read on every sync. That is
    # NoCwd, set by the read that found none: its group, 'codex', is also
    # the leaf of a repo named codex, whose old row must be read again too.
    # A Gemini chat's folder is not in its file but in projects.json, so a row
    # with none is read again while projects.json is newer than the chat. An
    # Antigravity chat's is in conversation_summaries.db: a row with none is read
    # again while that db or its -wal is newer than the chat, and a chat the db
    # says was killed leaves the index at once, though its transcript did not move.
    param($Row)
    if ($Row.Provider -eq 'antigravity') {
        # the summaries of the store the row's own chat is in
        $store = Get-ChatAgyStore ([string]$Row.Path)
        $agyHome = if ($store) { $store.Home } else { $script:ChatAgyHome }
        $s = (Get-AgySummaries -AgyHome $agyHome)[[string]$Row.Id]
        if ($s -and $s.Killed) { return $false }
        if (Get-ChatField $Row 'Cwd') { return $true }
        $db = Join-Path $agyHome 'conversation_summaries.db'
        foreach ($f in $db, "$db-wal") {
            $i = Get-Item -LiteralPath $f -EA SilentlyContinue
            if ($i -and $i.LastWriteTimeUtc.Ticks -gt $Row.Mtime) { return $false }
        }
        return $true
    }
    if ($Row.Provider -eq 'gemini') {
        if (Get-ChatField $Row 'Cwd') { return $true }
        $pj = Get-Item -LiteralPath (Join-Path $script:ChatGeminiHome 'projects.json') -EA SilentlyContinue
        return -not ($pj -and $pj.LastWriteTimeUtc.Ticks -gt $Row.Mtime)
    }
    if ($Row.Provider -eq 'copilotcli') {
        # a rename rewrites workspace.yaml alone: the chat's own file does not move
        $name = (Read-CopilotCliWorkspace ([string]$Row.Path))['name']
        return -not $name -or (Format-ChatTitle $name) -eq $Row.Title
    }
    if ($Row.Provider -ne 'codex') { return $true }
    return [bool](Get-ChatField $Row 'Cwd') -or [bool](Get-ChatField $Row 'NoCwd')
}

# Sync-ChatIndex has two engines: the overlay's exe for the providers it reads
# (--index-sync, native/overlay/src/indexcli.rs), and Sync-ChatIndexPs for the
# rest, and for all of them when the exe does not do it. CHATQ_ENGINE_INDEX=ps
# leaves every one to PowerShell.
# The rows the exe has to write, indexcli.rs' FORMAT: both go up with any change
# to a describer or to a row, so an exe older than the scripts refuses
$script:ChatIndexFormat = 1
# how long the exe may take
$script:ChatIndexExeSeconds = 120
# an exe that refused these arguments or hung, not started again by this session
$script:ChatIndexExeRefused = $null

function Get-ChatIndexExeHomes {
    # the providers the exe reads (index::Provider::parse,
    # native/overlay/collect), each with the option its folder goes under and
    # that folder: one more provider is one more line
    [ordered]@{
        claude     = '--claude-home', $script:ChatClaudeHome
        codex      = '--codex-home', $script:ChatCodexHome
        gemini     = '--gemini-home', $script:ChatGeminiHome
        copilotcli = '--copilot-home', $script:ChatCopilotCliHome
    }
}

function Get-ChatIndexExe {
    # the overlay's exe of the version that is running, or '' for none. Never
    # bin/current, which can hold another version's, and not found through
    # overlay.ps1, which not every part set loads
    if (-not $script:ChatqIsWindows -or ([string]$env:CHATQ_ENGINE_INDEX).Trim() -eq 'ps') { return '' }
    # the exe writes chat-index.csv under its --data, whatever the path here says
    if ((Split-Path $script:ChatIndexPath -Leaf) -ne 'chat-index.csv') { return '' }
    $exe = [System.IO.Path]::Combine($script:ChatRoot, 'bin', $script:ChatVersion, 'x86_64-pc-windows-msvc', 'chatq-overlay.exe')
    if ($exe -eq $script:ChatIndexExeRefused -or -not [System.IO.File]::Exists($exe)) { return '' }
    return $exe
}

function Invoke-ChatIndexExe {
    # the sync of $Names in the exe and their rows read back, or $null for
    # Sync-ChatIndexPs to do it instead. index.lock is the exe's to take: held
    # here across the call, the exe would wait it out
    param([string]$Exe, [string[]]$Names, [switch]$Force)
    try {
        # full paths from these variables: a relative one is taken from $PWD
        # here, and would be from the process's folder there
        $full = { param($p) $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($p) }
        $argv = @('--index-sync', '--format', [string]$script:ChatIndexFormat, '--data', (& $full (Split-Path $script:ChatIndexPath -Parent)))
        foreach ($h in (Get-ChatIndexExeHomes).Values) { $argv += $h[0], (& $full $h[1]) }
        if ($Force) { $argv += '--force' }
        $argv += '--provider', ($Names -join ',')
        $said = [System.Collections.Generic.List[string]]::new()
        $r = Invoke-ChatqProcess -Exe $Exe -ArgList $argv -TimeoutSec $script:ChatIndexExeSeconds -OnLine { param($line) $said.Add($line) }
        # nor one that ran out its time: the next command would wait it out too
        if ($r.Stopped) { $script:ChatIndexExeRefused = $Exe; return $null }
        # 3 a row format or a provider it does not have, 64 arguments it does
        # not read, 101 an exe from before the verb: each would say so again
        if ($r.ExitCode -in 3, 64, 101) { $script:ChatIndexExeRefused = $Exe }
        if ($r.ExitCode -ne 0) { return $null }
        $answer = ($said -join "`n") | ConvertFrom-Json
        $counted = Get-ChatField $answer 'rows'
        if ($null -eq $counted) { return $null }
        # where the exe wrote, read again whatever the stamp says. Else the
        # stamp tells, as in Sync-ChatIndexPs: an unchanged index is not
        # parsed again
        if (Get-ChatField $answer 'wrote') { $script:ChatIndexStamp = $null }
        $all = @(Get-ChatIndex)
        $rows = @(foreach ($n in $Names) { foreach ($row in $all) { if ($row.Provider -eq $n) { $row } } })
        # none read of rows the exe counted is a read that failed
        if ([int]$counted -gt 0 -and -not $rows.Count) { return $null }
        return , $rows
    }
    catch { return $null }
}

function Sync-ChatIndex {
    # returns the index rows for $Provider, re-reading only what changed, in
    # the order asked
    param([string[]]$Provider, [switch]$Force)
    # each name once, as ChatProviders has it; an unknown one stays, for
    # Sync-ChatIndexPs to warn of
    $names = [System.Collections.Generic.List[string]]::new()
    foreach ($n in $(if ($Provider) { $Provider } else { @($script:ChatProviders.Keys) })) {
        $known = @(@($script:ChatProviders.Keys) -eq $n)
        $name = if ($known.Count) { $known[0] } else { $n }
        if ($names -notcontains $name) { $names.Add($name) }
    }
    $exe = Get-ChatIndexExe
    $exeNames = @((Get-ChatIndexExeHomes).Keys)
    $theirs = @($names | Where-Object { $exeNames -contains $_ })
    if (-not $exe -or -not $theirs.Count) { return Sync-ChatIndexPs -Provider $names -Force:$Force }
    # here first: the exe knows only its own providers' files by a tombstone,
    # and starts no ghost watch
    Clear-ChatTombstones
    $got = Invoke-ChatIndexExe $exe $theirs -Force:$Force
    if ($null -eq $got) { return Sync-ChatIndexPs -Provider $names -Force:$Force }
    $ours = @($names | Where-Object { $exeNames -notcontains $_ })
    if (-not $ours.Count) { return $got }
    $rows = @($got) + @(Sync-ChatIndexPs -Provider $ours -Force:$Force)
    foreach ($n in $names) { $rows | Where-Object { $_.Provider -eq $n } }
}

function Sync-ChatIndexPs {
    # Sync-ChatIndex in PowerShell alone: the exe's stand-in, and what the
    # exe's rows are held to (tests/sections/index-sync-exe.ps1)
    param([string[]]$Provider, [switch]$Force)
    # before indexing, so a chat the window wrote back never gets indexed
    Clear-ChatTombstones
    $names = if ($Provider) { $Provider } else { @($script:ChatProviders.Keys) }
    # the index's version as this scan read it, to tell at the save whether
    # another writer came in
    $seen = Get-ChatIndexStamp
    $cached = @(Get-ChatIndex)
    $old = @{}
    foreach ($r in $cached) {
        if (-not $r.Path) { continue }
        if ($Force -and $names -contains $r.Provider) { continue }
        $old[$r.Path] = $r
    }

    $rows = [System.Collections.Generic.List[object]]::new()
    # the paths described this pass
    $made = @{}
    $fresh = 0
    $reused = 0
    foreach ($name in $names) {
        $p = $script:ChatProviders[$name]
        if (-not $p) { Write-Warning "unknown provider '$name'"; continue }
        foreach ($file in @(& $p.Discover)) {
            $hit = $old[$file.FullName]
            if ($hit -and $hit.Size -eq $file.Length -and $hit.Mtime -eq $file.LastWriteTimeUtc.Ticks -and (Test-ChatIndexRowCurrent $hit)) {
                $rows.Add($hit)     # unchanged since last time
                $reused++
                continue
            }
            $rec = & $p.Describe $file
            if (-not $rec) { continue }
            $fresh++
            $made[$file.FullName] = $true
            $rows.Add([pscustomobject]@{
                    Provider = $name
                    Path     = $file.FullName
                    Size     = $file.Length
                    Mtime    = $file.LastWriteTimeUtc.Ticks
                    Id       = $rec.Id
                    Title    = $rec.Title
                    Titled   = $rec.TitleSource
                    Group    = $rec.Group
                    Cwd      = Get-ChatField $rec 'Cwd'
                    NoCwd    = ($name -eq 'codex' -and -not (Get-ChatField $rec 'Cwd'))
                    Hidden   = [bool]$rec.Hidden
                    When     = $rec.When.ToString('o')
                    First    = @($rec.First)
                    Last     = @($rec.Last)
                })
        }
    }
    # only rewrite when something actually moved - the write is the expensive part
    $others = @($cached | Where-Object { $names -notcontains $_.Provider })
    $stale = ($reused + $others.Count) -ne $cached.Count
    $mine = $rows.ToArray()
    if ($fresh -or $stale) {
        # not taken while describing: a scan can outlast the 3 s the other
        # writers wait
        $lock = Open-ChatIndexLock
        try {
            $changed = (Get-ChatIndexStamp) -ne $seen
            if ($changed) {
                $again = @(Get-ChatIndex)
                # nothing read of a file that is there is a read that failed:
                # the first read's rows of the other providers stand
                if ($again.Count -or -not (Test-Path -LiteralPath $script:ChatIndexPath)) {
                    $others = @($again | Where-Object { $names -notcontains $_.Provider })
                }
            }
            # a chat deleted during the scan has had its row taken out, or had
            # none yet: neither may be written. A row of these providers that
            # another sync added after this scan listed the files is dropped
            # here; the next sync finds it again
            $mine = @($mine | Where-Object { -not ($changed -or $made[$_.Path]) -or [System.IO.File]::Exists($_.Path) })
            # silently: "new or changed" counts any transcript whose mtime
            # moved, which includes every session merely being typed in right
            # now, so the number read as "you made 4 chats" when nobody made any
            Save-ChatIndex @($others + $mine)
        }
        finally { if ($lock) { $lock.Dispose() } }
    }
    return $mine
}

function chatindex {
    <#
    .SYNOPSIS
    Rebuild the chat index that searches and tab completion run off.
    .DESCRIPTION
    Normally unnecessary: every chatfind refreshes the index incrementally,
    re-reading only transcripts whose size or mtime changed. Use -Force to
    discard what is cached and read every transcript again.
    #>
    param([string[]]$Provider, [switch]$Force)
    Set-StrictMode -Off
    $rows = Sync-ChatIndex -Provider $Provider -Force:$Force
    $names = if ($Provider) { $Provider } else { @($script:ChatProviders.Keys) }
    Write-Host "indexed $($rows.Count) chats from: $($names -join ', ')"
}

#endregion

#region generic helpers -------------------------------------------------------

function Get-ChatAge {
    param([datetime]$When)
    $s = ([datetime]::Now - $When).TotalSeconds
    if ($s -lt 60) { return 'now' }
    if ($s -lt 3600) { return "$([math]::Floor($s / 60))m" }
    if ($s -lt 86400) { return "$([math]::Floor($s / 3600))h" }
    if ($s -lt 2592000) { return "$([math]::Floor($s / 86400))d" }
    if ($s -lt 31536000) { return "$([math]::Floor($s / 2592000))mo" }
    return "$([math]::Floor($s / 31536000))y"
}

function Format-ChatMessages {
    param([string[]]$Messages, [int]$Width = 100, [string]$Indent = '          ')
    if (-not $Messages) { return '' }
    ($Messages | ForEach-Object {
        $t = $_.Substring(0, [Math]::Min($Width, $_.Length))
        if ($_.Length -gt $Width) { $t += '...' }
        $t
    }) -join "`n$Indent"
}

function Get-ChatAgyStore {
    <#
    The one brain\<id> check, the twin of agy_store (runpre.rs): from an
    Antigravity chat's own transcript path, <home>\brain\<id>\.system_generated\
    logs\transcript.jsonl (names by case-blind match, home and id not empty),
    {Home, Id, AppDataDir} - AppDataDir the home's own name, $null for the
    CLI's antigravity-cli, agy's default - or $null where the path is not that.
    #>
    param([string]$Path)
    if ($Path -notmatch '^(?<home>.+)[\\/]brain[\\/](?<id>[^\\/]+)[\\/]\.system_generated[\\/]logs[\\/]transcript\.jsonl\z') { return $null }
    $leaf = @($Matches.home -split '[\\/]')[-1]
    return [pscustomobject]@{ Home = $Matches.home; Id = $Matches.id; AppDataDir = $(if ($leaf -and $leaf -ine 'antigravity-cli') { $leaf } else { $null }) }
}

function Get-ChatSlug {
    # Claude's name for a project folder: the whole path, with every character
    # that is not a letter or digit turned into a dash. A drive's root keeps
    # its slash: Claude calls C:\ C--, and C: alone is another folder.
    param([string]$Path)
    $p = $Path.TrimEnd('\', '/')
    if ($p -eq '' -or $p -match '^[A-Za-z]:$') { $p = $Path }
    return ($p -replace '[^A-Za-z0-9]', '-')
}

function Format-ChatTitle {
    param([string]$Text, [int]$Width = 60)
    if (-not $Text) { return '(empty)' }
    $t = ($Text -replace '\s+', ' ').Trim()
    if ($t.Length -gt $Width) { $t = $t.Substring(0, $Width).TrimEnd() + '...' }
    return $t
}

function Test-ChatNoise {
    # prompts that are machinery, not something the user typed
    param([string]$Text)
    $Text.StartsWith('<') -or $Text.StartsWith('Caveat') -or $Text -like '*system-reminder*' -or
    $Text -like '`[Request interrupted*'
}

function Select-ChatDistinctRun {
    # drop consecutive repeats - Codex re-injects the same prompt every turn
    param([string[]]$Texts)
    $out = [System.Collections.Generic.List[string]]::new()
    $prev = $null
    foreach ($t in $Texts) {
        # compare on a normalized prefix: re-injections differ in punctuation
        $key = ($t -replace '[^\w]', '').ToLowerInvariant()
        $key = $key.Substring(0, [Math]::Min(80, $key.Length))
        if ($key -ne $prev) { $out.Add($t) }
        $prev = $key
    }
    # plain array, not comma-wrapped: callers pipe this straight into Select-Object
    return $out.ToArray()
}

function Open-ChatRead {
    # Codex holds every rollout open for the life of the window. OpenRead asks
    # for FileShare.Read, which collides with that writer and throws, so no
    # Codex chat ever reached the index - discovery found the files and Describe
    # then returned null on all of them. Share what the writer holds.
    param([string]$Path)
    [System.IO.FileStream]::new($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read,
        ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
}

function Read-ChatAllText {
    # File::ReadAllText shares no better than OpenRead does
    param([string]$Path)
    $fs = Open-ChatRead $Path
    try {
        $sr = [System.IO.StreamReader]::new($fs, [System.Text.Encoding]::UTF8)
        try { return $sr.ReadToEnd() } finally { $sr.Dispose() }
    }
    finally { $fs.Dispose() }
}

function Read-ChatTextAt {
    # -Count bytes of an open file as UTF-8 text, from -At bytes past -From
    # (Begin, or End with -At negative) - fewer where the file ends first.
    # Read until it has them all: one Read may hand back less
    param($Stream, [int64]$At, [int]$Count, [System.IO.SeekOrigin]$From = [System.IO.SeekOrigin]::Begin)
    $buf = [byte[]]::new($Count)
    $null = $Stream.Seek($At, $From)
    $n = 0
    while ($n -lt $Count) {
        $got = $Stream.Read($buf, $n, $Count - $n)
        if ($got -le 0) { break }
        $n += $got
    }
    return [System.Text.Encoding]::UTF8.GetString($buf, 0, $n)
}

function Read-ChatChunk {
    # head+tail only - transcripts run to megabytes and there are thousands
    param([string]$Path, [int]$Size = 524288)
    $fi = [System.IO.FileInfo]::new($Path)
    try { $fs = Open-ChatRead $Path } catch { return $null }  # can vanish mid-scan
    try {
        if ($fi.Length -le 2 * $Size) {
            $buf = [byte[]]::new($fi.Length)
            $fs.Read($buf, 0, $buf.Length) | Out-Null
            return [pscustomobject]@{ Head = [System.Text.Encoding]::UTF8.GetString($buf); Tail = ''; Split = $false }
        }
        $hb = [byte[]]::new($Size)
        $fs.Read($hb, 0, $Size) | Out-Null
        $tb = [byte[]]::new($Size)
        $fs.Seek(-$Size, [System.IO.SeekOrigin]::End) | Out-Null
        $fs.Read($tb, 0, $Size) | Out-Null
        return [pscustomobject]@{
            Head  = [System.Text.Encoding]::UTF8.GetString($hb)
            Tail  = [System.Text.Encoding]::UTF8.GetString($tb)
            Split = $true
        }
    }
    finally { $fs.Dispose() }
}

function Get-ChatJsonLines {
    # index scan for a marker, not a line split + pipeline - that was 10x slower.
    # several markers may be given: the first one present in the text wins, which
    # covers writers that emit compact JSON and ones that pad after the colon
    param([string]$Text, [string[]]$Marker, [int]$Count, [switch]$FromEnd,
        [string[]]$Skip = @('"tool_result"', '"isMeta":true', 'system-reminder'))
    $out = [System.Collections.Generic.List[string]]::new()
    if (-not $Text) { return , @() }
    $needle = $Marker | Where-Object { $Text.IndexOf($_, [StringComparison]::Ordinal) -ge 0 } | Select-Object -First 1
    if (-not $needle) { return , @() }
    $Marker = $needle
    $pos = if ($FromEnd) { $Text.Length - 1 } else { 0 }
    while ($out.Count -lt $Count) {
        $j = if ($FromEnd) { $Text.LastIndexOf($Marker, [Math]::Min($pos, $Text.Length - 1), [StringComparison]::Ordinal) }
        else { $Text.IndexOf($Marker, $pos, [StringComparison]::Ordinal) }
        if ($j -lt 0) { break }
        $s = $Text.LastIndexOf("`n", $j) + 1
        $e = $Text.IndexOf("`n", $j)
        if ($e -lt 0) { $e = $Text.Length }
        $line = $Text.Substring($s, $e - $s)
        # skip before counting, not after parsing: a chat can have hundreds of
        # tool-result lines carrying the same marker, which would fill the quota
        $keep = $line.Length -lt 200000
        if ($keep) { foreach ($s2 in $Skip) { if ($line -like "*$s2*") { $keep = $false; break } } }
        if ($keep) {
            if ($FromEnd) { $out.Insert(0, $line) } else { $out.Add($line) }
        }
        $pos = if ($FromEnd) { $s - 1 } else { $e + 1 }
        if ($FromEnd -and $pos -lt 0) { break }
        if (-not $FromEnd -and $pos -ge $Text.Length) { break }
    }
    return , $out.ToArray()
}

#region transcript fields: one reader each, for Claude and Codex alike
# Both write one JSON record a line; these take text already read, so each
# caller keeps the read its cost allows. A value quoted inside a record's
# text is escaped, and never matches.

function Get-ChatLastStamp {
    <#
    When a chat last did anything: the last "timestamp" in -Text, as local
    time, $null when it holds none or that one does not parse. Claude writes
    records with no timestamp - cost-state, mode, last-prompt - as a chat is
    merely opened or its process ends, so this, not the file's write time, is
    when it was last at work; every Codex record carries one. A record with a
    turn in it carries its timestamp last, so the last match is the newest
    even in a tail that begins mid-line. -Cap: never later than this - the
    file's write time, since a clock set back makes no record newer than it.
    #>
    param([string]$Text, $Cap = $null)
    if (-not $Text) { return $null }
    $m = [regex]::Match($Text, '"timestamp"\s*:\s*"([^"]+)"', [System.Text.RegularExpressions.RegexOptions]::RightToLeft)
    if (-not $m.Success) { return $null }
    $at = [DateTimeOffset]::MinValue
    if (-not [DateTimeOffset]::TryParse($m.Groups[1].Value, [cultureinfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::AssumeUniversal, [ref]$at)) { return $null }
    $t = $at.LocalDateTime
    if ($null -ne $Cap -and $t -gt $Cap) { return $Cap }
    return $t
}

function Get-ChatCwds {
    # Every "cwd" in -Text, unescaped, in file order - the caller picks the
    # first, the last, or the one that fits. Claude names it on every record
    # (d:\ and D:\ both turn up for one folder); Codex in session_meta and in
    # each turn_context, with a space after the colon. Written out one by
    # one, so take it in @() for a count.
    param([string]$Text)
    if (-not $Text) { return }
    foreach ($m in [regex]::Matches($Text, '"cwd"\s*:\s*"((?:[^"\\]|\\.)*)"')) {
        $v = Convert-ChatJsonEscaped $m.Groups[1].Value
        if ($v) { $v }
    }
}

function Get-ChatLastMode {
    # The last permissionMode in -Text - the mode a Claude chat runs in,
    # which a typed prompt's record carries - or $null
    param([string]$Text)
    if (-not $Text) { return $null }
    $m = [regex]::Match($Text, '"permissionMode"\s*:\s*"([A-Za-z]+)"', [System.Text.RegularExpressions.RegexOptions]::RightToLeft)
    if ($m.Success) { return $m.Groups[1].Value }
    return $null
}

#endregion

function Get-ChatTimestampFromText {
    # the head/tail chunks are already in hand - no second read of the file
    param($Prompts, [System.IO.FileInfo]$File)
    foreach ($t in @($Prompts.Tail, $Prompts.Head)) {
        $at = Get-ChatLastStamp $t $File.LastWriteTime
        if ($at) { return $at }
    }
    return $File.LastWriteTime
}

function Get-ChatHeadTailPrompts {
    # walk head and tail for prompt lines, parse only those, and fall back to the
    # whole file when one turn is bigger than the chunk and hides every prompt
    param([string]$Path, [string[]]$Marker, [scriptblock]$Parse, [int]$Count = $script:ChatPreview)
    $chunk = Read-ChatChunk $Path
    if (-not $chunk) { return $null }
    $scan = $Count * 4   # over-fetch: some candidates parse out as noise
    $head = $chunk.Head
    $tail = if ($chunk.Split) { $chunk.Tail } else { $chunk.Head }
    $first = @(); $last = @()
    foreach ($pass in 1, 2) {
        # assign before piping - these return comma-wrapped arrays
        $headLines = Get-ChatJsonLines $head $Marker $scan
        $tailLines = Get-ChatJsonLines $tail $Marker $scan -FromEnd
        $headTexts = Select-ChatDistinctRun @($headLines | ForEach-Object { & $Parse $_ } | Where-Object { $_ })
        $tailTexts = Select-ChatDistinctRun @($tailLines | ForEach-Object { & $Parse $_ } | Where-Object { $_ })
        $first = @($headTexts | Select-Object -First $Count)
        $last = @($tailTexts | Select-Object -Last $Count)
        if (-not $chunk.Split -or ($first.Count -gt 0 -and $last.Count -gt 0)) { break }
        if ($pass -eq 1) {
            $head = Read-ChatAllText $Path
            $tail = $head
            $chunk = [pscustomobject]@{ Head = $head; Tail = ''; Split = $false }
        }
    }
    return [pscustomobject]@{ First = $first; Last = $last; Head = $chunk.Head; Tail = $chunk.Tail }
}

function Convert-ChatJsonEscaped {
    # \n, \" and friends, without parsing the document they came from
    param([string]$Text)
    if ($Text -notlike '*\*') { return $Text }
    try { return ('"' + $Text + '"') | ConvertFrom-Json } catch { return $Text }
}

function Get-ChatJsonString {
    # index lookup rather than regex: this runs over megabyte-sized text.
    # both spacings are tried, since writers differ on the space after the colon
    param([string]$Text, [string]$Key)
    if (-not $Text) { return $null }
    $best = -1
    $len = 0
    foreach ($anchor in @("`"$Key`":`"", "`"$Key`": `"")) {
        $i = $Text.LastIndexOf($anchor, [StringComparison]::Ordinal)
        if ($i -gt $best) { $best = $i; $len = $anchor.Length }
    }
    if ($best -lt 0) { return $null }
    $rest = $Text.Substring($best + $len)
    if ($rest -match '^((?:[^"\\]|\\.)*)"') { return $Matches[1] }
    return $null
}

#endregion
