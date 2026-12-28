# tests/sections/find-delete.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'find and delete'
$rows = @(Sync-ChatIndex)
$provs = (@($rows | ForEach-Object Provider | Sort-Object -Unique)) -join ','
Check 'the index holds all five providers' ($provs -eq 'antigravity,claude,codex,copilot,gemini') $provs

# Gemini CLI (sandbox.ps1 has its fixtures, a to h): found under GEMINI_CLI_HOME
# only, from tmp/<project>/chats/session-*.jsonl at that level and no other
$gmRows = @($rows | Where-Object { $_.Provider -eq 'gemini' })
$gmBy = @{}
foreach ($r in $gmRows) { $gmBy[[string]$r.Id] = $r }
Check 'gemini: GEMINI_CLI_HOME is the parent of .gemini, and the sandbox is where it reads' (
    $script:ChatGeminiHome -eq $gmRoot -and @($gmRows | Where-Object { $_.Path -notlike "$gmRoot\*" }).Count -eq 0) $script:ChatGeminiHome
Check 'gemini: the chats, and none of a subagent, an interrupted write, an unreadable file, a .json or Antigravity''s' (
    $gmRows.Count -eq 7 -and -not @($gmRows | Where-Object { @($_.Title) + @($_.First) + @($_.Last) -like '*never listed*' }).Count) "$($gmRows.Count): $(@($gmRows | ForEach-Object Title) -join ' | ')"
$gmRowA = $gmBy[$gmA]
Check 'gemini: the whole id from line 1, the title from the last $set summary - not a tool call''s args - and its source auto' (
    $gmRowA -and $gmRowA.Title -eq 'Gemini alpha summary' -and $gmRowA.Titled -eq 'auto') "$($gmRowA.Title) / $($gmRowA.Titled)"
$gmWhen = if ($gmRowA) { [datetime]::Parse($gmRowA.When, [System.Globalization.CultureInfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::RoundtripKind) } else { [datetime]::MinValue }
Check 'gemini: the folder from projects.json, its leaf the group, and the last message''s time the chat''s' (
    $gmRowA -and (Get-ChatqFolderKey $gmRowA.Cwd) -eq (Get-ChatqFolderKey $projA) -and $gmRowA.Group -eq 'proja' -and
    [math]::Abs(($gmWhen - $gmWhenA.LocalDateTime).TotalSeconds) -lt 2) "$($gmRowA.Cwd) / $($gmRowA.Group) / $($gmRowA.When)"
Check 'gemini: a prompt is its parts joined, or displayContent when it has one - not the expanded content' (
    $gmRowA -and @($gmRowA.First)[0] -eq 'gemini fixture alpha prompt' -and @($gmRowA.Last) -contains 'gemini later prompt shown' -and
    -not (@($gmRowA.First) + @($gmRowA.Last) -like '*RAW*')) (($gmRowA.First + $gmRowA.Last) -join ' | ')
$gmRowB = $gmBy[$gmB]
Check 'gemini: a string for content and no summary: the first message is the title' (
    $gmRowB -and $gmRowB.Title -eq 'plain gemini question' -and $gmRowB.Titled -eq 'first message') "$($gmRowB.Title) / $($gmRowB.Titled)"
$gmRowC = $gmBy[$gmC]
Check 'gemini: a folder named by a hash has no cwd, and the group gemini' (
    $gmRowC -and -not $gmRowC.Cwd -and $gmRowC.Group -eq 'gemini') "$($gmRowC.Cwd) / $($gmRowC.Group)"
function Get-GmRowWhen($Row) { if ($Row) { [datetime]::Parse($Row.When, [System.Globalization.CultureInfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::RoundtripKind) } else { [datetime]::MinValue } }
Check 'gemini: a chat''s time is its last message''s, not line 1''s and not the file''s' (
    [math]::Abs(((Get-GmRowWhen $gmRowB) - $gmAt.AddMinutes(2).LocalDateTime).TotalSeconds) -lt 2 -and
    [math]::Abs(((Get-GmRowWhen ($gmRows | Where-Object { $_.Id -eq 'c9d0e1f2' })) - $gmAt.AddMinutes(1).LocalDateTime).TotalSeconds) -lt 2) "$($gmRowB.When)"
$gmRowNoMeta = @($gmRows | Where-Object { $_.Id -eq 'c9d0e1f2' })[0]
Check 'gemini: a file with no first line is named by the file name''s 8 characters of the id, and its folder is still its project''s' (
    $gmRowNoMeta -and $gmRowNoMeta.Title -eq 'gemini file with no metadata line' -and $gmRowNoMeta.Group -eq 'proja' -and
    (Get-ChatqFolderKey $gmRowNoMeta.Cwd) -eq (Get-ChatqFolderKey $projA)) "$($gmRowNoMeta.Group) / $($gmRowNoMeta.Cwd)"
Check 'gemini: a project whose slug begins with another''s has its own folder and group' (
    $gmBy[$gmG] -and (Get-ChatqFolderKey $gmBy[$gmG].Cwd) -eq (Get-ChatqFolderKey $projM) -and $gmBy[$gmG].Group -eq 'proja-mobile') "$($gmBy[$gmG].Cwd) / $($gmBy[$gmG].Group)"
Check 'gemini: a Hangul prompt is read as UTF-8' ($gmBy[$gmH] -and $gmBy[$gmH].Title -eq "gemini $tHan") "$($gmBy[$gmH].Title)"
$gmScopeA = Get-ChatProjectScope $projA
$gmScopeM = Get-ChatProjectScope $projM
Check 'gemini: a project holds its own chats only - proja is not proja-mobile, a hash folder is no project''s' (
    (Test-ChatInProject $gmRowA $gmScopeA) -and -not (Test-ChatInProject $gmBy[$gmG] $gmScopeA) -and (Test-ChatInProject $gmBy[$gmG] $gmScopeM) -and
    -not (Test-ChatInProject $gmRowA $gmScopeM) -and -not (Test-ChatInProject $gmRowC $gmScopeA))
$gmHere = @(chatfind 'gemini' -Provider gemini)
$gmAll = @(chatfind 'gemini' -Provider gemini -AllProjects)
Check 'gemini: chatfind -Provider gemini lists the project''s chats, -AllProjects the hash folder''s and proja-mobile''s too' (
    $gmHere.Count -eq 5 -and $gmHere[0].Provider -eq 'gemini' -and @($gmHere | Where-Object { $_.Id -in $gmC, $gmG }).Count -eq 0 -and
    $gmAll.Count -eq 7 -and @($gmAll | Where-Object { $_.Id -in $gmC, $gmG }).Count -eq 2) "$($gmHere.Count) / $($gmAll.Count)"
$gmProv = @(chatproviders | Where-Object { $_.Provider -eq 'gemini' })
Check 'gemini: chatproviders names it, with its chats and its root, and no CLI' (
    $gmProv.Count -eq 1 -and $gmProv[0].Present -and $gmProv[0].Chats -eq 7 -and $gmProv[0].Root -eq (Join-Path $gmRoot 'tmp') -and -not $gmProv[0].Cli) "$($gmProv.Chats) $($gmProv.Root)"
Check 'gemini: -Provider g completes to gemini' (@((TabExpansion2 -inputScript 'chatfind -Provider g' -cursorColumn 20).CompletionMatches | ForEach-Object CompletionText) -contains 'gemini')
$gmJob = New-ChatqJob -Row $gmRowA -Prompt 'hello'
Check 'gemini: a prompt cannot be queued into one' ($gmJob.Code -eq 'provider' -and $gmJob.Error -like '*nothing can resume a gemini chat*') "$($gmJob.Code) $($gmJob.Error)"
$gmOut = (chatarchive $gmB -NoWait *>&1 | Out-String)
Check 'gemini: chatarchive keeps the chat and says why' ((Test-Path -LiteralPath $gmPathB) -and $gmOut -like '*KEPT*plain gemini question*' -and $gmOut -like '*not archived yet*') $gmOut
chatrm 'b2c3d4e5-0000-4000-8000-000000000000' -NoWait *> $null 3> $null
Check 'gemini: an id that only starts like a chat''s deletes nothing' (Test-Path -LiteralPath $gmPathB)
chatrm $gmDoom -NoWait *> $null
Check 'gemini: chatrm by its whole id deletes the file and its row, and leaves the project''s logs.json' (
    -not (Test-Path -LiteralPath $gmPathDoom) -and -not @(Get-ChatIndex | Where-Object { $_.Id -eq $gmDoom }) -and (Test-Path -LiteralPath $gmLogs) -and
    (Test-Path -LiteralPath $gmPathA))
# where a chat's folder comes from: projects.json, else the .project_root in its
# project's folder. Three throwaway projects, put away again after: r has only
# the marker, d a marker and projects.json that disagree, z neither - until
# projects.json names it, with its chat not touched since.
$gmJson0 = [System.IO.File]::ReadAllText((Join-Path $gmRoot 'projects.json'))
$gmFold = [ordered]@{}
foreach ($s in 'projr', 'projd', 'projz') { $gmFold[$s] = Join-Path $gmHome "elsewhere\$s" }
function Set-GmProjects([string[]]$Slugs, [double]$Days) {
    $map = [ordered]@{ ($projA.ToLowerInvariant()) = 'proja'; ($projM.ToLowerInvariant()) = 'proja-mobile' }
    foreach ($s in $Slugs) { $map[$gmFold[$s]] = $s }
    $pj = Join-Path $gmRoot 'projects.json'
    [System.IO.File]::WriteAllText($pj, (Get-GmJson ([ordered]@{ projects = $map })), $utf8)
    # a stamp of its own each time: the roots are cached against it
    (Get-Item -LiteralPath $pj).LastWriteTimeUtc = $gmAt.UtcDateTime.AddDays($Days)
}
$gmTmpIds = @{ projr = 'a0b1c2d3-e4f5-4a67-8b89-0a1b2c3d4e5f'; projd = 'b1c2d3e4-f5a6-4b78-8c9a-1b2c3d4e5f60'; projz = 'c2d3e4f5-a6b7-4c89-8dab-2c3d4e5f6071' }
foreach ($s in 'projr', 'projd', 'projz') {
    $null = New-FakeGemini (Join-Path $gmRoot "tmp\$s\chats") @((Get-GmMeta $gmTmpIds[$s]), (Get-GmMsg 'm1' 1 'user' "gemini folder source $s")) "session-2026-12-06T00-00-$($gmTmpIds[$s].Substring(0, 8)).jsonl" 1
}
[System.IO.File]::WriteAllText((Join-Path $gmRoot 'tmp\projr\.project_root'), "$($gmFold['projr'])`n", $utf8)
[System.IO.File]::WriteAllText((Join-Path $gmRoot 'tmp\projd\.project_root'), "$($gmFold['projr'])`n", $utf8)
Set-GmProjects @('projd') 1
$gmTmp = @{}
foreach ($r in (Sync-ChatIndex -Provider gemini)) { $gmTmp[[string]$r.Id] = $r }
$gmR = $gmTmp[$gmTmpIds['projr']]; $gmD = $gmTmp[$gmTmpIds['projd']]; $gmZ = $gmTmp[$gmTmpIds['projz']]
Check 'gemini: with no projects.json entry the folder is the .project_root''s, its leaf the group' (
    $gmR -and $gmR.Cwd -eq $gmFold['projr'] -and $gmR.Group -eq 'projr') "$($gmR.Cwd) / $($gmR.Group)"
Check 'gemini: projects.json wins over a .project_root that names another folder' (
    $gmD -and $gmD.Cwd -eq $gmFold['projd'] -and $gmD.Group -eq 'projd') "$($gmD.Cwd) / $($gmD.Group)"
Check 'gemini: a folder named by neither has no cwd, and the group gemini' ($gmZ -and -not $gmZ.Cwd -and $gmZ.Group -eq 'gemini') "$($gmZ.Cwd) / $($gmZ.Group)"
Set-GmProjects @('projd', 'projz') 2
$gmZ = @(Sync-ChatIndex -Provider gemini | Where-Object { $_.Id -eq $gmTmpIds['projz'] })[0]
Check 'gemini: a chat read before projects.json named its folder is read again, though its file did not change' (
    $gmZ -and $gmZ.Cwd -eq $gmFold['projz'] -and $gmZ.Group -eq 'projz') "$($gmZ.Cwd) / $($gmZ.Group)"
foreach ($s in 'projr', 'projd', 'projz') { Remove-Item -LiteralPath (Join-Path $gmRoot "tmp\$s") -Recurse -Force }
[System.IO.File]::WriteAllText((Join-Path $gmRoot 'projects.json'), $gmJson0, $utf8)
$gmRows = @(Sync-ChatIndex -Provider gemini)
Check 'gemini: the throwaway projects are gone from the index, and the sandbox as it was' (
    $gmRows.Count -eq 6 -and -not @($gmRows | Where-Object { $_.Id -in $gmTmpIds.Values }).Count) $gmRows.Count

# Antigravity's CLI (sandbox.ps1 has its fixtures, a to d and the negatives): found
# under antigravity-cli\brain and, as the sidebar's store, antigravity\brain (e),
# and read through conversation_summaries.db
$agRows = @($rows | Where-Object { $_.Provider -eq 'antigravity' })
$agBy = @{}
foreach ($r in $agRows) { $agBy[[string]$r.Id] = $r }
function Get-AgRowWhen($Row) { if ($Row) { [datetime]::Parse($Row.When, [System.Globalization.CultureInfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::RoundtripKind) } else { [datetime]::MinValue } }
Check 'antigravity: the CLI home follows GEMINI_CLI_HOME, and the sandbox is where it reads - the CLI''s brain and the sidebar''s alone' (
    $script:ChatAgyHome -eq $agRoot -and @($agRows | Where-Object { $_.Path -notlike "$agRoot\brain\*" -and $_.Path -notlike "$agSide\brain\*" }).Count -eq 0) $script:ChatAgyHome
Check 'antigravity: the four chats, the sidebar''s with them - none of a killed one, a conversations/ .db, an implicit/ .pb, a brain folder that is no GUID or transcript_full.jsonl' (
    $agRows.Count -eq 4 -and $agBy[$agA] -and $agBy[$agB] -and $agBy[$agC] -and $agBy[$agHub] -and
    -not @($agRows | Where-Object { @($_.Title) + @($_.First) + @($_.Last) -like '*never listed*' }).Count -and
    @($agRows | Where-Object { $_.Path -like '*transcript_full*' }).Count -eq 0) "$($agRows.Count): $(@($agRows | ForEach-Object Title) -join ' | ')"
Check 'antigravity: the summaries db was read through winsqlite3, and the third row is in its -wal' (
    (Get-Item -LiteralPath (Join-Path $agRoot 'conversation_summaries.db-wal')).Length -gt 0 -and
    (Get-AgySummaries)[$agB].Title -eq 'Agy beta title' -and (Get-AgySummaries)[$agK].Killed -and -not (Get-AgySummaries)[$agA].Killed)
Check 'antigravity: no scratch copy of the db is left behind' (-not @(Get-ChildItem -LiteralPath (Join-Path $script:ChatRoot 'data') -Directory -Filter 'agy-*' -EA SilentlyContinue).Count)
Check 'antigravity: a /plan prompt is shown without it, the metadata dropped, and the title is that first prompt' (
    $agBy[$agA].Title -eq 'agy alpha first prompt' -and $agBy[$agA].Titled -eq 'first message' -and
    @($agBy[$agA].First)[0] -eq 'agy alpha first prompt' -and @($agBy[$agA].Last) -contains 'agy alpha later prompt' -and
    -not (@($agBy[$agA].First) + @($agBy[$agA].Last) -like '*plan*' -or @($agBy[$agA].First) + @($agBy[$agA].Last) -like '*ADDITIONAL*')) (($agBy[$agA].First + $agBy[$agA].Last) -join ' | ')
Check 'antigravity: the id is the brain folder''s GUID' ($agBy[$agA].Path -like "*\brain\$agA\.system_generated\logs\transcript.jsonl")
Check 'antigravity: the sidebar''s chat is read through the sidebar''s own summaries db, not the CLI''s: its title, and its path in its own brain' (
    $agBy[$agHub].Title -eq 'Agy hub chat' -and $agBy[$agHub].Titled -eq 'auto' -and $agBy[$agHub].Path -eq $agPathHub -and
    @($agBy[$agHub].First)[0] -eq 'agy hub first prompt') "$($agBy[$agHub].Title) / $($agBy[$agHub].Titled)"
Check 'antigravity: a title in the summaries row is the chat''s, its source auto' ($agBy[$agB].Title -eq 'Agy beta title' -and $agBy[$agB].Titled -eq 'auto') "$($agBy[$agB].Title) / $($agBy[$agB].Titled)"
Check 'antigravity: the folder is the first workspace_uris entry, its leaf the group - and not the one last_conversations.json says' (
    (Get-ChatqFolderKey $agBy[$agB].Cwd) -eq (Get-ChatqFolderKey $projA) -and $agBy[$agB].Group -eq 'proja') "$($agBy[$agB].Cwd) / $($agBy[$agB].Group)"
Check 'antigravity: a chat with no summaries row has the folder last_conversations.json names; a Hangul prompt is read as UTF-8' (
    (Get-ChatqFolderKey $agBy[$agC].Cwd) -eq (Get-ChatqFolderKey $projM) -and $agBy[$agC].Group -eq 'projA-Mobile' -and $agBy[$agC].Title -eq "agy $tHan") "$($agBy[$agC].Cwd) / $($agBy[$agC].Group) / $($agBy[$agC].Title)"
Check 'antigravity: a row with no folder anywhere has the group antigravity' (-not $agBy[$agA].Cwd -and $agBy[$agA].Group -eq 'antigravity') "$($agBy[$agA].Cwd) / $($agBy[$agA].Group)"
Check 'antigravity: a chat''s time is the db''s last_modified_time, else the file''s' (
    [math]::Abs(((Get-AgRowWhen $agBy[$agB]) - $gmAt.AddMinutes(9).LocalDateTime).TotalSeconds) -lt 2 -and
    [math]::Abs(((Get-AgRowWhen $agBy[$agA]) - $gmAt.AddMinutes(7).LocalDateTime).TotalSeconds) -lt 2 -and
    [math]::Abs(((Get-AgRowWhen $agBy[$agC]) - $gmAt.AddMinutes(2).LocalDateTime).TotalSeconds) -lt 2) "$($agBy[$agB].When) / $($agBy[$agC].When)"
$agScopeA = Get-ChatProjectScope $projA
$agScopeM = Get-ChatProjectScope $projM
Check 'antigravity: a project holds its own chats only - proja is not proja-mobile, no folder is no project''s' (
    (Test-ChatInProject $agBy[$agB] $agScopeA) -and -not (Test-ChatInProject $agBy[$agB] $agScopeM) -and (Test-ChatInProject $agBy[$agC] $agScopeM) -and
    -not (Test-ChatInProject $agBy[$agA] $agScopeA) -and -not (Test-ChatInProject $agBy[$agA] $agScopeM))
$agHere = @(chatfind 'agy' -Provider antigravity)
$agAll = @(chatfind 'agy' -Provider antigravity -AllProjects)
Check 'antigravity: chatfind -Provider antigravity lists the project''s chat, -AllProjects all four' (
    $agHere.Count -eq 1 -and $agHere[0].Provider -eq 'antigravity' -and $agHere[0].Id -eq $agB -and
    $agAll.Count -eq 4 -and @($agAll | Where-Object { $_.Id -in $agA, $agB, $agC, $agHub }).Count -eq 4) "$($agHere.Count) / $($agAll.Count)"
$agFind = @(chatfind 'alpha later' -Provider antigravity -AllProjects)
Check 'antigravity: chatfind searches a prompt''s text, and -Deep the whole transcript' (
    $agFind.Count -eq 1 -and $agFind[0].Id -eq $agA -and @(chatfind 'agy alpha last reply' -Provider antigravity -AllProjects -Deep).Count -eq 1 -and
    @(chatfind 'agy alpha last reply' -Provider antigravity -AllProjects).Count -eq 0 -and
    @(chatfind 'needle-hubdeep' -Provider antigravity -AllProjects -Deep).Count -eq 1 -and @(chatfind 'needle-hubdeep' -Provider antigravity -AllProjects).Count -eq 0)
$agProv = @(chatproviders | Where-Object { $_.Provider -eq 'antigravity' })
Check 'antigravity: chatproviders names it, with its chats and its root, and the CLI chatq would run' (
    $agProv.Count -eq 1 -and $agProv[0].Present -and $agProv[0].Chats -eq 5 -and $agProv[0].Root -eq (Join-Path $agRoot 'brain') -and [string]$agProv[0].Cli -eq [string](Get-ChatqExePick 'antigravity').Path) "$($agProv.Chats) $($agProv.Root)"
Check 'antigravity: -Provider a completes to antigravity' (@((TabExpansion2 -inputScript 'chatfind -Provider a' -cursorColumn 20).CompletionMatches | ForEach-Object CompletionText) -contains 'antigravity')
# which indexed rows are read again: one with a folder stays, one with none while the
# db is newer than its chat, and one the db says was killed goes at once
$agRowK = [pscustomobject]@{ Provider = 'antigravity'; Id = $agK; Cwd = $projA; Mtime = [datetime]::UtcNow.Ticks }
$agRowNew = [pscustomobject]@{ Provider = 'antigravity'; Id = $agA; Cwd = ''; Mtime = [datetime]::UtcNow.AddDays(1).Ticks }
Check 'antigravity: an indexed row with a folder is kept, one with none is read again while the db is newer than its chat, a killed chat''s goes' (
    (Test-ChatIndexRowCurrent $agBy[$agB]) -and -not (Test-ChatIndexRowCurrent $agBy[$agA]) -and (Test-ChatIndexRowCurrent $agRowNew) -and
    -not (Test-ChatIndexRowCurrent $agRowK))
$agJob = New-ChatqJob -Row $agBy[$agB] -Prompt 'hello'
Check 'antigravity: a prompt is queued into one - its provider, its chat, no config dir, the default mode' (
    -not $agJob.Error -and $agJob.Job.provider -eq 'antigravity' -and $agJob.Job.sessionId -eq $agB -and -not $agJob.Job.home -and
    $agJob.Job.modeAtQueue -eq 'default') "$($agJob.Code) $($agJob.Error)"
$agInfo = Get-ChatqJobInfo $agBy[$agB]
Check 'antigravity: the job''s folder is the summaries row''s' ((Get-ChatqFolderKey $agInfo.Cwd) -eq (Get-ChatqFolderKey $agBy[$agB].Cwd) -and -not $agInfo.Error) "$($agInfo.Cwd) $($agInfo.Error)"
if ($agJob.Job) { Remove-ChatqJob $agJob.Job | Out-Null }
$agNoCwd = Get-ChatqJobInfo ([pscustomobject]@{ Provider = 'antigravity'; Id = 'ffffffff-0000-4000-8000-000000000000'; Path = $null; Cwd = '' })
Check 'antigravity: a chat whose folder no row names is refused as such' ($agNoCwd.Error -eq "can't tell which folder this Antigravity chat ran in") $agNoCwd.Error
$agModes = @('', 'default', 'plan', 'acceptEdits') | ForEach-Object { Get-ChatqModeRefusal 'antigravity' $_ }
Check 'antigravity: its modes are the default, plan and acceptEdits' (-not ($agModes | Where-Object { $_ })) ($agModes -join '|')
Check 'antigravity: bypassPermissions, a Codex sandbox and a mode agy has no word for are refused' (
    (Get-ChatqModeRefusal 'antigravity' 'bypassPermissions') -like '*not bypassPermissions' -and (Get-ChatqModeRefusal 'antigravity' 'read-only') -like '*Codex sandbox*' -and
    (Get-ChatqModeRefusal 'antigravity' 'auto') -and -not (Get-ChatqModeRefusal 'claude' 'bypassPermissions'))
$agBad = New-ChatqJob -Row $agBy[$agB] -Prompt 'hello' -Mode bypassPermissions
Check 'antigravity: a job in bypassPermissions is refused, nothing queued' ($agBad.Code -eq 'mode' -and -not $agBad.Job) "$($agBad.Code) $($agBad.Error)"
$agOtherRow = [pscustomobject]@{ Provider = 'copilot'; Id = 'x'; Title = 'x'; Group = 'x'; Path = 'x' }
Check 'antigravity: another provider still cannot take a prompt, and the words name all three' (
    (New-ChatqJob -Row $agOtherRow -Prompt 'hello').Error -like 'only a Claude, Codex, Antigravity or Copilot CLI chat can take a prompt*')
$agNew = ((chatq -New $projA 'x' -Prompt 'hello' -Provider antigravity -Worktree *>&1 | Out-String) -replace '\r?\n', '')
Check 'antigravity: a new chat in a worktree is refused, nothing queued (a worktree is a Claude chat''s)' ($agNew -like '*-Worktree is for a Claude chat - nothing queued*') $agNew
Check 'antigravity: a deferred job waits for another session, in words' (
    (Format-ChatqDeferWhy ([pscustomobject]@{ deferWhy = 'antigravity-held' })) -eq 'open in another Antigravity session - close it there')
# chatrm deletes an Antigravity chat through agy (1.6.8, Remove-ChatAgySession): agy
# conversations clean --yes <id> (the fake answers it, tests/fake-agent.ps1), then the
# brain folder agy leaves. Every case that deletes uses a throwaway chat under the CLI
# home - agA, agB and agC are what the sections after this one still read - and the
# fake records each run in a fresh FAKE_RECORD folder: no argv.txt there means agy
# was never run. The console wraps a long line at the host's width: read it as one.
$agRec = Join-Path $sb 'agy-clean-rec'
$agMade = [System.Collections.Generic.List[object]]::new()
$agSeconds = $script:ChatAgyCleanSeconds
$agLast = Get-Content -LiteralPath (Join-Path $agRoot 'cache\last_conversations.json') -Raw
function New-AgThrow([string]$Tag, [switch]$NoDb) {
    $id = [guid]::NewGuid().ToString()
    $path = New-FakeAgy $id @((Get-AgUser 0 "agy throwaway $Tag" 0)) 4
    $o = [pscustomobject]@{
        Id = $id; Path = $path; Brain = (Join-Path $agRoot "brain\$id"); Db = (Join-Path $agRoot "conversations\$id.db")
        Lock = (Join-Path $agRoot "presence\$id.lock"); Title = "agy throwaway $Tag"
    }
    $null = New-Item -ItemType Directory -Path (Join-Path $agRoot 'presence') -Force
    if (-not $NoDb) { [System.IO.File]::WriteAllText($o.Db, 'not a transcript', $utf8) }
    [System.IO.File]::WriteAllText($o.Lock, '', $utf8)
    $agMade.Add($o)
    return $o
}
function Set-AgRec([string]$Name) { $env:FAKE_RECORD = Join-Path $agRec $Name; return $env:FAKE_RECORD }
function Get-AgTake([string]$Target) { ((chatrm $Target -NoWait *>&1 | Out-String) -replace '\r?\n', '') }
function New-AgHit([string]$Path, [string]$Id) {
    $file = if (Test-Path -LiteralPath $Path) { Get-Item -LiteralPath $Path } else { [pscustomobject]@{ FullName = $Path } }
    [pscustomobject]@{ Provider = 'antigravity'; File = $file; Record = [pscustomobject]@{ Id = $Id; Title = 'strict probe' } }
}
$homeL = $null
$idE = ''
try {
    # a queued job keeps the chat before anything of agy is asked (Test-ChatJobsHold)
    $r = Set-AgRec 'jobs'
    $agHold = New-ChatqJob -Row $agBy[$agB] -Prompt 'hold it'
    $agOut = Get-AgTake $agB
    Check 'antigravity: a chat a queued prompt holds is kept, and agy is never run' (
        $agHold.Job -and $agOut -like '*KEPT*Agy beta title*' -and $agOut -like "*#$($agHold.Job.seq) queued for it*" -and -not (Test-Path -LiteralPath (Join-Path $r 'argv.txt')) -and
        (Test-Path -LiteralPath $agPathB) -and @(Get-ChatIndex | Where-Object { $_.Id -eq $agB }).Count -eq 1) $agOut
    if ($agHold.Job) { Remove-ChatqJob $agHold.Job | Out-Null }

    $r = Set-AgRec 'archive'
    $agOut = ((chatarchive $agC -NoWait *>&1 | Out-String) -replace '\r?\n', '')
    Check 'antigravity: chatarchive keeps the files and says chatrm deletes it' (
        (Test-Path -LiteralPath $agPathC) -and $agOut -like '*KEPT*' -and $agOut -like '*Antigravity chats are not archived - chatrm deletes one, through agy*' -and
        -not (Test-Path -LiteralPath (Join-Path $script:ChatArchiveDir 'antigravity')) -and -not (Test-Path -LiteralPath (Join-Path $r 'argv.txt'))) $agOut

    # the whole delete: agy's clean, the brain folder, the row and a tombstone
    $t3 = New-AgThrow 'T3'
    $null = Sync-ChatIndex -Provider antigravity
    $inBefore = @(Get-ChatIndex | Where-Object { $_.Id -eq $t3.Id }).Count
    $r = Set-AgRec 't3'
    $agOut = Get-AgTake $t3.Id
    $tomb = if (Test-Path -LiteralPath $script:ChatTombPath) { [System.IO.File]::ReadAllText($script:ChatTombPath, $utf8) } else { '' }
    Check 'antigravity: chatrm runs agy conversations clean --yes <id>, takes the brain folder, drops the row and says deleted' (
        $inBefore -eq 1 -and (Read-TestFile (Join-Path $r 'argv.txt')) -eq "conversations`nclean`n--yes`n$($t3.Id)" -and
        $agOut -like '*deleted*agy throwaway T3*' -and $agOut -notlike '*KEPT*' -and
        -not (Test-Path -LiteralPath $t3.Brain) -and -not (Test-Path -LiteralPath $t3.Db) -and -not (Test-Path -LiteralPath $t3.Lock) -and
        -not @(Get-ChatIndex | Where-Object { $_.Id -eq $t3.Id }).Count -and $tomb.Contains($t3.Path)) $agOut
    # an agy chat is in no VS Code list, so a delete of it alone advises no reload
    Check 'antigravity: a delete of only an agy chat prints no VS Code reload advice' (
        $agOut -like '*deleted*agy throwaway T3*' -and $agOut -notlike '*reload*' -and $agOut -notlike '*session list is cached*') $agOut
    Check 'antigravity: the other chats, conversations\agA.db and last_conversations.json are as planted' (
        (Test-Path -LiteralPath $agPathA) -and (Test-Path -LiteralPath $agPathB) -and (Test-Path -LiteralPath $agPathC) -and (Test-Path -LiteralPath $agPathK) -and
        (Test-Path -LiteralPath (Join-Path $agRoot "conversations\$agA.db")) -and (Get-Content -LiteralPath (Join-Path $agRoot 'cache\last_conversations.json') -Raw) -eq $agLast)

    # agy has the chat open: its presence lock is held without sharing
    $t4 = New-AgThrow 'T4'
    $r = Set-AgRec 't4'
    $fs = [System.IO.File]::Open($t4.Lock, 'OpenOrCreate', 'ReadWrite', 'None')
    try { $agOut = Get-AgTake $t4.Id } finally { $fs.Dispose() }
    Check 'antigravity: a chat agy holds open is kept, agy is not run and nothing goes' (
        $agOut -like '*KEPT*agy throwaway T4*' -and $agOut -like '*open in agy - close it there first*' -and -not (Test-Path -LiteralPath (Join-Path $r 'argv.txt')) -and
        (Test-Path -LiteralPath $t4.Brain) -and (Test-Path -LiteralPath $t4.Db)) $agOut

    # a lock path that is a folder: the look cannot tell, and the chat stays
    $t5 = New-AgThrow 'T5'
    $r = Set-AgRec 't5'
    Remove-Item -LiteralPath $t5.Lock -Force
    $null = New-Item -ItemType Directory -Path $t5.Lock
    $agOut = Get-AgTake $t5.Id
    Check 'antigravity: a presence lock chatq cannot look at keeps the chat, in fixed words, and agy is not run' (
        $agOut -like '*KEPT*agy throwaway T5*' -and $agOut -like '*could not tell whether agy has it open - nothing deleted*' -and -not (Test-Path -LiteralPath (Join-Path $r 'argv.txt')) -and
        (Test-Path -LiteralPath $t5.Brain) -and (Test-Path -LiteralPath $t5.Db)) $agOut
    Remove-Item -LiteralPath $t5.Lock -Force

    # cleaned in agy already: "not found" is a chat that is gone there, so only the folder is left
    $t6 = New-AgThrow 'T6' -NoDb
    $r = Set-AgRec 't6'
    $agOut = ((chatrm $t6.Title -Force -AllProjects -NoWait *>&1 | Out-String) -replace '\r?\n', '')
    Check 'antigravity: a chat agy no longer has ("not found") goes on to its folder, found by title too' (
        (Test-Path -LiteralPath (Join-Path $r 'argv.txt')) -and $agOut -like '*deleted*agy throwaway T6*' -and $agOut -notlike '*KEPT*' -and -not (Test-Path -LiteralPath $t6.Brain)) $agOut

    # agy says it cleaned but the .db is still there
    $t7 = New-AgThrow 'T7'
    $r = Set-AgRec 't7'
    $env:FAKE_AGY_CLEAN_KEEP = '1'
    try { $agOut = Get-AgTake $t7.Id } finally { Remove-Item env:FAKE_AGY_CLEAN_KEEP -EA SilentlyContinue }
    Check 'antigravity: a clean that left the .db is not believed, the chat is kept' (
        $agOut -like '*KEPT*agy throwaway T7*' -and $agOut -like '*agy still keeps it - nothing deleted*' -and (Test-Path -LiteralPath $t7.Brain) -and (Test-Path -LiteralPath $t7.Db)) $agOut

    # a failure says its exit code and never agy's words
    $t8 = New-AgThrow 'T8'
    $r = Set-AgRec 't8'
    $mark = 'someone@agy-marker.example C:\Users\agy-marker-name\secret'
    $env:FAKE_AGY_CLEAN_EXIT = '2'
    $env:FAKE_AGY_CLEAN_ERR = "error: $mark"
    try { $agOut = Get-AgTake $t8.Id } finally { Remove-Item env:FAKE_AGY_CLEAN_EXIT, env:FAKE_AGY_CLEAN_ERR -EA SilentlyContinue }
    $leak = @(Get-ChildItem -LiteralPath (Join-Path $script:ChatRoot 'data') -Recurse -File -EA SilentlyContinue | Select-String -Pattern 'agy-marker' -SimpleMatch -List -EA SilentlyContinue)
    Check 'antigravity: a failed clean keeps the chat and says agy''s exit code only - its text is nowhere' (
        $agOut -like '*KEPT*agy throwaway T8*' -and $agOut -like '*agy exited 2 - nothing deleted*' -and $agOut -notlike '*agy-marker*' -and -not $leak.Count -and
        (Test-Path -LiteralPath $t8.Brain) -and (Test-Path -LiteralPath $t8.Db)) "$agOut / $($leak.Path -join ',')"

    # a hung agy is stopped with everything it started
    $t9 = New-AgThrow 'T9'
    $r = Set-AgRec 't9'
    $env:FAKE_AGY_CLEAN_HANG = '120'
    $script:ChatAgyCleanSeconds = 2
    $sw = [Diagnostics.Stopwatch]::StartNew()
    try { $agOut = Get-AgTake $t9.Id } finally { Remove-Item env:FAKE_AGY_CLEAN_HANG -EA SilentlyContinue; $script:ChatAgyCleanSeconds = $agSeconds }
    $took = $sw.Elapsed.TotalSeconds
    $fakePid = try { [int](Read-TestFile (Join-Path $r 'pid.txt')) } catch { 0 }
    $until = (Get-Date).AddSeconds(8)
    while ($fakePid -and (Get-Process -Id $fakePid -EA SilentlyContinue) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 200 }
    Check 'antigravity: an agy that gives no answer in time is killed and the chat kept' (
        $fakePid -gt 0 -and -not (Get-Process -Id $fakePid -EA SilentlyContinue) -and $took -lt 30 -and
        $agOut -like '*KEPT*agy throwaway T9*' -and $agOut -like '*agy gave no answer in 2 s - nothing deleted*' -and (Test-Path -LiteralPath $t9.Brain) -and (Test-Path -LiteralPath $t9.Db)) "$agOut / pid $fakePid / $took s"

    # the folder will not go (a process holds the transcript): LOCKED once agy is done, and
    # run again the chat is "not found" in agy and only the folder is left
    $t10 = New-AgThrow 'T10'
    $null = Sync-ChatIndex -Provider antigravity
    $r = Set-AgRec 't10a'
    $hold = [System.IO.File]::Open($t10.Path, 'Open', 'Read', 'Read')
    try { $agOut = Get-AgTake $t10.Id } finally { $hold.Dispose() }
    Check 'antigravity: a folder a process holds is LOCKED, after agy cleaned its .db, and the row stays' (
        $agOut -like '*LOCKED*agy throwaway T10*' -and $agOut -like '*still on disk - another process has it open*' -and $agOut -notlike '*deleted*' -and
        -not (Test-Path -LiteralPath $t10.Db) -and (Test-Path -LiteralPath $t10.Path) -and @(Get-ChatIndex | Where-Object { $_.Id -eq $t10.Id }).Count -eq 1) $agOut
    $r = Set-AgRec 't10b'
    $agOut = Get-AgTake $t10.Id
    Check 'antigravity: once the hold is gone, chatrm again goes through "not found" to deleted' (
        $agOut -like '*deleted*agy throwaway T10*' -and (Test-Path -LiteralPath (Join-Path $r 'argv.txt')) -and -not (Test-Path -LiteralPath $t10.Brain) -and
        -not @(Get-ChatIndex | Where-Object { $_.Id -eq $t10.Id }).Count) $agOut

    # a read-only file in the folder is no process holding it: .NET Framework's
    # Directory.Delete throws on one, so the flag is cleared first
    $t12 = New-AgThrow 'T12'
    $null = Sync-ChatIndex -Provider antigravity
    $r = Set-AgRec 't12'
    $roFile = Join-Path $t12.Brain '.system_generated\ro.txt'
    [System.IO.File]::WriteAllText($roFile, 'read-only', $utf8)
    [System.IO.File]::SetAttributes($roFile, [System.IO.FileAttributes]::ReadOnly)
    $agOut = Get-AgTake $t12.Id
    Check 'antigravity: a read-only file in the brain folder is deleted, not reported as a process holding it' (
        $agOut -like '*deleted*agy throwaway T12*' -and $agOut -notlike '*LOCKED*' -and $agOut -notlike '*another process*' -and
        -not (Test-Path -LiteralPath $t12.Brain) -and -not @(Get-ChatIndex | Where-Object { $_.Id -eq $t12.Id }).Count) $agOut

    # strictness: the folder is deleted recursively, so only exactly agy's layout is taken
    $t11 =New-AgThrow 'T11'
    $r = Set-AgRec 't11'
    $idA = [guid]::NewGuid().ToString()
    $rootA = Join-Path $sb 'agy-strict-a'
    $pathA = New-FakeAgy $idA @((Get-AgUser 0 'agy strict a' 0)) 4 -Root $rootA
    $idE = [guid]::NewGuid().ToString()
    $rootE = Join-Path $sb 'agy-strict-target'
    $pathE = New-FakeAgy $idE @((Get-AgUser 0 'agy strict e' 0)) 4 -Root $rootE
    $homeL = Join-Path $sb 'agy-strict-link'
    $null = New-Item -ItemType Directory -Path (Join-Path $homeL 'brain'), (Join-Path $homeL 'conversations') -Force
    $null = New-Item -ItemType Junction -Path (Join-Path $homeL "brain\$idE") -Target (Join-Path $rootE "brain\$idE")
    $pathL = Join-Path $homeL "brain\$idE\.system_generated\logs\transcript.jsonl"
    $shallow = Join-Path $t11.Brain '.system_generated\transcript.jsonl'
    [System.IO.File]::WriteAllText($shallow, "{}`n", $utf8)
    $strict = [ordered]@{
        'a home with no conversations folder'    = New-AgHit $pathA $idA
        'an id that is not the folder'          = New-AgHit $t11.Path ([guid]::NewGuid().ToString())
        'no id at all'                          = New-AgHit $t11.Path ''
        'an id that is no GUID'                 = New-AgHit $t11.Path '*'
        'a path too short for the layout'       = New-AgHit 'C:\transcript.jsonl' $t11.Id
        'a transcript that is not in logs'      = New-AgHit $shallow $t11.Id
        'a brain folder that is a link'         = New-AgHit $pathL $idE
    }
    foreach ($k in $strict.Keys) {
        $agOut = ((Remove-ChatSession $strict[$k] *>&1 | Out-String) -replace '\r?\n', '')
        Check "antigravity: $k is kept, agy is not run" ($agOut -like '*KEPT*strict probe*' -and $agOut -like '*not in a folder agy keeps its chats in - nothing deleted*' -and $agOut -notlike '*deleted  *') $agOut
    }
    Check 'antigravity: and not one of them touched a file, or ran agy' (
        (Test-Path -LiteralPath $pathA) -and (Test-Path -LiteralPath $pathE) -and (Test-Path -LiteralPath $pathL) -and (Test-Path -LiteralPath $t11.Path) -and (Test-Path -LiteralPath $t11.Db) -and
        -not (Test-Path -LiteralPath (Join-Path $r 'argv.txt')))
}
finally {
    foreach ($n in 'FAKE_RECORD', 'FAKE_AGY_CLEAN_HANG', 'FAKE_AGY_CLEAN_EXIT', 'FAKE_AGY_CLEAN_ERR', 'FAKE_AGY_CLEAN_KEEP') { Remove-Item "env:$n" -EA SilentlyContinue }
    $script:ChatAgyCleanSeconds = $agSeconds
    if ($homeL -and (Test-Path -LiteralPath (Join-Path $homeL "brain\$idE"))) { [System.IO.Directory]::Delete((Join-Path $homeL "brain\$idE")) }
    foreach ($m in $agMade) {
        Remove-ChatTombstone $m.Path
        foreach ($f in $m.Brain, $m.Db, $m.Lock) { if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath $f -Recurse -Force -EA SilentlyContinue } }
    }
    $presence = Join-Path $agRoot 'presence'
    if ((Test-Path -LiteralPath $presence) -and -not @(Get-ChildItem -LiteralPath $presence -Force).Count) { Remove-Item -LiteralPath $presence -Force }
    $null = Sync-ChatIndex -Provider antigravity
}
Check 'antigravity: the throwaway chats are gone from the index and the sandbox as it was' (
    @(Get-ChatIndex | Where-Object { $_.Provider -eq 'antigravity' }).Count -eq 4 -and @(Get-ChildItem -LiteralPath (Join-Path $agRoot 'brain') -Directory).Count -eq 5 -and
    @(Get-ChildItem -LiteralPath (Join-Path $agRoot 'conversations') -File).Count -eq 1) "$(@(Get-ChildItem -LiteralPath (Join-Path $agRoot 'brain') -Directory).Count)"
Check 'antigravity: the transcripts, the .db and the db are all as planted' (
    (Test-Path -LiteralPath $agPathA) -and (Test-Path -LiteralPath $agPathK) -and (Test-Path -LiteralPath (Join-Path $agRoot "conversations\$agA.db")) -and
    (Test-Path -LiteralPath (Join-Path $agRoot 'conversation_summaries.db')))
$hr =@($rows | Where-Object { $_.Id -eq $cx2Id })
Check 'a Hangul Codex thread name is read as UTF-8' ($hr.Count -eq 1 -and $hr[0].Title -eq $tHan) "$($hr.Title)"
$qr = @($rows | Where-Object { $_.Id -eq $idQuote })
Check 'an escaped Claude title comes back unescaped' ($qr.Count -eq 1 -and $qr[0].Title -eq 'Say "hi" to it') "$($qr.Title)"
$f = @(chatfind 'Doomed chat one')
Check 'chatfind by title' ($f.Count -eq 1 -and $f[0].Id -eq $idDoom1) $f.Count
$f = @(chatfind 'unique prompt phrase zebra')
Check 'chatfind by prompt text' ($f.Count -eq 1 -and $f[0].Id -eq $idDoom1) $f.Count
Check 'text past the previews is left to -Deep' (@(chatfind 'needle-deep-xyz').Count -eq 0 -and @(chatfind 'needle-deep-xyz' -Deep).Count -eq 1)
# a reader holds the index a moment, without delete sharing, as a console's
# read does: the swap waits it out rather than keeping the old index. Held
# until the save has written its .tmp and closed it - an open that shares no
# writing fails till then, however long the rows take - and 200 ms past: the
# first swap, moments after the close, meets the hold, and the fifth, 400 ms
# after the first, finds it gone. .NET calls only, no command to look up
Remove-Item -LiteralPath "$($script:ChatIndexPath).tmp" -Force -EA SilentlyContinue
$held = [System.Threading.ManualResetEventSlim]::new($false)
$ps = [powershell]::Create().AddScript({
        param($Path, $Held)
        $fs = [System.IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite')
        $Held.Set()
        for ($i = 0; $i -lt 250; $i++) {
            try { [System.IO.File]::Open("$Path.tmp", 'Open', 'Read', 'Read').Dispose(); break } catch { [System.Threading.Thread]::Sleep(20) }
        }
        [System.Threading.Thread]::Sleep(200)
        $fs.Dispose()
    }).AddArgument($script:ChatIndexPath).AddArgument($held)
$hIdx = $ps.BeginInvoke()
$null = $held.Wait(5000)
$before = @(Get-ChatIndex)
$extra = [pscustomobject]@{ Provider = 'claude'; Path = 'X:\held.jsonl'; Size = 1; Mtime = 1; Id = 'held-row'; Title = 'held'; Titled = 'ai'; Group = 'x'; Hidden = $false; When = (Get-Date).ToString('o'); First = @(); Last = @() }
$warn = Save-ChatIndex @($before + $extra) 3>&1 | Out-String -Width 400
$ps.EndInvoke($hIdx); $ps.Dispose()
Check 'the index is saved even while a reader holds it a moment' (@(Get-ChatIndex | Where-Object { $_.Id -eq 'held-row' }).Count -eq 1 -and -not $warn.Trim()) $warn
Save-ChatIndex $before
$fh = [System.IO.File]::Open($script:ChatIndexPath, 'Open', 'Read', 'ReadWrite')
try { $warn = Save-ChatIndex @($before + $extra) 3>&1 | Out-String -Width 400 } finally { $fh.Dispose() }
Check 'a hold that outlasts the tries says so, never silently' ($warn -like '*chat index was not saved*' -and -not @(Get-ChatIndex | Where-Object { $_.Id -eq 'held-row' })) $warn

chatrm 'Doomed chat one' -Force -NoWait *> $null
Check 'chatrm -Force removes the transcript and its leftovers' (-not (Test-Path -LiteralPath $pDoom1) -and -not (Test-Path -LiteralPath $side) -and
    -not (Test-Path -LiteralPath (Join-Path $claudeHome "file-history\$idDoom1")) -and -not (Test-Path -LiteralPath (Join-Path $claudeHome "session-env\$idDoom1")))
$tomb = if (Test-Path -LiteralPath $script:ChatTombPath) { [System.IO.File]::ReadAllText($script:ChatTombPath, $utf8) } else { '' }
Check 'a tombstone is written and the row leaves the index' ($tomb -like "*$idDoom1*" -and -not @(Get-ChatIndex | Where-Object { $_.Id -eq $idDoom1 }))
$gone = @('Debug', 'Tasks', 'Sec', 'SecLock', 'Tele', 'Todo', 'Plan', 'PlanAgent' | Where-Object { Test-Path -LiteralPath $left[$_] })
Check 'and every other leftover: debug, tasks, security, telemetry, todos, plans' (-not $gone) ($gone -join ',')
Check 'a background job folder goes by the id inside it' (-not (Test-Path -LiteralPath (Split-Path $left.Job -Parent)))

$j = New-TestJob 'Doomed chat two' 'keep me'
chatrm 'Doomed chat two' -Force -NoWait *> $null
Check 'a chat with a prompt queued for it is kept' ((Test-Path -LiteralPath $pDoom2) -and (Find-ChatqJob $j.id))
chatrm 'Doomed chat two' -Force -DropJobs -NoWait *> $null
Check '-DropJobs drops the prompt, then deletes' (-not (Test-Path -LiteralPath $pDoom2) -and -not (Find-ChatqJob $j.id))
Check 'a plan file another chat in the project shares is kept' (Test-Path -LiteralPath $left.Shared)
# the other chats are read at their two ends only (Get-ClaudeLeftovers): one
# past Read-ChatChunk's halves, its slug only in its last record, still holds
# the plan; with no plan file, nothing of the folder is read
$idBigA = 'b16b16b1-0000-4000-8000-0000000000a1'
$idBigB = 'b16b16b1-0000-4000-8000-0000000000b2'
$pBigA = New-FakeChat $projA $idBigA 'Big slug one' 1 @('one')
$pBigB = New-FakeChat $projA $idBigB 'Big slug two' 1 @('two')
Add-Slug $pBigA 'big-slug'
[System.IO.File]::AppendAllText($pBigB, ('{"type":"system","subtype":"pad","text":"' + ('x' * 1500000) + '"}' + "`n"), $utf8)
Add-Slug $pBigB 'big-slug'
$bigPlan = Join-Path $claudeHome 'plans\big-slug.md'
[System.IO.File]::WriteAllText($bigPlan, 'plan', $utf8)
$bigLeft = @(Get-ClaudeLeftovers (Get-Item -LiteralPath $pBigA))
Check 'a plan shared at the far end of a big chat stays with it' ($bigLeft -notcontains $bigPlan) ($bigLeft -join ',')
Remove-Item -LiteralPath $bigPlan, $pBigA, $pBigB -Force -EA SilentlyContinue

# held open without delete sharing, as a live window holds it: nothing goes
$fh = [System.IO.File]::Open($pLock, 'Open', 'Read', 'Read')
try { chatrm 'Locked open chat' -Force -NoWait *> $null } finally { $fh.Dispose() }
Check 'a locked transcript keeps its leftovers' ((Test-Path -LiteralPath $pLock) -and (Test-Path -LiteralPath $lockHist))

# into the Recycle Bin, by the overlay's exe: a stand-in, so nothing is put in
# the real one. The transcript is asked for first and alone, then what it
# leaves; 1 is a file still held, any other failure deletes as without an exe
$rbWas = @{ Exe = ${function:Get-ChatRecycleExe}; Run = ${function:Invoke-ChatqProcess} }
$script:RbAsked = @()
$script:RbCode = 0
try {
    Set-Item function:Get-ChatRecycleExe { 'C:\x\chatq-overlay.exe' }
    Set-Item function:Invoke-ChatqProcess {
        param([string]$Exe, [string[]]$ArgList, [int]$TimeoutSec, [scriptblock]$OnLine)
        # chatrm asks claude for its agents by this function too: no part of this
        if ($ArgList[0] -ne '--recycle') { return [pscustomobject]@{ ExitCode = 1; Stopped = $null } }
        $script:RbAsked += , $ArgList
        if ($script:RbCode -eq 0) { $ArgList | Select-Object -Skip 1 | ForEach-Object { Remove-Item -LiteralPath $_ -Recurse -Force } }
        [pscustomobject]@{ ExitCode = $script:RbCode; Stopped = $null }
    }
    $rbBad = @()
    foreach ($c in @(0, $false, 2), @(1, $true, 1), @(101, $false, 1)) {
        $script:RbCode = $c[0]
        $script:RbAsked = @()
        $rbId = [guid]::NewGuid().ToString()
        $rbPath = New-FakeChat $projA $rbId "Recycle probe $($c[0])" 1 @('bin me')
        $rbHist = Join-Path $claudeHome "file-history\$rbId"
        $null = New-Item -ItemType Directory -Path $rbHist -Force
        $rbOut = (chatrm $rbId -Force -NoWait *>&1 | Out-String)
        $rbFirst = @($script:RbAsked[0])
        if ((Test-Path -LiteralPath $rbPath) -ne $c[1] -or (Test-Path -LiteralPath $rbHist) -ne $c[1] -or ($rbOut -like '*LOCKED*') -ne $c[1] -or
            $script:RbAsked.Count -ne $c[2] -or $rbFirst.Count -ne 2 -or $rbFirst[0] -ne '--recycle' -or $rbFirst[1] -ne $rbPath -or
            ($c[2] -eq 2 -and @($script:RbAsked[1]) -notcontains $rbHist)) {
            $rbBad += "exit $($c[0]): asked $(@($script:RbAsked | ForEach-Object { $_ -join ' ' }) -join ' | ') / $rbOut"
        }
        Remove-Item -LiteralPath $rbPath, $rbHist -Recurse -Force -EA SilentlyContinue
    }
    Check 'chatrm asks the exe for the Recycle Bin, transcript first, then the leftovers; 1 is LOCKED and keeps all, an exe that fails deletes as before' (-not $rbBad) ($rbBad -join ' || ')
}
finally {
    Set-Item function:Get-ChatRecycleExe $rbWas.Exe
    Set-Item function:Invoke-ChatqProcess $rbWas.Run
}

# the overlay's delete chip: one chat by its id, kept while it works or a
# terminal has it, and said in one sentence either way
$idRm = 'e1e1e1e1-0000-4000-8000-0000000000e1'
$pRm = New-FakeChat $projA $idRm 'Chip delete chat' 1 @('bye now')
$rmLive = { param($st, $ep) @([pscustomobject]@{ SessionId = $idRm; Status = $st; Entrypoint = $ep; Kind = 'interactive' }) }
$rmBusy = Remove-ChatSessionById $idRm $projA 'Chip delete chat' $claudeHome (& $rmLive 'busy' 'claude-vscode')
$rmTerm = Remove-ChatSessionById $idRm $projA 'Chip delete chat' $claudeHome (& $rmLive 'idle' 'cli')
# a queued run: claude -p, which 2.1.283 registers interactive, idle or busy
$rmRun = Remove-ChatSessionById $idRm $projA 'Chip delete chat' $claudeHome (& $rmLive 'idle' 'sdk-cli')
$rmRunB = Remove-ChatSessionById $idRm $projA 'Chip delete chat' $claudeHome (& $rmLive 'busy' 'sdk-ts')
Check 'the delete chip on a chat a queued prompt is running in: kept, in those words - not a terminal''s' (
    -not $rmRun.Done -and $rmRun.Say -eq '"Chip delete chat" has a queued prompt running in it - delete it once that ends.' -and
    -not $rmRunB.Done -and $rmRunB.Say -eq $rmRun.Say) "$($rmRun.Say) | $($rmRunB.Say)"
$rmKept = Test-Path -LiteralPath $pRm
$rmOk = Remove-ChatSessionById $idRm $projA 'Chip delete chat' $claudeHome (& $rmLive 'idle' 'claude-vscode')
$rmTwice = Remove-ChatSessionById $idRm $projA 'Chip delete chat' $claudeHome @()
Check 'the delete chip: kept while working or in a terminal; else deleted, row and all; then not on disk' (
    -not $rmBusy.Done -and $rmBusy.Say -eq '"Chip delete chat" is working - delete it once it finishes.' -and
    -not $rmTerm.Done -and $rmTerm.Say -like '*open in a terminal*' -and $rmKept -and
    $rmOk.Done -and $rmOk.Say -eq 'Deleted "Chip delete chat".' -and -not (Test-Path -LiteralPath $pRm) -and -not @(Get-ChatIndex | Where-Object { $_.Id -eq $idRm }) -and
    -not $rmTwice.Done -and $rmTwice.Say -like '*not on disk*') "$($rmBusy.Say) | $($rmTerm.Say) | $($rmOk.Say) | $($rmTwice.Say)"

# A delete asks the windows that had a Claude chat as a tab to close it
# (Get-ChatCloseTabs): closeTabs on the reload request, one entry a window
# whose open-tabs file lists the chat, read before it goes - every window's
# file, not one a chat; a gone window's passed by, and its file removed.
# The request is still a plain delete's, no sessionId or hostPids. VS Code
# is made to look up, as reload-safety does; a hidden ping is a second
# window, alive for as long as this takes.
$ctDir = $script:ChatOverlayOpenTabsDir
$null = New-Item -ItemType Directory -Path $ctDir -Force
$ctStart = [DateTimeOffset]::new((Get-Process -Id $PID).StartTime).ToUnixTimeMilliseconds()
function Write-CtFile([int]$HostPid, [object[]]$Tabs, $Started = $null, $Labels = $null) {
    $o = [ordered]@{ v = 1; pid = $HostPid; started = $Started; window = "win$HostPid"; tabs = @($Tabs) }
    if ($null -ne $Labels) { $o.labels = @($Labels) }
    [System.IO.File]::WriteAllText((Join-Path $ctDir "$HostPid.json"), ($o | ConvertTo-Json -Compress -Depth 5), $utf8)
}
$ctTab = { param($sid, $label) [ordered]@{ sessionId = $sid; cwd = $projA; label = $label } }
$idT1 = 'f1f1f1f1-0000-4000-8000-0000000000f1'
$idT2 = 'f1f1f1f1-0000-4000-8000-0000000000f2'
$idT3 = 'f1f1f1f1-0000-4000-8000-0000000000f3'
$idT4 = 'f1f1f1f1-0000-4000-8000-0000000000f4'
$pT1 = New-FakeChat $projA $idT1 'Tab close one' 1 @('one')
$pT2 = New-FakeChat $projA $idT2 'Tab close two' 1 @('two')
$pT3 = New-FakeChat $projA $idT3 'Tab close none' 1 @('three')
$pT4 = New-FakeChat $projA $idT4 'Tab close chip' 1 @('four')
$ctPids = @(Get-Process | ForEach-Object Id)
$ctGone = 4000
while ($ctPids -contains $ctGone) { $ctGone += 4 }
$ctPing = Start-Process (Join-Path $env:SystemRoot 'System32\PING.EXE') -ArgumentList '-n', '300', '127.0.0.1' -WindowStyle Hidden -PassThru
function Get-Process {
    [CmdletBinding()] param([string[]]$Name, [int[]]$Id)
    if ($Name) { return [pscustomobject]@{ Name = 'Code' } }
    Microsoft.PowerShell.Management\Get-Process @PSBoundParameters
}
$ctReloadWas = Read-TestFile $script:ChatReloadPath
try {
    Write-CtFile $PID @((& $ctTab $idT1 'Tab close one'), (& $ctTab $idT2 'Tab close two'), (& $ctTab $cxId 'Codex gitignore thread')) $ctStart
    Write-CtFile $ctPing.Id @((& $ctTab $idT1 'Tab close one, in two'), (& $ctTab $idT4 'Tab close chip'))
    Write-CtFile $ctGone @((& $ctTab $idT1 'Tab close one'))
    Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
    chatrm $idT1 $idT2 -Force -NoWait *> $null
    $ctRq = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
    $ctAll = @($ctRq.closeTabs)
    $ctE = { param($sid, $hp) $ctAll | Where-Object { $_.sessionId -eq $sid -and $_.hostPid -eq $hp } }
    $ct1a = @(& $ctE $idT1 $PID)
    $ct1b = @(& $ctE $idT1 $ctPing.Id)
    $ct2 = @(& $ctE $idT2 $PID)
    $ctHome = { param($e) ([string]$e.home).TrimEnd('\') -eq $claudeHome.TrimEnd('\') }
    Check 'chatrm of two chats: one request, closeTabs an entry for each window that had each as a tab - its label, the title, the window, the folder, the Claude home - a gone window''s passed by and its file removed' (
        -not (Test-Path -LiteralPath $pT1) -and -not (Test-Path -LiteralPath $pT2) -and $ctRq.kind -eq 'deleted' -and $ctAll.Count -eq 3 -and
        $ct1a.Count -eq 1 -and $ct1a[0].label -eq 'Tab close one' -and $ct1a[0].title -eq 'Tab close one' -and $ct1a[0].cwd -eq $projA -and (& $ctHome $ct1a[0]) -and
        $ct1b.Count -eq 1 -and $ct1b[0].label -eq 'Tab close one, in two' -and $ct1b[0].title -eq 'Tab close one' -and
        $ct2.Count -eq 1 -and $ct2[0].label -eq 'Tab close two' -and (& $ctHome $ct2[0]) -and
        -not @($ctAll | Where-Object { $_.hostPid -eq $ctGone }).Count -and -not (Test-Path -LiteralPath (Join-Path $ctDir "$ctGone.json")) -and
        @($ctRq.PSObject.Properties.Name | Where-Object { $_ -in 'sessionId', 'hostPids' }).Count -eq 0) ($ctRq | ConvertTo-Json -Compress -Depth 5)
    Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
    chatrm $idT3 -Force -NoWait *> $null
    $ctRq3 = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
    $ctCx = @(Get-ChatCloseTabs ([pscustomobject]@{ Provider = 'codex'; File = (Get-Item -LiteralPath $cxPath); Record = [pscustomobject]@{ Id = $cxId; Title = 'Codex gitignore thread' } }))
    Check 'a chat no window has as a tab: the request carries no closeTabs; a Codex thread a window lists gets none' (
        -not (Test-Path -LiteralPath $pT3) -and $ctRq3.kind -eq 'deleted' -and -not ($ctRq3.PSObject.Properties.Name -contains 'closeTabs') -and $ctCx.Count -eq 0) ($ctRq3 | ConvertTo-Json -Compress -Depth 5)
    Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
    $ctChip = Remove-ChatSessionById $idT4 $projA 'Tab close chip' $claudeHome @()
    $ctRq4 = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
    # one entry still goes out as a list, which is what the window reads
    $ct4Arr = $ctRq4.closeTabs -is [array]
    $ct4 = @($ctRq4.closeTabs)
    Check 'the delete chip asks the same: the one window that had it, as a list of one, its home the one it was asked under' (
        $ctChip.Done -and -not (Test-Path -LiteralPath $pT4) -and $ctRq4.cwd -eq $projA -and $ct4Arr -and $ct4.Count -eq 1 -and $ct4[0].hostPid -eq $ctPing.Id -and
        $ct4[0].sessionId -eq $idT4 -and $ct4[0].label -eq 'Tab close chip' -and $ct4[0].title -eq 'Tab close chip' -and $ct4[0].home -eq $claudeHome -and
        -not ($ctRq4.PSObject.Properties.Name -contains 'sessionId')) ($ctRq4 | ConvertTo-Json -Compress -Depth 5)
    # chatclean asks too, for a ghost it removed. The picker takes only this
    # ghost and the relist pass is stubbed, so nothing else of the sandbox goes
    $idT5 = 'f1f1f1f1-0000-4000-8000-0000000000f5'
    $pT5 = New-FakeChat $projA $idT5 'Tab close ghost' 1 @()
    Write-CtFile $ctPing.Id @((& $ctTab $idT5 'Tab close ghost'))
    Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
    $ctPick = ${function:Select-ChatItems}
    $ctRelist = ${function:Repair-ChatListedAll}
    ${function:Select-ChatItems} = { param($Items, $Title) @($Items | Where-Object { $_.Record.Id -eq $idT5 }) }
    ${function:Repair-ChatListedAll} = { [pscustomobject]@{ Relisted = @(); Held = @() } }
    try { chatclean -Provider claude *> $null }
    finally { ${function:Select-ChatItems} = $ctPick; ${function:Repair-ChatListedAll} = $ctRelist }
    $ctRq5 = if (Test-Path -LiteralPath $script:ChatReloadPath) { [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json }
    $ct5 = @($ctRq5.closeTabs)
    Check 'chatclean asks the same for a ghost it removed: the window that had it as a tab' (
        -not (Test-Path -LiteralPath $pT5) -and $ctRq5.kind -eq 'deleted' -and $ct5.Count -eq 1 -and $ct5[0].hostPid -eq $ctPing.Id -and
        $ct5[0].sessionId -eq $idT5 -and $ct5[0].label -eq 'Tab close ghost' -and (& $ctHome $ct5[0])) ($ctRq5 | ConvertTo-Json -Compress -Depth 5)

    # A chat no window lists, whose tab label another chat shares (Claude
    # Code cuts a long title to 24 characters and an ellipsis): the windows
    # whose open-tabs file lists the label are asked to close it
    # (Request-ChatTabClose) before the chat goes; the ones that do not
    # say so are named, and the delete goes ahead.
    $ctAckSecWas = $script:ChatCloseAckSeconds
    $ctPollWas = $script:ChatCloseAckPollMs
    $ctSeamWas = $script:ChatCloseRequestSeam
    $script:ChatCloseAckSeconds = 0.3
    $script:ChatCloseAckPollMs = 25
    $script:CtAsked = @()
    $script:CtAnswer = $null
    $script:ChatCloseRequestSeam = {
        param($r)
        $script:CtAsked += $r
        if ($script:CtAnswer) {
            $null = New-Item -ItemType Directory -Path $script:ChatCloseAckDir -Force
            [System.IO.File]::WriteAllText((Join-Path $script:ChatCloseAckDir "$($ctPing.Id).json"), (@{ id = $r.id; answer = $script:CtAnswer; at = (Get-Date).ToString('o') } | ConvertTo-Json -Compress), $utf8)
        }
    }
    try {
        $idT6 = 'f1f1f1f1-0000-4000-8000-0000000000f6'
        $idT7 = 'f1f1f1f1-0000-4000-8000-0000000000f7'
        $idT8 = 'f1f1f1f1-0000-4000-8000-0000000000f8'
        $idT9 = 'f1f1f1f1-0000-4000-8000-0000000000f9'
        $ctForkTitle = 'Fork label demo chat (fork copy) text'
        $ctLabel = Get-ChatClaudeTabLabel $ctForkTitle
        $pT6 = New-FakeChat $projA $idT6 $ctForkTitle 1 @('six')
        $null = New-FakeChat $projA $idT7 $ctForkTitle 1 @('seven')
        $pT8 = New-FakeChat $projA $idT8 $ctForkTitle 1 @('eight')
        $null = New-FakeChat $projA $idT9 'Ghost with a long title for a label' 1 @()
        $ctNames = (Get-ChatClaudeTabLabel 'Tab close one'), (Get-ChatClaudeTabLabel ('a' * 25)), (Get-ChatClaudeTabLabel ('a' * 26)), (Get-ChatClaudeTabLabel '')
        $ctLeftLine = "           its tab in win$($ctPing.Id) may still be open (its label is shared with another chat) - close it there"
        Write-CtFile $ctPing.Id @() $null @($ctLabel)
        Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
        $ctOut1 = (chatrm $idT6 -Force -NoWait 6>&1 | Out-String)
        $ctAsk1 = @($script:CtAsked)
        Check 'chatrm of a chat whose label a window shows: the window is asked, none answers, the yellow line names it; the request and the acks are gone' (
            -not (Test-Path -LiteralPath $pT6) -and $ctAsk1.Count -eq 1 -and $ctOut1 -like "*$ctLeftLine*" -and
            $ctAsk1[0].sessionId -eq $idT6 -and $ctAsk1[0].kind -eq 'deleted' -and $ctAsk1[0].label -ceq $ctLabel -and $ctAsk1[0].title -eq $ctForkTitle -and
            @($ctAsk1[0].hostPids) -contains $ctPing.Id -and $ctAsk1[0].v -eq 1 -and
            -not (Test-Path -LiteralPath $script:ChatCloseRequestPath) -and -not (Test-Path -LiteralPath (Join-Path $script:ChatCloseAckDir "$($ctPing.Id).json"))) "$ctOut1 | $($ctAsk1 | ConvertTo-Json -Compress)"
        $script:CtAsked = @()
        $script:CtAnswer = 'closed'
        $ctOut2 = (chatrm $idT7 -Force -NoWait 6>&1 | Out-String)
        Check 'the window closes the tab: no yellow line, and the ack is tidied away' (
            $script:CtAsked.Count -eq 1 -and $ctOut2 -notlike '*may still be open*' -and -not (Test-Path -LiteralPath (Join-Path $script:ChatCloseAckDir "$($ctPing.Id).json"))) $ctOut2
        # a window that lists the chat is told with the reload request: no ask
        $script:CtAsked = @()
        $script:CtAnswer = $null
        Write-CtFile $ctPing.Id @((& $ctTab $idT8 $ctLabel)) $null @($ctLabel)
        Remove-Item -LiteralPath $script:ChatReloadPath -Force -EA SilentlyContinue
        $null = chatrm $idT8 -Force -NoWait 6>&1
        $ctRq8 = [System.IO.File]::ReadAllText($script:ChatReloadPath, $utf8) | ConvertFrom-Json
        Check 'a window that lists the chat as a tab: closeTabs is enough, the seam is not called' (
            -not (Test-Path -LiteralPath $pT8) -and @($ctRq8.closeTabs).Count -eq 1 -and $script:CtAsked.Count -eq 0)
        # the delete chip: Warn, and the sentence
        $idT10 = 'f1f1f1f1-0000-4000-8000-0000000000fa'
        $null = New-FakeChat $projA $idT10 $ctForkTitle 1 @('ten')
        Write-CtFile $ctPing.Id @() $null @($ctLabel)
        $ctById = Remove-ChatSessionById $idT10 $projA $ctForkTitle $claudeHome @()
        $ctSayWant = 'Deleted "' + (Format-ChatTitle $ctForkTitle 40) + '" - its tab in win' + $ctPing.Id + ' may still be open (its label is shared with another chat). Close it there.'
        Check 'the delete chip: done, Warn, and the exact sentence naming the window' ($ctById.Done -and $ctById.Warn -eq $true -and $ctById.Say -ceq $ctSayWant) "$($ctById.Say)"
        $ctById2 = Remove-ChatSessionById $idRm $projA 'x' $claudeHome @()
        Check 'a delete that is refused says no Warn' (-not $ctById2.Done -and $ctById2.Warn -eq $false)
        # chatclean: a ghost
        $script:CtAsked = @()
        Write-CtFile $ctPing.Id @() $null @((Get-ChatClaudeTabLabel 'Ghost with a long title for a label'))
        ${function:Select-ChatItems} = { param($Items, $Title) @($Items | Where-Object { $_.Record.Id -eq $idT9 }) }
        ${function:Repair-ChatListedAll} = { [pscustomobject]@{ Relisted = @(); Held = @() } }
        try { $ctOut9 = (chatclean -Provider claude 6>&1 | Out-String) }
        finally { ${function:Select-ChatItems} = $ctPick; ${function:Repair-ChatListedAll} = $ctRelist }
        Check 'chatclean of a ghost whose label a window shows: asked, and the yellow line' (
            $script:CtAsked.Count -eq 1 -and $script:CtAsked[0].sessionId -eq $idT9 -and $ctOut9 -like "*$ctLeftLine*") $ctOut9
        # a Codex hit, a chat with no title, a label only another case holds: none asked
        $script:CtAsked = @()
        $ctCxHit = [pscustomobject]@{ Provider = 'codex'; File = (Get-Item -LiteralPath $cxPath); Record = [pscustomobject]@{ Id = $cxId; Title = 'Codex gitignore thread that is long' } }
        $ctNoTitle = [pscustomobject]@{ Provider = 'claude'; File = (Get-Item -LiteralPath $cxPath); Record = [pscustomobject]@{ Id = $idT9; Title = '' } }
        Check 'a Codex hit, or a chat with no title: nothing is asked' (
            @(Request-ChatTabClose $ctCxHit).Count -eq 0 -and @(Request-ChatTabClose $ctNoTitle).Count -eq 0 -and $script:CtAsked.Count -eq 0)
        Check 'the label of a title: Claude Code, as is, or 24 and an ellipsis over 25' (
            $ctNames[0] -ceq 'Tab close one' -and $ctNames[1] -ceq ('a' * 25) -and $ctNames[2] -ceq (('a' * 24) + [string][char]0x2026) -and $ctNames[3] -ceq 'Claude Code')
    }
    finally {
        $script:ChatCloseAckSeconds = $ctAckSecWas
        $script:ChatCloseAckPollMs = $ctPollWas
        $script:ChatCloseRequestSeam = $ctSeamWas
    }
}
finally {
    Remove-Item function:Get-Process
    try { $ctPing.Kill() } catch {}
    foreach ($p in $PID, $ctPing.Id, $ctGone) { Remove-Item -LiteralPath (Join-Path $ctDir "$p.json") -Force -EA SilentlyContinue }
    Restore-TestFile $script:ChatReloadPath $ctReloadWas
}

$r = Resolve-ChatqTarget 'Copilot chat about tests'
Check 'a Copilot chat is named, then refused' ($r.Error -like '*Copilot*') $r.Error
$r = Resolve-ChatqTarget 'zzqx nothing like it'
Check 'a guess is never a Copilot chat' ($r.Row -and $r.Row.Provider -ne 'copilot') "$($r.Row.Provider)"

function Complete([string]$Cmd, [string]$Param, [string]$Word, [hashtable]$Bound = @{}) {
    @(& $script:ChatTitleCompleter $Cmd $Param $Word $null $Bound)
}
Check 'chatq <digits> completes nothing' ((Complete 'chatq' 'Target' '3').Count -eq 0)
Check 'chatq never offers a Copilot chat' (-not @(Complete 'chatq' 'Target' 'Copilot' | Where-Object { $_.CompletionText -like '*Copilot*' }))
Check 'chatrm does' (@(Complete 'chatrm' 'Target' 'Copilot' | Where-Object { $_.CompletionText -like '*Copilot chat*' }).Count -eq 1)
Check 'a subagent chat is not offered' ((Complete 'chatrm' 'Target' 'Hidden sub').Count -eq 0)
Check '... unless -All is given' ((Complete 'chatfind' 'Text' 'Hidden sub' @{ All = $true }).Count -eq 1)
Check 'hex completes an id' (@(Complete 'chatrm' 'Target' '2222')[0].CompletionText -eq $idCard)
Check 'a title that looks like hex still completes' (@(Complete 'chatrm' 'Target' 'dead')[0].CompletionText -eq "'Deadline notes'")
$sq = @(Complete 'chatq' 'Target' 'Don')[0].CompletionText
$sqOk = try { (& ([scriptblock]::Create($sq))) -eq $tSmart } catch { $false }
Check 'a typographic apostrophe is quoted so it survives' $sqOk $sq
$byId = $false
Check 'Tab cycling skips a subagent chat' (@(Get-ChatCycleRows 'Hidden sub' ([ref]$byId)).Count -eq 0)
Check 'chatq cycling skips Copilot, chatrm cycling does not' (@(Get-ChatCycleRows 'Copilot' ([ref]$byId) -Queue).Count -eq 0 -and @(Get-ChatCycleRows 'Copilot' ([ref]$byId)).Count -eq 1)
Check 'a tail left mid-line comes off a chatq line' (("chatq 'Parser rewrite' (1h) #1/2 -Prompt 'x'" -replace $script:ChatMidTailPattern, '') -eq "chatq 'Parser rewrite' -Prompt 'x'")
Check 'a zero-width cell is empty, not an error' ((Format-ChatCell 'abc' 0) -eq '' -and (Format-ChatCell 'abcdef' 2) -eq '..')
Start-ChatGhostWatch
Check 'no ghost watch inside the background watcher' (-not (Test-ChatGhostWatch))

# one profile line for both halves, and uninstall takes only that. The run's
# own $PROFILE from here on, so neither half can touch the real one -
# Set-Variable, as the analyzer reads a plain = as clobbering an automatic
Set-Variable -Name PROFILE -Value (Join-Path $sb 'profile.ps1')
[System.IO.File]::WriteAllLines($PROFILE, [string[]]@('. "C:\x\chatrm\chatrm.ps1"', 'Set-Alias foo bar', '. "C:\x\chatq\chatq.ps1"', '. "C:\x\VS-code-chat-manager\VS-code-chat-manager.ps1"', '. "C:\x\claude-codex-chat-manager\claude-codex-chat-manager.ps1"'))
$lineBefore = Test-ChatProfileLine
# the watcher and overlay restart counted, not done: none runs here
$rcWas = ${function:Restart-ChatBackground}
$script:RestartCalls = 0
${function:Restart-ChatBackground} = { $script:RestartCalls++ }
chatinstall *> $null
$lineAfter = Test-ChatProfileLine
chatinstall -NoRestart *> $null
${function:Restart-ChatBackground} = $rcWas
# no overlay exe for this version on Windows: chatinstall ends with a line
# that says so and what to do; with the exe staged it says nothing of it
$ciNo = (@(chatinstall -NoRestart *>&1) | ForEach-Object { "$_" }) -join "`n"
$ciBin = Join-Path (Join-Path (Join-Path (Join-Path $script:ChatRoot 'bin') $script:ChatVersion) 'x86_64-pc-windows-msvc') 'chatq-overlay.exe'
$null = New-Item -ItemType Directory -Path (Split-Path $ciBin -Parent) -Force
[System.IO.File]::WriteAllText($ciBin, 'x')
$ciYes = (@(chatinstall -NoRestart *>&1) | ForEach-Object { "$_" }) -join "`n"
# its own file, and the folders only when they were its own: under -Chatqd
# the suite's chatqd.exe is beside it
Remove-Item -LiteralPath $ciBin -Force -EA SilentlyContinue
if (-not $suiteChatqd) { Remove-Item -LiteralPath (Join-Path $script:ChatRoot 'bin') -Recurse -Force -EA SilentlyContinue }
Check 'chatinstall on Windows ends with the no-overlay line and the fix when no exe is staged for this version, and says nothing of it when one is' (
    -not $script:ChatqIsWindows -or ($ciNo -like "*no overlay on this PC for $($script:ChatVersion) - there is no chatq-overlay.exe for it*" -and
        $ciNo -like '*install the VS Code extension, or put chatq-overlay.exe at *' -and $ciYes -notlike '*no overlay on this PC*')) "$ciNo / $ciYes"
# the build stamp (data/build.json, from tools/install-local.ps1): Get-ChatBuildStamp
# reads it only at the loader's own version, and never fails
$bsDir = Join-Path $sb 'stamp'
$null = New-Item -ItemType Directory -Path $bsDir -Force
$bsV = [string]$script:ChatVersion
$bsSha = '0123456789abcdef0123456789abcdef01234567'
$bsPut = {
    param($Name, $Text)
    $f = Join-Path $bsDir $Name
    [System.IO.File]::WriteAllText($f, $Text)
    return $f
}
$bsClean = & $bsPut 'clean.json' ('{"version":"' + $bsV + '","commit":"' + $bsSha + '","dirty":false,"changed":0,"built":"2026-11-28T05:04:00Z"}')
$bsDirty = & $bsPut 'dirty.json' ('{"version":"' + $bsV + '","commit":"' + $bsSha + '","dirty":true,"changed":3,"built":"2026-11-28T05:04:00Z"}')
$bsOther = & $bsPut 'other.json' ('{"version":"0.0.1","commit":"' + $bsSha + '","dirty":false,"changed":0,"built":"2026-11-28T05:04:00Z"}')
$bsNoGit = & $bsPut 'nogit.json' ('{"version":"' + $bsV + '","commit":null,"dirty":null,"changed":null,"built":"2026-11-28T05:04:00Z"}')
$bsBad = & $bsPut 'bad.json' '{"version": '
$bsWhen = ([datetimeoffset]::Parse('2026-11-28T05:04:00Z')).LocalDateTime.ToString('d MMM HH:mm', [cultureinfo]::InvariantCulture)
Check 'Get-ChatBuildStamp: clean is the commit, dirty the working tree with its changed count and local build time' (
    (Get-ChatBuildStamp -Path $bsClean) -eq 'commit 0123456' -and
    (Get-ChatBuildStamp -Path $bsDirty) -eq "working tree 0123456 + 3 changed, $bsWhen") "$(Get-ChatBuildStamp -Path $bsClean) / $(Get-ChatBuildStamp -Path $bsDirty) / $bsWhen"
Check 'Get-ChatBuildStamp: another version, no commit, malformed, a missing file: empty, no error' (
    (Get-ChatBuildStamp -Path $bsOther) -eq '' -and (Get-ChatBuildStamp -Path $bsNoGit) -eq '' -and (Get-ChatBuildStamp -Path $bsBad) -eq '' -and
    (Get-ChatBuildStamp -Path (Join-Path $bsDir 'none.json')) -eq '' -and (Get-ChatBuildStamp -Path $bsClean -Version '0.0.1') -eq '')
# chatinstall's version line carries it from <root>/data/build.json, and nothing without one
$bsLive = Join-Path (Join-Path $script:ChatRoot 'data') 'build.json'
$null = New-Item -ItemType Directory -Path (Split-Path $bsLive -Parent) -Force
Copy-Item -LiteralPath $bsDirty -Destination $bsLive -Force
$bsWith = (@(chatinstall -NoRestart *>&1) | ForEach-Object { "$_" }) -join "`n"
Remove-Item -LiteralPath $bsLive -Force
$bsWithout = (@(chatinstall -NoRestart *>&1) | ForEach-Object { "$_" }) -join "`n"
Check 'chatinstall''s version line ends with the build when data/build.json is at this version, and has nothing added without one' (
    $bsWith -like "*version $bsV - unchanged (working tree 0123456 + 3 changed, $bsWhen)*" -and $bsWithout -like "*version $bsV - unchanged`n*") "$bsWith / $bsWithout"
$pl = @(Get-Content -LiteralPath $PROFILE)
$me = Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1'
Check 'one install line replaces chatrm''s, chatq''s and the loader''s under both its old names' (@($pl | Where-Object { $_ -match $script:ChatProfilePattern }).Count -eq 1 -and
    ($pl -join "`n").Contains($me) -and $pl -contains 'Set-Alias foo bar') ($pl -join ' | ')
Check 'chatinstall moves a running watcher and overlay to this copy; -NoRestart, for the extension, leaves them' ($script:RestartCalls -eq 1) $script:RestartCalls
chatuninstall *> $null
$pl = @(Get-Content -LiteralPath $PROFILE)
Check 'uninstall leaves the rest of the profile alone' ($pl.Count -eq 1 -and $pl[0] -eq 'Set-Alias foo bar') ($pl -join ' | ')
Check 'Test-ChatProfileLine: only a line loading this copy counts, not an old tool''s' (-not $lineBefore -and $lineAfter -and -not (Test-ChatProfileLine)) "$lineBefore $lineAfter"
# chatuninstall waits for data/watcher.lock, not a fixed 10 s: a stop
# with N runs going costs each run's finish. Another process holds the lock 13 s, as chatqd does.
$cuLock = Start-Job -ArgumentList $script:ChatqLockPath -ScriptBlock { param($p) $f = [System.IO.File]::Open($p, 'OpenOrCreate', 'ReadWrite', 'None'); Start-Sleep -Seconds 13; $f.Dispose() }
$cuT0 = Get-Date
while (-not (Test-ChatqWatcherAlive) -and ((Get-Date) - $cuT0).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 100 }
$cuHeld = Test-ChatqWatcherAlive
$cuT1 = Get-Date
$cuWaited = (chatuninstall *>&1 | Out-String -Width 300)
$cuSecs = ((Get-Date) - $cuT1).TotalSeconds
$cuStillHeld = Test-ChatqWatcherAlive
$null = Wait-Job $cuLock -Timeout 30
Remove-Job $cuLock -Force
Remove-Item -LiteralPath $script:ChatqStopPath -Force -EA SilentlyContinue
Check 'chatuninstall waits for the watcher''s lock past 10 s, and says it stopped once the lock is let go' ($cuHeld -and -not $cuStillHeld -and $cuSecs -ge 11 -and $cuWaited -like '*stopped the watcher*') "held $cuHeld, still held $cuStillHeld, $cuSecs s, $cuWaited"
# chatuninstall in one edition takes the line out of the other's console
# profile too, on Windows, backing it up; the sandbox's own $PROFILE above
# names no other (Get-ChatUninstallProfiles)
$edWas = $PROFILE
$edDocs = Join-Path $sb 'docs-editions'
$edWin = Join-Path $edDocs 'WindowsPowerShell\Microsoft.PowerShell_profile.ps1'
$edCore = Join-Path $edDocs 'PowerShell\Microsoft.PowerShell_profile.ps1'
$edLines = [string[]]@('Set-Alias foo bar', ". `"$me`"")
foreach ($f in $edWin, $edCore) {
    $null = New-Item -ItemType Directory -Path (Split-Path $f -Parent) -Force
    [System.IO.File]::WriteAllLines($f, $edLines)
}
$edPre = @(Get-ChatUninstallProfiles)
Set-Variable -Name PROFILE -Value $edWin
try {
    $edList = @(Get-ChatUninstallProfiles)
    $edPf = (chatuninstall -All -ByExtension -Preflight *>&1 | Out-String -Width 300)
    $edPfKept = @(foreach ($f in $edWin, $edCore) { (@(Get-Content -LiteralPath $f) -join '|') -eq ($edLines -join '|') }) -notcontains $false
    $edSaid = (chatuninstall -ByExtension *>&1 | Out-String -Width 300)
}
finally { Set-Variable -Name PROFILE -Value $edWas }
$edAfter = foreach ($f in $edWin, $edCore) { (@(Get-Content -LiteralPath $f) -join '|') }
Check 'chatuninstall on Windows takes the line out of both editions'' console profiles, each backed up, the rest kept; -Preflight touches neither; a $PROFILE outside an edition folder names only itself' (
    -not $script:ChatqIsWindows -or ($edPre.Count -eq 1 -and $edList.Count -eq 2 -and $edList[1] -eq $edCore -and $edPfKept -and
        @($edAfter | Where-Object { $_ -eq 'Set-Alias foo bar' }).Count -eq 2 -and
        (Test-Path -LiteralPath "$edWin.bak") -and (Test-Path -LiteralPath "$edCore.bak") -and $edSaid -like "*$edCore*")) "$($edList -join ', ') / $($edAfter -join ' ; ') / $edSaid"
# the VS Code extension still installed starts the overlay again with its
# next window: chatuninstall says so, unless the extension runs it
# (-ByExtension); a folder VS Code has uninstalled and lists in .obsolete
# until its next start, one it is deleting, and another publisher's do not count
$cuHome = Join-Path $sb 'ext-home-uninstall'
$cuExt = Join-Path $cuHome '.vscode\extensions'
foreach ($n in 'redaechan.chat-session-agent-mk5-1.3.4', 'someone.chat-session-agent-mk5-1.0.0', 'redaechan.chat-session-agent-mk5-1.3.3.0123456789abcdef.vsctmp') { $null = New-Item -ItemType Directory -Path (Join-Path $cuExt $n) -Force }
$script:ChatqExtHomeSeam = $cuHome
try {
    $cu1 = (chatuninstall *>&1 | Out-String -Width 300)
    $cu2 = (chatuninstall -ByExtension *>&1 | Out-String -Width 300)
    [System.IO.File]::WriteAllText((Join-Path $cuExt '.obsolete'), '{"Redaechan.chat-session-agent-mk5-1.3.4":true}')
    $cu3 = (chatuninstall *>&1 | Out-String -Width 300)
    $cuOld = Join-Path $cuHome '.vscode-insiders\extensions\redaechan.charlie-and-the-chat-factory-0.11.19'
    $null = New-Item -ItemType Directory -Path $cuOld -Force
    $cu4 = @(Get-ChatExtensionInstalled)
}
finally { $script:ChatqExtHomeSeam = $null }
Check 'chatuninstall says the VS Code extension still installed starts the overlay again, and the fix; not when the extension runs it, nor for one VS Code has uninstalled, one it is deleting or another publisher''s; the ID before 0.11.20 counts, in Insiders too' (
    $cu1 -like '*the VS Code extension is still installed - its next window starts the overlay again*' -and $cu1 -like '*run Chat Manager: Uninstall everything... instead, or uninstall the extension first*' -and
    $cu1 -like '*redaechan.chat-session-agent-mk5-1.3.4*' -and $cu1 -notlike '*someone.*' -and $cu1 -notlike '*.vsctmp*' -and $cu2 -notlike '*still installed*' -and $cu3 -notlike '*still installed*' -and
    $cu4.Count -eq 1 -and $cu4[0] -eq (Get-Item -LiteralPath $cuOld).FullName) "$cu1 / $cu2 / $cu3 / $($cu4 -join ', ')"
# -Preflight (the extension's, hidden): the refusals and nothing else - the
# profile line, the folder and its data stay, 'preflight ok' said
$pfLines = [string[]]@('Set-Alias foo bar', ". `"$(Join-Path (Join-Path $sb 'tool') $script:ChatLoaderBefore)`"")
[System.IO.File]::WriteAllLines($PROFILE, $pfLines)
$pf = (chatuninstall -All -ByExtension -Preflight *>&1 | Out-String -Width 300)
$pfAfter = @(Get-Content -LiteralPath $PROFILE)
Check 'chatuninstall -All -Preflight says preflight ok and changes nothing - the profile line and the folder stay' (
    $pf -match '(?m)^preflight ok\s*$' -and ($pfAfter -join '|') -eq ($pfLines -join '|') -and (Test-Path -LiteralPath $script:ChatRoot)) "$pf / $($pfAfter -join ' | ')"
[System.IO.File]::WriteAllLines($PROFILE, [string[]]@('Set-Alias foo bar'))
# the loader's name before 0.11.11, beside this copy: an update's stand-in
# there loads this copy, so the line counts as this copy's - the extension
# then runs chatinstall - and chatinstall rewrites it to the new name, once;
# one in another folder is another copy's
[System.IO.File]::WriteAllLines($PROFILE, [string[]]@('Set-Alias foo bar', ". `"$(Join-Path (Join-Path $sb 'tool') $script:ChatLoaderBefore)`""))
$olHere = Test-ChatProfileLine
${function:Restart-ChatBackground} = { }
chatinstall *> $null
${function:Restart-ChatBackground} = $rcWas
$olPl = @(Get-Content -LiteralPath $PROFILE)
[System.IO.File]::WriteAllLines($PROFILE, [string[]]@(". `"$(Join-Path (Join-Path $sb 'elsewhere') $script:ChatLoaderBefore)`""))
$olElse = Test-ChatProfileLine
[System.IO.File]::WriteAllLines($PROFILE, [string[]]@('Set-Alias foo bar'))
Check 'a profile line naming the old loader beside this copy counts as its own, and chatinstall rewrites it to the new name; one elsewhere does not count' (
    $olHere -and -not $olElse -and $olPl.Count -eq 2 -and $olPl[0] -eq 'Set-Alias foo bar' -and $olPl[1] -eq ". `"$me`"") "$olHere $olElse / $($olPl -join ' | ')"
# the default tool folder (Get-ChatDefaultRoot): the new name, unless it is
# not there and the one from before 0.11.11 holds the tool
$drHome = Join-Path $sb 'home-default'
$drNew = Join-Path (Join-Path $drHome 'Tools') 'Chat-Session-Agent-Mk5'
$drOld = Join-Path (Join-Path $drHome 'Tools') $script:ChatFolderBefore
$dr1 = Get-ChatDefaultRoot $drHome
$null = New-Item -ItemType Directory -Path $drOld -Force
$dr2 = Get-ChatDefaultRoot $drHome
$null = New-Item -ItemType Directory -Path (Join-Path $drOld 'data') -Force
$dr3 = Get-ChatDefaultRoot $drHome
$null = New-Item -ItemType Directory -Path $drNew -Force
$dr4 = Get-ChatDefaultRoot $drHome
Check 'the default tool folder: ~/Tools/Chat-Session-Agent-Mk5, or the one from before 0.11.11 while it holds data/ and the new one is not there' (
    $dr1 -eq $drNew -and $dr2 -eq $drNew -and $dr3 -eq $drOld -and $dr4 -eq $drNew) "$dr1 | $dr2 | $dr3 | $dr4"

# StrictMode again, the way a real shell loads it: not as the watcher, with no
# queue at all yet, and a stop on the first error
$sb2 = Join-Path $sb 'strict2'
$null = New-Item -ItemType Directory -Path $sb2 -Force
Copy-Item -LiteralPath (Join-Path $root 'Chat-Session-Agent-Mk5.ps1') -Destination $sb2
Copy-Item -LiteralPath (Join-Path $root 'src') -Destination $sb2 -Recurse
Copy-SuiteBin $sb2
# the overlay starts with a shell by default now: off here, or this probe
# would put a real panel on the screen - the shell-start path still runs
$null = New-Item -ItemType Directory -Path (Join-Path $sb2 'data') -Force
[System.IO.File]::WriteAllText((Join-Path $sb2 'data\config.json'), '{"overlay":{"autoStart":false}}', $utf8)
$probe2 = "Remove-Item env:CHATQ_WATCHER, env:CHATQ_ALLPARTS -EA SilentlyContinue; Set-StrictMode -Version Latest; `$ErrorActionPreference = 'Stop'; try { . '$(Join-Path $sb2 'Chat-Session-Agent-Mk5.ps1')'; Set-Location -LiteralPath '$projA'; chatfind Doomed *> `$null; chatindex *> `$null; `$r = & `$script:ChatTitleCompleter 'chatrm' 'Target' 'Pars' `$null @{}; chatqlist *> `$null; chat *> `$null; cyberdeck -Print *> `$null; 'ok' } catch { 'threw: ' + `$_.Exception.Message + ' ' + `$_.InvocationInfo.PositionMessage }"
$strict2 = (& $exe -NoProfile -NonInteractive -Command $probe2 | Select-Object -Last 1)
Check 'loads and runs under StrictMode as a normal shell does' ($strict2 -eq 'ok') $strict2
# the script copied without its src/: it names what is missing and defines
# nothing, rather than half the commands failing later
$sb3 = Join-Path $sb 'nosrc'
$null = New-Item -ItemType Directory -Path $sb3 -Force
Copy-Item -LiteralPath (Join-Path $root 'Chat-Session-Agent-Mk5.ps1') -Destination $sb3
$probe3 = "Remove-Item env:CHATQ_WATCHER -EA SilentlyContinue; Set-StrictMode -Version Latest; . '$(Join-Path $sb3 'Chat-Session-Agent-Mk5.ps1')'; 'defined: ' + [bool](Get-Command chatq -EA SilentlyContinue)"
$nosrc = @(& $exe -NoProfile -NonInteractive -Command $probe3 *>&1 | ForEach-Object { "$_" })
Check 'without src/ it names the missing parts and defines no command' (($nosrc -join ' ') -like '*missing from*core.ps1*overlay.ps1*' -and $nosrc[-1] -eq 'defined: False') ($nosrc -join ' | ')

# A shell's load leaves out the Mac's part, so nothing a shell runs may call
# into it. Every call from the rest into it would be one of these, each
# looked at: one is known now - Start-ChatOverlayHost (src/overlay.ps1, the
# name an old copy's restart calls) says the Mac host's name off Windows, and
# the loader's stand-in for it calls Start-ChatOverlayHost back. The Rust host's
# start, whose launch sets no CHATQ_ALLPARTS, reaches none of it. (The WPF
# panel's parts, the WPF console and the phone setup's WPF window are gone:
# the native ones are the exe's.) And whatever reaches it is
# called from inside it, and never at a part's top level. A new one is a new
# path to look at.
$gtRoot = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'Chat-Session-Agent-Mk5.ps1'), [ref]$null, [ref]$null)
$gtParts = @($gtRoot.Find({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -eq '$chatParts' }, $true).Right.FindAll(
        { param($n) $n -is [System.Management.Automation.Language.StringConstantExpressionAst] }, $true) | ForEach-Object { $_.Value })
$gtGated = 'overlay-mac'
$gtAst = @{ '(root)' = $gtRoot }
$gtDefs = @{}
foreach ($p in $gtParts) {
    $gtAst[$p] = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root "src\$p.ps1"), [ref]$null, [ref]$null)
    foreach ($f in $gtAst[$p].FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) { $gtDefs[$f.Name] = $p }
}
# every call outside the three parts, with the function it is in - none at a top level
$gtCalls = @(foreach ($k in @($gtAst.Keys | Where-Object { $_ -notin $gtGated })) {
        foreach ($c in $gtAst[$k].FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true)) {
            $to = $c.GetCommandName()
            if (-not $to) { continue }
            $f = $c.Parent
            while ($f -and $f -isnot [System.Management.Automation.Language.FunctionDefinitionAst]) { $f = $f.Parent }
            [pscustomobject]@{ From = $(if ($f) { $f.Name } else { '' }); To = $to }
        }
    })
$gtIn = { param($n) $gtDefs.ContainsKey($n) -and $gtDefs[$n] -in $gtGated }
$gtBridges = @($gtCalls | Where-Object { $_.From -and (& $gtIn $_.To) } | ForEach-Object { "$($_.From)>$($_.To)" } | Sort-Object -Unique) -join ','
# what reaches them: those calls' functions, then their callers until none is new
$gtReach = @{}
foreach ($c in $gtCalls) { if ($c.From -and (& $gtIn $c.To)) { $gtReach[$c.From] = $true } }
do {
    $gtNew = 0
    foreach ($c in $gtCalls) { if ($c.From -and $gtReach.ContainsKey($c.To) -and -not $gtReach.ContainsKey($c.From)) { $gtReach[$c.From] = $true; $gtNew++ } }
} while ($gtNew)
$gtCalledIn = { param($n) @(foreach ($p in $gtGated) { $gtAst[$p].FindAll({ param($x) $x -is [System.Management.Automation.Language.CommandAst] -and $x.GetCommandName() -eq $n }, $true) }).Count -gt 0 }
$gtLoose = @($gtReach.Keys | Where-Object { $n = $_; -not @($gtCalls | Where-Object { $_.From -and $_.To -eq $n }).Count -and -not (& $gtCalledIn $n) })
$gtTop = @($gtCalls | Where-Object { -not $_.From -and ((& $gtIn $_.To) -or $gtReach.ContainsKey($_.To)) } | ForEach-Object { $_.To })
# the Rust host's start (what a headless host was: its launch sets no
# CHATQ_ALLPARTS). The old headless host's name stays as a shim that starts
# the Rust host.
$gtHeadless = @($gtAst['overlay-host'].FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Start-ChatOverlayHeadlessHost' }, $true))
$gtHeadlessCmd = (Get-ChatOverlayLaunch -UiExe 'C:\ui\chatq-overlay.exe' -Rust).Command
$gtWant = 'Start-ChatOverlayHost>Start-ChatOverlayMacHost'
Check 'a shell''s load leaves out the Mac''s part: every call into it from the rest a known one, reached from inside it; the headless host reaches none; none at a top level' (
    $gtBridges -eq $gtWant -and -not $gtLoose.Count -and -not $gtTop.Count -and
    $gtHeadless.Count -eq 1 -and -not $gtReach.ContainsKey('Start-ChatOverlayHeadlessHost') -and
    $gtHeadlessCmd -like '*Watch-ChatOverlayRustStart $p -UiExe*' -and $gtHeadlessCmd -notlike '*CHATQ_ALLPARTS=''1''*') "$($gtParts.Count) / $gtBridges / loose $($gtLoose -join ',') / top $($gtTop -join ',')"
# and the load itself, in a process of its own: a shell's without them, but
# with cyberdeck (and charlie, its alias) and chatconsole - which start or
# tell the overlay's own process - and the console's folders the phone's
# board reads; the same with CHATQ_OVERLAY, the guard of every process the
# overlay starts and of the question hook, but for the Mac host's stand-in;
# CHATQ_ALLPARTS loads the Mac's part too
$gtLoad = {
    param([string]$Set)
    Invoke-Sta 'gate-load' @"
Remove-Item env:CHATQ_OVERLAY, env:CHATQ_ALLPARTS -EA SilentlyContinue
$Set
. '$(Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')'
((@('Start-ChatOverlayHost', 'Start-ChatOverlayMacHost', 'cyberdeck', 'chatconsole', 'Get-ChatOverlayLaunch', 'Write-ChatOverlayPrint') | ForEach-Object { [int][bool](Get-Command `$_ -CommandType Function -EA SilentlyContinue) }) -join '') + '|' + [bool]`$script:ChatConsoleStatePath + '|' + [bool](Get-Command charlie -CommandType Alias -EA SilentlyContinue)
"@
}
$gtPlain = & $gtLoad ''
$gtOverlay = & $gtLoad "`$env:CHATQ_OVERLAY = '1'"
$gtAll = & $gtLoad "`$env:CHATQ_ALLPARTS = '1'"
Check 'a shell''s load: the Mac''s part left out, cyberdeck, chatconsole and the console''s folders kept - with CHATQ_OVERLAY too, but for a stand-in of the Mac host; CHATQ_ALLPARTS loads it' (
    $gtPlain -eq '101111|True|True' -and $gtOverlay -eq '111111|True|True' -and $gtAll -eq '111111|True|True') "$gtPlain $gtOverlay $gtAll"
# A role's load - the permission bridge's, the question hook's - is the
# parts its entry reaches: every function it calls, on through theirs, and
# every part whose top level sets a variable one of them reads but never
# sets itself, and what those parts' own top levels call and read. A list
# in the loader that misses one fails here; the bridge and the hook the
# other sections start load by these lists for real.
$grRoles = @{}
foreach ($kv in $gtRoot.Find({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -eq '$chatRoles' }, $true).Right.Find(
        { param($n) $n -is [System.Management.Automation.Language.HashtableAst] }, $true).KeyValuePairs) {
    $grRoles[$kv.Item1.Value] = @($kv.Item2.FindAll({ param($n) $n -is [System.Management.Automation.Language.StringConstantExpressionAst] }, $true) | ForEach-Object { $_.Value })
}
$grFn = @{}; $grFnPart = @{}; $grVarPart = @{}; $grTop = @{}
foreach ($p in $gtParts) {
    foreach ($f in $gtAst[$p].FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) { if (-not $grFn.ContainsKey($f.Name)) { $grFn[$f.Name] = $f; $grFnPart[$f.Name] = $p } }
    $grTop[$p] = @($gtAst[$p].EndBlock.Statements | Where-Object { $_ -isnot [System.Management.Automation.Language.FunctionDefinitionAst] })
    foreach ($a in @($grTop[$p] | ForEach-Object { $_.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] }, $true) })) {
        $l = $a.Left; if ($l -is [System.Management.Automation.Language.ConvertExpressionAst]) { $l = $l.Child }
        if ($l -is [System.Management.Automation.Language.VariableExpressionAst]) { $n = $l.VariablePath.UserPath -replace '^script:', ''; if (-not $grVarPart.ContainsKey($n)) { $grVarPart[$n] = $p } }
    }
}
# what a piece of code calls and reads: commands by name, ${function:...},
# a function's name in a string, and variables it does not set itself
$grRefs = {
    param($asts)
    $cmds = @{}; $vars = @{}
    foreach ($x in $asts) {
        $own = @{}
        foreach ($a in $x.FindAll({ param($n) $n -is [System.Management.Automation.Language.AssignmentStatementAst] }, $true)) {
            $l = $a.Left; if ($l -is [System.Management.Automation.Language.ConvertExpressionAst]) { $l = $l.Child }
            if ($l -is [System.Management.Automation.Language.VariableExpressionAst] -and $l.VariablePath.UserPath -notlike '*:*') { $own[$l.VariablePath.UserPath] = 1 }
        }
        foreach ($a in $x.FindAll({ param($n) $n -is [System.Management.Automation.Language.ForEachStatementAst] }, $true)) { $own[$a.Variable.VariablePath.UserPath] = 1 }
        foreach ($a in $x.FindAll({ param($n) $n -is [System.Management.Automation.Language.ParameterAst] }, $true)) { $own[$a.Name.VariablePath.UserPath] = 1 }
        foreach ($c in $x.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true)) { $n = $c.GetCommandName(); if ($n) { $cmds[$n] = 1 } }
        foreach ($v in $x.FindAll({ param($n) $n -is [System.Management.Automation.Language.VariableExpressionAst] }, $true)) {
            $up = $v.VariablePath.UserPath
            if ($up -like 'function:*') { $cmds[$up.Substring(9)] = 1 }
            elseif ($up -like 'script:*' -or $up -like 'global:*') { $vars[$up.Substring($up.IndexOf(':') + 1)] = 1 }
            elseif ($up -notlike '*:*' -and -not $own.ContainsKey($up)) { $vars[$up] = 1 }
        }
        foreach ($t in $x.FindAll({ param($n) $n -is [System.Management.Automation.Language.StringConstantExpressionAst] }, $true)) {
            foreach ($m in [regex]::Matches($t.Value, '\b[A-Z][a-z]+-Chat[A-Za-z]+\b')) { $cmds[$m.Value] = 1 }
        }
    }
    @{ Cmds = @($cmds.Keys); Vars = @($vars.Keys) }
}
$grReach = {
    param([string]$Entry)
    $fns = @{}; $parts = @{ core = 1 }; $done = @{}; $todo = [System.Collections.Generic.Queue[string]]::new(); $todo.Enqueue($Entry)
    while ($true) {
        while ($todo.Count) {
            $n = $todo.Dequeue()
            if ($fns.ContainsKey($n) -or -not $grFn.ContainsKey($n)) { continue }
            $fns[$n] = 1; $parts[$grFnPart[$n]] = 1
            $r = & $grRefs @($grFn[$n])
            foreach ($c in $r.Cmds) { $todo.Enqueue($c) }
            foreach ($v in $r.Vars) { if ($grVarPart.ContainsKey($v)) { $parts[$grVarPart[$v]] = 1 } }
        }
        $new = @($parts.Keys | Where-Object { -not $done.ContainsKey($_) })
        if (-not $new) { break }
        foreach ($p in $new) {
            $done[$p] = 1
            $r = & $grRefs $grTop[$p]
            foreach ($c in $r.Cmds) { $todo.Enqueue($c) }
            foreach ($v in $r.Vars) { if ($grVarPart.ContainsKey($v)) { $parts[$grVarPart[$v]] = 1 } }
        }
    }
    @($gtParts | Where-Object { $parts.ContainsKey($_) })
}
$grPermit = & $grReach 'Start-ChatqPermitBridge'
$grAsk = & $grReach 'Start-ChatqAskHook'
$grAsk = @($grAsk + (& $grReach 'Start-ChatqCheckpointHook') | Select-Object -Unique)
$grMiss = @(@($grPermit | Where-Object { $_ -notin $grRoles['permit'] } | ForEach-Object { "permit:$_" }) + @($grAsk | Where-Object { $_ -notin $grRoles['ask'] } | ForEach-Object { "ask:$_" }))
Check 'the bridge''s and the hook''s parts: each list in the loader holds every part its entry reaches, by the functions it calls and the top-level variables it reads' (
    -not $grMiss.Count -and $grPermit.Count -ge 5 -and $grAsk.Count -ge 5 -and $grRoles['permit'] -contains 'permit' -and $grRoles['ask'] -contains 'ask') "missing $($grMiss -join ',') / reached permit $($grPermit -join ',') / ask $($grAsk -join ',')"
# the overlay's steps (src/overlay-step.ps1) the same, from their op's entry
$grOstep = & $grReach 'Invoke-ChatOverlayStep'
$grOMiss = @($grOstep | Where-Object { $_ -notin $grRoles['ostep'] })
Check 'the overlay step''s parts: its list in the loader holds every part Invoke-ChatOverlayStep reaches' (
    -not $grOMiss.Count -and $grOstep.Count -ge 5 -and $grRoles['ostep'] -contains 'overlay-data' -and $grRoles['ostep'] -contains 'host-work') "missing $($grOMiss -join ',') / reached $($grOstep -join ',')"
# the Rust host's acting steps load ostep-act: the step's op and the act
# entry overlay-step.ps1 hands it (-Act), each with all it reaches
$grOact = @(@(& $grReach 'Invoke-ChatOverlayStep') + @(& $grReach 'Invoke-ChatOverlayActStep') | Select-Object -Unique)
$grOaMiss = @($grOact | Where-Object { $_ -notin $grRoles['ostep-act'] })
Check 'the overlay''s acting step''s parts: its list in the loader holds every part Invoke-ChatOverlayStep and Invoke-ChatOverlayActStep reach' (
    -not $grOaMiss.Count -and $grOact -contains 'overlay-host' -and $grOact -contains 'auto-continue' -and $grRoles['ostep-act'] -notcontains 'overlay') "missing $($grOaMiss -join ',') / reached $($grOact -join ',')"
# the Slint console's three write ops (console-send, console-job,
# console-auto) are named in the three places that list an op, and what each
# calls is in ostep-act
$grCops = 'console-send', 'console-job', 'console-auto'
$grCfiles = @{ step = 'src\overlay-step.ps1'; data = 'src\overlay-data.ps1'; host = 'src\overlay-host.ps1' }
$grCnamed = @(foreach ($k in $grCfiles.Keys) { $t = [System.IO.File]::ReadAllText((Join-Path $root $grCfiles[$k])); foreach ($o in $grCops) { if ($t -notmatch "'$o'") { "${k}:$o" } } })
$grCreach = @('Invoke-ChatOverlayConsoleSend', 'Invoke-ChatOverlayConsoleJob', 'Invoke-ChatOverlayConsoleAuto' | ForEach-Object { & $grReach $_ } | Select-Object -Unique)
$grCmiss = @($grCreach | Where-Object { $_ -notin $grRoles['ostep-act'] })
Check 'the Slint console''s write ops: console-send, console-job and console-auto named in the step, the step''s op list and the act entry, and the parts each reaches are in ostep-act' (
    -not $grCnamed.Count -and -not $grCmiss.Count -and $grCreach.Count -ge 3) "unnamed $($grCnamed -join ',') / missing $($grCmiss -join ',') / reached $($grCreach -join ',')"
# and a load by a role, in a process of its own: its parts and no others,
# CHATQ_ROLE gone once read - even with CHATQ_ALLPARTS set, as the tests
# have it - and a role it does not know loads as a shell does
$grLoad = {
    param([string]$Set)
    Invoke-Sta 'role-load' @"
Remove-Item env:CHATQ_OVERLAY, env:CHATQ_ALLPARTS, env:CHATQ_ROLE -EA SilentlyContinue
`$env:CHATQ_OVERLAY = '1'
$Set
. '$(Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')'
((@('Start-ChatqPermitBridge', 'Start-ChatqAskHook', 'Get-ChatqDownSettings', 'Invoke-ChatqJob', 'chatq', 'Get-ChatHostWork') | ForEach-Object { [int][bool](Get-Command `$_ -CommandType Function -EA SilentlyContinue) }) -join '') + '|' + [bool]`$env:CHATQ_ROLE
"@
}
$grP = & $grLoad "`$env:CHATQ_ALLPARTS = '1'; `$env:CHATQ_ROLE = 'permit'"
$grA = & $grLoad "`$env:CHATQ_ROLE = 'ask'"
$grX = & $grLoad "`$env:CHATQ_ROLE = 'nosuch'"
Check 'a role''s load: the bridge''s parts alone, CHATQ_ALLPARTS or not, the hook''s alone, CHATQ_ROLE dropped once read, and a role not known loads as a shell' (
    $grP -eq '101000|False' -and $grA -eq '111110|False' -and $grX -eq '111111|False') "$grP $grA $grX"
$grO = Invoke-Sta 'role-load-ostep' @"
Remove-Item env:CHATQ_OVERLAY, env:CHATQ_ALLPARTS, env:CHATQ_ROLE -EA SilentlyContinue
`$env:CHATQ_OVERLAY = '1'
`$env:CHATQ_ROLE = 'ostep'
. '$(Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')'
((@('Invoke-ChatOverlayStep', 'Get-ChatRestartCutOffs', 'Start-ChatqPermitBridge', 'Start-ChatqAskHook', 'chatq') | ForEach-Object { [int][bool](Get-Command `$_ -CommandType Function -EA SilentlyContinue) }) -join '') + '|' + [bool]`$env:CHATQ_ROLE
"@
Check 'the overlay step''s load: its op and the restart look, not the bridge, the hook or the commands, CHATQ_ROLE dropped once read' ($grO -eq '11000|False') $grO
$grOa = Invoke-Sta 'role-load-ostep-act' @"
Remove-Item env:CHATQ_OVERLAY, env:CHATQ_ALLPARTS, env:CHATQ_ROLE -EA SilentlyContinue
`$env:CHATQ_OVERLAY = '1'
`$env:CHATQ_ROLE = 'ostep-act'
. '$(Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')'
((@('Invoke-ChatOverlayStep', 'Invoke-ChatOverlayActStep', 'Invoke-ChatOverlayAutoVerbs', 'Test-ChatOverlayAlive', 'Start-ChatOverlayHost') | ForEach-Object { [int][bool](Get-Command `$_ -CommandType Function -EA SilentlyContinue) }) -join '') + '|' + [bool]`$env:CHATQ_ROLE
"@
Check 'the overlay''s acting step''s load: its op, the act entry and the switch, not the overlay (nor its Start-ChatOverlayHost), CHATQ_ROLE dropped once read' ($grOa -eq '11100|False') $grOa
# the phone setup's helper (src/phone-setup-ops.ps1) loads the default parts,
# no role and no every-part switch: what Invoke-ChatqPhoneSetupOp reaches is
# none of the gated one, and a load that way has the op
$grPs = & $grReach 'Invoke-ChatqPhoneSetupOp'
$grPsGated = @($grPs | Where-Object { $_ -in 'overlay-mac' })
$grPsLoad = Invoke-Sta 'phone-setup-ops-load' @"
Remove-Item env:CHATQ_OVERLAY, env:CHATQ_ALLPARTS, env:CHATQ_ROLE -EA SilentlyContinue
`$env:CHATQ_OVERLAY = '1'
. '$(Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')'
((@('Invoke-ChatqPhoneSetupOp', 'Get-ChatqPhoneSetupChangeSet') | ForEach-Object { [int][bool](Get-Command `$_ -CommandType Function -EA SilentlyContinue) }) -join '')
"@
Check 'the phone setup helper''s load: Invoke-ChatqPhoneSetupOp reaches the phone-setup part and not the Mac part, and a default load has it' (
    -not $grPsGated.Count -and $grPs -contains 'phone-setup' -and $grPsLoad -eq '11') "gated $($grPsGated -join ',') / reached $($grPs -join ',') / load $grPsLoad"

# A copy from before the gate - an overlay restarting itself onto this one,
# a terminal opened before it - starts the overlay with CHATQ_OVERLAY alone
# and calls it by name: it is started again the way this copy starts it, its
# launch's CHATQ_ALLPARTS and all. Why it could not start is thrown, for the
# old launch's catch to log. (The phone setup's WPF window was a second such
# caller, until the native window replaced it.)
$gtOld = Invoke-Sta 'gate-old' @"
Remove-Item env:CHATQ_OVERLAY, env:CHATQ_ALLPARTS -EA SilentlyContinue
`$env:CHATQ_OVERLAY = '1'
. '$(Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1')'
`$global:GtOld = @()
function Start-ChatOverlayProcess { param([string]`$Open = '') `$global:GtOld += "overlay:`$Open"; `$true }
Start-ChatOverlayHost -Open console
Start-ChatOverlayHost
Start-ChatOverlayMacHost
function Start-ChatOverlayProcess { param([string]`$Open = '') Write-Host '  cannot start the overlay: no room' -ForegroundColor Yellow; `$false }
try { Start-ChatOverlayHost; `$global:GtOld += 'no throw' } catch { `$global:GtOld += "threw:`$(`$_.Exception.Message)" }
`$global:GtOld -join ','
"@
Check 'an older copy''s launch of the overlay - console or not, Windows or Mac - CHATQ_OVERLAY alone: started again from here, the way this copy starts it, why it could not thrown' (
    $gtOld -eq 'overlay:console,overlay:,overlay:,threw:cannot start the overlay: no room') "$gtOld"
# A C# compile's working files in data/tmp, not TEMP: TEMP pointed for the
# compile at a folder of its own there, put back after and the folder gone,
# a compile that fails too; what a process killed mid-compile left there
# swept by the next compile a day on; a data/tmp csc cannot work in - too
# long, or a character this PC's code page lacks - left alone, TEMP with
# it. And every compile in src/ made so, each Add-Type given source inside
# an Invoke-ChatCompile.
$ctWas = $env:TMP, $env:TEMP
# a killed compile's folder two days old, csc's own folder and source in
# it, and one made a moment ago - another process's compile under way
$ctTmp = [System.IO.Path]::GetFullPath((Join-Path $script:ChatqData 'tmp'))
$ctKilled = Join-Path $ctTmp 'killedc1'
$null = [System.IO.Directory]::CreateDirectory((Join-Path $ctKilled 'abcdefgh'))
[System.IO.File]::WriteAllText((Join-Path $ctKilled 'abcdefgh\abcdefgh.0.cs'), 'class X {}')
[System.IO.Directory]::SetCreationTimeUtc($ctKilled, [datetime]::UtcNow.AddDays(-2))
$ctLive = [System.IO.Directory]::CreateDirectory((Join-Path $ctTmp 'livecmp1')).FullName
$script:CtSeen = @()
Invoke-ChatCompile { $script:CtSeen = [System.IO.Path]::GetTempPath(), $env:TMP, $env:TEMP; Add-Type -TypeDefinition 'public static class ChatqCompileProbe { public static int One() { return 1; } }' }
$ctSwept = -not [System.IO.Directory]::Exists($ctKilled) -and [System.IO.Directory]::Exists($ctLive)
if ([System.IO.Directory]::Exists($ctLive)) { [System.IO.Directory]::Delete($ctLive, $true) }
$ctBack = $env:TMP -eq $ctWas[0] -and $env:TEMP -eq $ctWas[1]
$script:CtFailed = ''
$ctThrew = try { Invoke-ChatCompile { $script:CtFailed = $env:TEMP; throw 'no compile' }; $false } catch { $true }
$ctBack = $ctBack -and $ctThrew -and $env:TMP -eq $ctWas[0] -and $env:TEMP -eq $ctWas[1]
$ctOwn = @($script:CtSeen | ForEach-Object { "$_".TrimEnd('\') } | Select-Object -Unique)
$ctOwn = $ctOwn.Count -eq 1 -and (Split-Path -Parent $ctOwn[0]) -eq $ctTmp -and -not [System.IO.Directory]::Exists($ctOwn[0]) -and
    (Split-Path -Parent $script:CtFailed) -eq $ctTmp -and $script:CtFailed -ne $ctOwn[0] -and -not [System.IO.Directory]::Exists($script:CtFailed)
# a compile's folder of 209 characters - one csc could still have worked
# in, so only the bound leaves it be - and a character outside this PC's
# code page, should it have one: Thai, an accent, an emoji (none under
# pwsh, whose code page is UTF-8, so that folder is left out, not $null)
$ctAnsi = [System.Text.Encoding]::Default
$ctOdd = @([string][char]0x0E01, [string][char]0x00E9, [char]::ConvertFromUtf32(0x1F600)) | Where-Object { $ctAnsi.GetString($ctAnsi.GetBytes($_)) -cne $_ } | Select-Object -First 1
$ctDataWas = $script:ChatqData
$ctStay = @(foreach ($ctDir in @(Join-Path $sb ('y' * [Math]::Max(2, 190 - $sb.Length))) + @(if ($ctOdd) { Join-Path $sb "x$ctOdd" })) {
        $script:ChatqData = Join-Path $ctDir 'data'
        $script:CtStayed = ''
        try { Invoke-ChatCompile { $script:CtStayed = $env:TEMP } } finally { $script:ChatqData = $ctDataWas }
        if ($script:CtStayed -ne $ctWas[1] -or [System.IO.Directory]::Exists($ctDir)) { $ctDir.Substring($sb.Length) }
    })
$ctLoose = @(foreach ($f in Get-ChildItem -LiteralPath (Join-Path $root 'src') -Filter '*.ps1') {
        $a = [System.Management.Automation.Language.Parser]::ParseFile($f.FullName, [ref]$null, [ref]$null)
        foreach ($c in $a.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] -and $n.GetCommandName() -eq 'Add-Type' -and
                    @($n.CommandElements | Where-Object { $_ -is [System.Management.Automation.Language.CommandParameterAst] -and $_.ParameterName -in 'TypeDefinition', 'MemberDefinition' }).Count }, $true)) {
            $p = $c.Parent
            while ($p -and -not ($p -is [System.Management.Automation.Language.CommandAst] -and $p.GetCommandName() -eq 'Invoke-ChatCompile')) { $p = $p.Parent }
            if (-not $p) { "$($f.Name) $($c.Extent.StartLineNumber)" }
        }
    })
Check 'a C# compile''s files go in a folder of its own in data/tmp, gone after, TEMP put back - a failed compile''s too; a killed one''s left there a day ago swept, a young one kept; a data/tmp csc cannot work in left alone; every compile in src/ goes through it' (
    $ctOwn -and [ChatqCompileProbe]::One() -eq 1 -and $ctBack -and $ctSwept -and -not $ctStay.Count -and -not $ctLoose.Count) "$($script:CtSeen -join ' ; ') / failed $($script:CtFailed) / back $ctBack / swept $ctSwept / not left alone $($ctStay -join ', ') / loose $($ctLoose -join ', ')"

# chatdoctor: a line for each check and the summary, a missing claude a fail
# with its hint, and no secret from config.json anywhere in what it prints
$cdCfgWas = Read-TestFile $script:ChatqConfigPath
$cdClaudeWas = $env:CHATQ_CLAUDE
$cdSecrets = 'TOPIC-SECRET-7731', 'KEY-SECRET-5520', 'JOIN-SECRET-9914', 'DEVICE-SECRET-1'
try {
    $cdCfg = Get-ChatqConfig
    Set-ChatqProp $cdCfg 'ntfy' ([pscustomobject]@{ topic = $cdSecrets[0]; server = 'https://ntfy.sh' })
    Set-ChatqProp $cdCfg 'join' ([pscustomobject]@{ apiKey = $cdSecrets[2]; device = $cdSecrets[3] })
    Set-ChatqProp $cdCfg 'reply' ([pscustomobject]@{ on = $true; topic = (Protect-ChatqSecret $cdSecrets[0]); key = (Protect-ChatqSecret $cdSecrets[1]) })
    Save-ChatqJson $script:ChatqConfigPath $cdCfg
    $cdAll = @(Get-ChatDoctorChecks)
    $cdOk = chatdoctor *>&1 | Out-String -Width 300
    $env:CHATQ_CLAUDE = Join-Path $sb 'no-such-claude.exe'
    $cdMissing = chatdoctor *>&1 | Out-String -Width 300
    $cdCfg.reply.on = $false
    Save-ChatqJson $script:ChatqConfigPath $cdCfg
    $cdOff = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'phone:*' })
}
finally {
    $env:CHATQ_CLAUDE = $cdClaudeWas
    Restore-TestFile $script:ChatqConfigPath $cdCfgWas
}
$cdTagged = @(foreach ($t in 'ok', 'warn', 'fail') { @($cdAll | Where-Object { $_.Tag -eq $t }).Count })
$cdWords = 'profile', 'watcher', 'overlay', 'service status', 'claude', 'codex', 'Claude login', 'phone:', 'data/ is writable', 'chat index', 'queue:'
$cdLacks = @($cdWords | Where-Object { $cdOk -notmatch [regex]::Escape($_) })
Check 'chatdoctor prints a tagged line for the profile, watcher, overlay, service status, claude, codex, login, phone, data/, index and queue, and the summary counts them' (
    -not $cdLacks.Count -and $cdOk -match "(?m)^  $($cdTagged[0]) ok, $($cdTagged[1]) warn, $($cdTagged[2]) fail\s*$" -and
    @([regex]::Matches($cdOk, '(?m)^  (ok|warn|fail)\s+\S')).Count -eq $cdAll.Count -and
    @($cdAll | Where-Object { $_.Tag -notin 'ok', 'warn', 'fail' }).Count -eq 0) "lacks $($cdLacks -join ',') / $($cdTagged -join ',') / $cdOk"
Check 'chatdoctor: a claude that is not there is a fail with a hint under it, and the fail is counted' (
    $cdMissing -match '(?m)^  fail\s+CHATQ_CLAUDE points at a claude that is not there' -and $cdMissing -match '(?m)^    -> fix CHATQ_CLAUDE' -and
    $cdMissing -match '(?m)^  \d+ ok, \d+ warn, [1-9]\d* fail\s*$') $cdMissing
Check 'chatdoctor: every warn and fail names what to run, and nothing it prints holds a topic, a key or a Join key from config.json' (
    @($cdAll | Where-Object { $_.Tag -ne 'ok' -and -not $_.Hint }).Count -eq 0 -and
    -not @($cdSecrets | Where-Object { $cdOk.Contains($_) -or $cdMissing.Contains($_) }).Count -and
    $cdOk -match 'phone: a channel is set yes, paired no' -and $cdOk -match '(?m)^    -> chatnotify -Pair') $cdOk
Check 'chatdoctor: unpaired with replies switched off is alerts only, a choice - ok, not a warn' (
    $cdOff.Count -eq 1 -and $cdOff[0].Tag -eq 'ok' -and $cdOff[0].Text -like '*paired no (replies off)') "$($cdOff | Out-String)"
Check 'chatdoctor is on the cheat sheet, has help, and the lazy shell has a stand-in for it' (
    (chat *>&1 | Out-String) -like '*chatdoctor*' -and (Get-Help chatdoctor).Synopsis -like 'Check the install*' -and 'chatdoctor' -in $script:ChatShellCommands) ''

# The service-incident badge, read from the overlay's own file (header.service
# in overlay.json, which the Rust host's service.rs writes): Get-ChatqServiceStatus
# and chatdoctor's 'service status' line. The overlay is "alive" while its lock
# is held, and its file is one these checks write: no network, no host. Also
# used by the chatqlist and -ServiceStatus checks in overlay.ps1.
function Invoke-SvcOverlay([scriptblock]$Do, [switch]$NoLock) {
    $lk = if ($NoLock) { $null } else { [System.IO.File]::Open($script:ChatOverlayLockPath, 'OpenOrCreate', 'ReadWrite', 'None') }
    try { & $Do } finally { if ($lk) { $lk.Dispose() } }
}
function Set-SvcOverlayFile($Service) {
    # $Service $null: a snapshot without header.service, as an overlay that does not check writes it
    $hdr = [ordered]@{ liveHold = 0 }
    if ($null -ne $Service) { $hdr.service = $Service }
    $snap = [ordered]@{ schema = 1; at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); header = $hdr; rows = @() }
    [System.IO.File]::WriteAllText($script:ChatOverlayPath, (ConvertTo-Json $snap -Depth 8), $utf8)
}
function New-SvcProvider([string]$Provider, [string]$Page, [int]$AgeSec, $Components, $Incidents = @()) {
    # one of header.service's providers as service.rs (Reading::to_value) writes
    # it: provider 'Claude' or 'Codex', page the full URL, at epoch ms, status
    # the worst counted component's, worst its name (the first of equals,
    # Claude Code before the API), label that name - Codex's with 'Codex '
    # before it unless it starts so - and components [{name, status}]
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $rk = @{ operational = 0; under_maintenance = 1; degraded_performance = 2; partial_outage = 3; major_outage = 4 }
    $pick = $null
    foreach ($c in $Components) { if (-not $pick -or $rk[$c.status] -gt $rk[$pick.status] -or ($rk[$c.status] -eq $rk[$pick.status] -and $c.name -eq 'Claude Code')) { $pick = $c } }
    $label = if ($Provider -eq 'Codex' -and $pick.name -notlike 'codex*') { "Codex $($pick.name)" } else { $pick.name }
    [ordered]@{ provider = $Provider; page = $Page; label = $label; at = ($now - 1000 * $AgeSec); status = $pick.status; worst = $pick.name; components = @($Components); incidents = @($Incidents) }
}
function New-SvcState($Providers, [bool]$On = $true, $Why = $null, $CheckedAgoSec = 5) {
    $at = if ($null -ne $CheckedAgoSec) { [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() - 1000 * $CheckedAgoSec } else { $null }
    [ordered]@{ on = $On; checkedAt = $at; why = $Why; providers = @($Providers) }
}
$svWas = Read-TestFile $script:ChatOverlayPath
try {
    $svSinceMs = [DateTimeOffset]::UtcNow.AddMinutes(-47).ToUnixTimeMilliseconds()
    $svSinceTxt = [DateTimeOffset]::FromUnixTimeMilliseconds($svSinceMs).LocalDateTime.ToString('HH:mm')
    $svInc = [ordered]@{ name = 'Elevated errors on Claude Code'; status = 'investigating'; impact = 'major'; link = 'https://stspg.io/fx0example'; since = $svSinceMs }
    $svCc = @(@{ name = 'Claude Code'; status = 'partial_outage' }, @{ name = 'Claude API (api.anthropic.com)'; status = 'operational' })
    $svGot = [ordered]@{}
    # no overlay running: not watched, whatever the file says
    Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 10 $svCc @($svInc)))
    $svGot.none = Get-ChatqServiceStatus
    $svGot.noneDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
    Invoke-SvcOverlay {
        Set-SvcOverlayFile $null
        $svGot.nosvc = Get-ChatqServiceStatus
        Set-SvcOverlayFile ([ordered]@{})
        $svGot.empty = Get-ChatqServiceStatus
        Set-SvcOverlayFile (New-SvcState @() -On $false -CheckedAgoSec $null)
        $svGot.off = Get-ChatqServiceStatus
        $svGot.offDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        Set-SvcOverlayFile (New-SvcState @() -CheckedAgoSec $null)
        $svGot.unread = Get-ChatqServiceStatus
        $svGot.unreadDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        Set-SvcOverlayFile (New-SvcState @() -Why 'status.claude.com: HTTP 503')
        $svGot.fail = Get-ChatqServiceStatus
        $svGot.failDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 700 $svCc @($svInc)) -CheckedAgoSec 650)
        $svGot.old = Get-ChatqServiceStatus
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 @(@{ name = 'Claude Code'; status = 'operational' }, @{ name = 'Claude API (api.anthropic.com)'; status = 'operational' })))
        $svGot.ok = Get-ChatqServiceStatus
        $svGot.okDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 $svCc @($svInc)))
        $svGot.inc = Get-ChatqServiceStatus
        $svGot.incDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        # a reading 590 s old still counts, one 610 s old does not
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 590 $svCc @($svInc)))
        $svGot.s590 = Get-ChatqServiceStatus
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 610 $svCc @($svInc)) -CheckedAgoSec 5)
        $svGot.s610 = Get-ChatqServiceStatus
        # the worse of Claude Code and Claude API; a tie is Claude Code's
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 @(@{ name = 'Claude API (api.anthropic.com)'; status = 'major_outage' }, @{ name = 'Claude Code'; status = 'degraded_performance' })))
        $svGot.api = Get-ChatqServiceStatus
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 @(@{ name = 'Claude API (api.anthropic.com)'; status = 'partial_outage' }, @{ name = 'Claude Code'; status = 'partial_outage' })))
        $svGot.tie = Get-ChatqServiceStatus
        # a component in trouble with no incident: no title, the page is the link; two providers, two items
        Set-SvcOverlayFile (New-SvcState @(
                (New-SvcProvider 'Claude' 'https://status.claude.com' 5 @(@{ name = 'Claude Code'; status = 'operational' })),
                (New-SvcProvider 'Codex' 'https://status.openai.com' 5 @(@{ name = 'CLI'; status = 'partial_outage' }, @{ name = 'Codex API'; status = 'operational' }))))
        $svGot.cli = Get-ChatqServiceStatus
        # maintenance is dim and, for chatdoctor, nothing wrong; a status word nobody knows is no badge
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 @(@{ name = 'Claude Code'; status = 'under_maintenance' })))
        $svGot.maint = Get-ChatqServiceStatus
        $svGot.maintDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 @(@{ name = 'Claude Code'; status = 'on_fire' })))
        $svGot.word = Get-ChatqServiceStatus
        # a second incident is counted, the first is the one named; a link not https is the page
        $svInc2 = [ordered]@{ name = 'Another'; status = 'identified'; impact = 'minor'; link = 'http://x.example/y'; since = $svSinceMs }
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 $svCc @([ordered]@{ name = 'Elevated errors on Claude Code'; status = 'investigating'; impact = 'major'; link = 'http://x.example/z'; since = $svSinceMs }, $svInc2)))
        $svGot.two = Get-ChatqServiceStatus
        # one provider read and the other's page failed: the host keeps the fresh reading and says why of the
        # other (Poll::why), so Why is set beside a fresh one - an incident stays an incident, and all
        # operational is not "all"
        $svOkCc = @(@{ name = 'Claude Code'; status = 'operational' })
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 $svCc @($svInc)) -Why 'status.openai.com: HTTP 503')
        $svGot.failInc = Get-ChatqServiceStatus
        $svGot.failIncDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 $svOkCc) -Why 'status.openai.com: HTTP 503')
        $svGot.failOk = Get-ChatqServiceStatus
        $svGot.failOkDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        # the doctor of an overlay that is alive but writes no header.service, or an empty one
        Set-SvcOverlayFile $null
        $svGot.nosvcDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        Set-SvcOverlayFile ([ordered]@{})
        $svGot.emptyDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        # the last reading over 10 minutes old: unreadable, and the doctor warns; asked 3 minutes ago with
        # nothing shown (the host dropped its readings) is only unread; a reading from the future (the
        # clock set back) is not shown, as service.rs fresh() has it
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 700 $svCc @($svInc)) -CheckedAgoSec 650)
        $svGot.oldDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        Set-SvcOverlayFile (New-SvcState @() -CheckedAgoSec 180)
        $svGot.recent = Get-ChatqServiceStatus
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' -60 $svCc @($svInc)) -CheckedAgoSec 5)
        $svGot.future = Get-ChatqServiceStatus
        # two providers in trouble: one doctor line each, a Codex one with no incident has the page under it
        Set-SvcOverlayFile (New-SvcState @(
                (New-SvcProvider 'Claude' 'https://status.claude.com' 5 $svCc @($svInc)),
                (New-SvcProvider 'Codex' 'https://status.openai.com' 5 @(@{ name = 'CLI'; status = 'partial_outage' }, @{ name = 'Codex API'; status = 'operational' }))))
        $svGot.cliDoc = @(Get-ChatDoctorChecks | Where-Object { $_.Text -like 'service status*' })
        # what the host can leave empty: an incident with no since and no link has no "(since ...)" and the
        # page as its link; a provider with no label is named by its worst component
        $svBare = [ordered]@{ name = 'Elevated errors on Claude Code'; status = 'investigating'; impact = 'major'; link = ''; since = $null }
        Set-SvcOverlayFile (New-SvcState @(New-SvcProvider 'Claude' 'https://status.claude.com' 5 $svCc @($svBare)))
        $svGot.bare = Get-ChatqServiceStatus
        $svNoLabel = New-SvcProvider 'Claude' 'https://status.claude.com' 5 $svCc
        $svNoLabel.Remove('label')
        Set-SvcOverlayFile (New-SvcState @($svNoLabel))
        $svGot.nolabel = Get-ChatqServiceStatus
    }
}
finally { Restore-TestFile $script:ChatOverlayPath $svWas }
$svI = $svGot.inc.Items | Select-Object -First 1
Check 'service status: no overlay running, or one with no or an empty header.service, is not watched; header.service on false is off; nothing asked yet is unread; a failure with nothing fresh is unreadable, with its why; a reading over 10 minutes old is unreadable too' (
    $svGot.none.State -eq 'notwatched' -and $svGot.nosvc.State -eq 'notwatched' -and $svGot.empty.State -eq 'notwatched' -and $svGot.off.State -eq 'off' -and $svGot.unread.State -eq 'unread' -and
    $svGot.fail.State -eq 'unreadable' -and $svGot.fail.Why -eq 'status.claude.com: HTTP 503' -and $svGot.old.State -eq 'unreadable' -and $svGot.old.Why -like '*over 10 minutes*' -and $svGot.old.Items.Count -eq 0) (($svGot.Keys | ForEach-Object { "$_=$($svGot[$_].State)" }) -join ' ')
Check 'service status: all operational is ok with when it was checked; an incident is the component, its words, the title, since HH:mm and the link, tone warn' (
    $svGot.ok.State -eq 'ok' -and $svGot.ok.Items.Count -eq 0 -and $svGot.ok.CheckedAt -is [datetime] -and $svGot.inc.State -eq 'incident' -and $svGot.inc.Items.Count -eq 1 -and
    $svI.Provider -eq 'Claude' -and $svI.Component -eq 'Claude Code' -and $svI.Status -eq 'partial_outage' -and $svI.Tone -eq 'warn' -and $svI.Title -eq 'Elevated errors on Claude Code' -and
    $svI.Link -eq 'https://stspg.io/fx0example' -and $svI.Since.ToString('HH:mm') -eq $svSinceTxt -and
    $svI.Text -eq "Claude Code: partial outage - Elevated errors on Claude Code (since $svSinceTxt) $($script:ChatqDot) https://stspg.io/fx0example") $svI.Text
$svA = $svGot.api.Items | Select-Object -First 1
$svT = $svGot.tie.Items | Select-Object -First 1
$svC = @($svGot.cli.Items)
Check 'service status: the worse of Claude Code and Claude API, major outage the error tone, a tie Claude Code''s; a component in trouble with no incident has no title and the page as its link, a Codex one named by the host''s label; a reading 590 s old shows, one 610 s old does not' (
    $svA.Component -like 'Claude API*' -and $svA.Tone -eq 'error' -and $svA.Link -eq 'https://status.claude.com' -and $svT.Component -eq 'Claude Code' -and
    $svC.Count -eq 1 -and $svC[0].Provider -eq 'Codex' -and $svC[0].Component -eq 'Codex CLI' -and -not $svC[0].Title -and $svC[0].Text -eq "Codex CLI: partial outage $($script:ChatqDot) https://status.openai.com" -and
    $svGot.s590.State -eq 'incident' -and $svGot.s610.State -eq 'unread' -and $svGot.s610.Items.Count -eq 0) "$($svA.Text) / $($svT.Text) / $($svC.Text) / $($svGot.s590.State) $($svGot.s610.State)"
$svM = $svGot.maint.Items | Select-Object -First 1
$svTwo = $svGot.two.Items | Select-Object -First 1
Check 'service status: maintenance is a dim item, an unknown status word no badge, with two incidents the first is named, a link that is not https the page' (
    $svM.Tone -eq 'dim' -and $svM.Status -eq 'under_maintenance' -and $svGot.word.State -eq 'ok' -and $svGot.word.Items.Count -eq 0 -and
    $svTwo.Title -eq 'Elevated errors on Claude Code' -and $svTwo.Link -eq 'https://status.claude.com' -and $svTwo.Text -like "Claude Code: partial outage - Elevated errors on Claude Code (since $svSinceTxt) * https://status.claude.com") "$($svTwo.Text)"
$svD = { param($l) @($l | ForEach-Object { "$($_.Tag)|$($_.Text)|$($_.Hint)" }) -join ' ; ' }
Check 'chatdoctor: the service status line - not watched, off and not read yet are ok; could not be read is a warn that names the log; all operational is ok; an incident is a warn with the link under it; maintenance is ok' (
    $svGot.noneDoc.Count -eq 1 -and $svGot.noneDoc[0].Tag -eq 'ok' -and $svGot.noneDoc[0].Text -like 'service status: not watched*' -and
    $svGot.offDoc.Count -eq 1 -and $svGot.offDoc[0].Tag -eq 'ok' -and $svGot.offDoc[0].Text -like 'service status: off*cyberdeck -ServiceStatus on*' -and
    $svGot.unreadDoc.Count -eq 1 -and $svGot.unreadDoc[0].Tag -eq 'ok' -and $svGot.unreadDoc[0].Text -like 'service status: not read yet*' -and
    $svGot.failDoc.Count -eq 1 -and $svGot.failDoc[0].Tag -eq 'warn' -and $svGot.failDoc[0].Text -like 'service status: could not be read - status.claude.com: HTTP 503' -and $svGot.failDoc[0].Hint -like '*overlay.log*' -and
    $svGot.okDoc.Count -eq 1 -and $svGot.okDoc[0].Tag -eq 'ok' -and $svGot.okDoc[0].Text -like 'service status: all operational, checked ??:??' -and
    $svGot.incDoc.Count -eq 1 -and $svGot.incDoc[0].Tag -eq 'warn' -and $svGot.incDoc[0].Text -eq "service status: Claude Code: partial outage - Elevated errors on Claude Code (since $svSinceTxt)" -and $svGot.incDoc[0].Hint -eq 'https://stspg.io/fx0example' -and
    $svGot.maintDoc.Count -eq 1 -and $svGot.maintDoc[0].Tag -eq 'ok') "none $(& $svD $svGot.noneDoc) / off $(& $svD $svGot.offDoc) / unread $(& $svD $svGot.unreadDoc) / fail $(& $svD $svGot.failDoc) / ok $(& $svD $svGot.okDoc) / inc $(& $svD $svGot.incDoc) / maint $(& $svD $svGot.maintDoc)"
Check 'chatdoctor: an overlay that runs but writes no or an empty header.service is not watched; a reading over 10 minutes old is a warn that names the log' (
    $svGot.nosvcDoc.Count -eq 1 -and $svGot.nosvcDoc[0].Tag -eq 'ok' -and $svGot.nosvcDoc[0].Text -like 'service status: not watched*' -and
    $svGot.emptyDoc.Count -eq 1 -and $svGot.emptyDoc[0].Tag -eq 'ok' -and $svGot.emptyDoc[0].Text -like 'service status: not watched*' -and
    $svGot.oldDoc.Count -eq 1 -and $svGot.oldDoc[0].Tag -eq 'warn' -and $svGot.oldDoc[0].Text -eq 'service status: could not be read - the last reading is over 10 minutes old' -and $svGot.oldDoc[0].Hint -like '*overlay.log*') "nosvc $(& $svD $svGot.nosvcDoc) / empty $(& $svD $svGot.emptyDoc) / old $(& $svD $svGot.oldDoc)"
Check 'service status: asked 3 minutes ago with nothing shown and no why is unread, not "over 10 minutes old"; a reading from the future (clock set back) is not shown' (
    $svGot.recent.State -eq 'unread' -and -not $svGot.recent.Why -and $svGot.future.State -eq 'unread' -and $svGot.future.Items.Count -eq 0) "$($svGot.recent.State) $($svGot.recent.Why) / $($svGot.future.State)"
Check 'service status: a failed page beside a fresh reading never clears it - an incident stays an incident with the link under it; all operational then is a warn that says what was not read' (
    $svGot.failInc.State -eq 'incident' -and $svGot.failInc.Items.Count -eq 1 -and $svGot.failInc.Why -eq 'status.openai.com: HTTP 503' -and
    $svGot.failIncDoc.Count -eq 1 -and $svGot.failIncDoc[0].Tag -eq 'warn' -and $svGot.failIncDoc[0].Text -like 'service status: Claude Code: partial outage - *' -and $svGot.failIncDoc[0].Hint -eq 'https://stspg.io/fx0example' -and
    $svGot.failOk.State -eq 'ok' -and $svGot.failOkDoc.Count -eq 1 -and $svGot.failOkDoc[0].Tag -eq 'warn' -and
    $svGot.failOkDoc[0].Text -eq 'service status: all operational for what was read, but status.openai.com: HTTP 503' -and $svGot.failOkDoc[0].Hint -like '*overlay.log*') "inc $(& $svD $svGot.failIncDoc) / ok $(& $svD $svGot.failOkDoc)"
Check 'chatdoctor: two providers in trouble are a line each; one with no incident has its page under it' (
    $svGot.cliDoc.Count -eq 2 -and $svGot.cliDoc[0].Text -like 'service status: Claude Code: partial outage - *' -and
    $svGot.cliDoc[1].Tag -eq 'warn' -and $svGot.cliDoc[1].Text -eq 'service status: Codex CLI: partial outage' -and $svGot.cliDoc[1].Hint -eq 'https://status.openai.com') "cli $(& $svD $svGot.cliDoc)"
$svB = $svGot.bare.Items | Select-Object -First 1
$svNl = $svGot.nolabel.Items | Select-Object -First 1
Check 'service status: an incident with no since and no link has no "(since ...)" and the page as its link; a provider with no label is named by its worst component' (
    $svB.Since -eq $null -and $svB.Link -eq 'https://status.claude.com' -and $svB.Text -eq "Claude Code: partial outage - Elevated errors on Claude Code $($script:ChatqDot) https://status.claude.com" -and
    $svNl.Component -eq 'Claude Code' -and $svNl.Text -eq "Claude Code: partial outage $($script:ChatqDot) https://status.claude.com") "$($svB.Text) / $($svNl.Text)"

# chatdigest: what each chat did since a time. Chats of three ages in projDg
# and one in another project; the queue's lines are written to jobs.log in its
# own format, and put back as they were.
$dgProj = Join-Path $work 'projDg'
$dgOther = Join-Path $work 'projDgOther'
foreach ($d in $dgProj, $dgOther) { $null = New-Item -ItemType Directory -Path $d -Force }
$idDgA = 'dd000001-0000-4000-8000-00000000000a'
$idDgB = 'dd000002-0000-4000-8000-00000000000b'
$idDgC = 'dd000003-0000-4000-8000-00000000000c'
$idDgX = 'dd000004-0000-4000-8000-00000000000d'
$null = New-FakeChat $dgProj $idDgA 'Digest alpha' 0.5 @('first thing', 'add the retry to the uploader')
$null = New-FakeChat $dgProj $idDgB 'Digest beta' 3 @('older ask')
$null = New-FakeChat $dgProj $idDgC 'Digest gamma' 30 @('much older ask')
$null = New-FakeChat $dgOther $idDgX 'Digest other project' 1 @('elsewhere')
$dgLog = Join-Path $script:ChatqLogDir 'jobs.log'
$dgWas = Read-TestFile $dgLog
$dgNow = Get-Date   # one clock for the log lines and for what they should print
$dgT = { param($m) $dgNow.AddMinutes(-$m).ToString('o') }
$dgAt = { param($m) $d = $dgNow.AddMinutes(-$m); if ($d.Date -eq (Get-Date).Date) { $d.ToString('HH:mm') } else { $d.ToString('MM-dd HH:mm') } }
$dgDot = [string][char]0xB7
New-Item -ItemType Directory -Path $script:ChatqLogDir -Force | Out-Null
[System.IO.File]::AppendAllText($dgLog, (@(
            "$(& $dgT 2400)  #7 done - finished $dgDot Digest beta"      # 40 h ago: out of a 12h window
            "$(& $dgT 40)  #12 queued (prompt) $dgDot Digest alpha"
            "$(& $dgT 30)  #12 running - attempt 1 $dgDot Digest alpha"
            "$(& $dgT 28)  #12 queued - limited mid-run, continues at 14:00 $dgDot Digest alpha"   # a requeue: the same job, not a second
            "$(& $dgT 25)  #12 running - attempt 2 $dgDot Digest alpha"
            "$(& $dgT 20)  #12 done - finished $dgDot Digest alpha"
            "$(& $dgT 10)  #13 queued (prompt) $dgDot Digest alpha"
            "$(& $dgT 5)  #13 failed - limit $dgDot Digest alpha"
            "$(& $dgT 120)  #14 done - finished $dgDot Digest beta"
            "$(& $dgT 15)  #99 +2 files $dgDot Digest alpha"                # not a state: passed over
        ) -join "`n") + "`n", $utf8)
Push-Location -LiteralPath $dgProj
try {
    $dg12 = chatdigest -Since 12h *>&1 | Out-String -Width 300
    $dg2d = chatdigest -Since 2d *>&1 | Out-String -Width 300
    $dgBad = @('soon', '0', '0h', '-5h', '') | ForEach-Object { chatdigest -Since $_ *>&1 | Out-String -Width 300 }
    $dgAll = Get-ChatDigest -Since (Get-Date).AddHours(-12) -AllProjects -Max 200
    $dgRows = Get-ChatDigest -Since (Get-Date).AddHours(-12) -Max 200 -Live @(
        [pscustomobject]@{ SessionId = $idDgA; Status = 'busy' }, [pscustomobject]@{ SessionId = $idDgB; Status = 'waiting' })
    $dgOne = Get-ChatDigest -Since (Get-Date).AddHours(-12) -Max 1 -Live @()
}
finally { Pop-Location; Restore-TestFile $dgLog $dgWas }
Check 'chatdigest -Since 12h: this project, the two recent chats newest first, the older one and the other project left out' (
    $dg12 -match "(?m)^  since \S+( \S+)?  $dgDot  2 chats\s*$" -and $dg12.IndexOf('Digest alpha') -ge 0 -and $dg12.IndexOf('Digest alpha') -lt $dg12.IndexOf('Digest beta') -and
    $dg12 -notlike '*Digest gamma*' -and $dg12 -notlike '*Digest other project*') $dg12
Check 'chatdigest: each chat shows its project folder, its age and the last prompt typed' (
    $dg12 -match '(?m)^  \d+m\s+projDg\s+Digest alpha\s+idle\s*$' -and $dg12 -match '(?m)^  3h\s+projDg\s+Digest beta\s+idle\s*$' -and
    $dg12 -match '(?m)^        last prompt: add the retry to the uploader\s*$' -and $dg12 -match '(?m)^        last prompt: older ask\s*$') $dg12
Check 'chatdigest: a queue line from jobs.log - the last state of each job since then, a failure with its reason - and none for a chat it did not send to' (
    $dg12 -match "(?m)^        queue: #12 done $([regex]::Escape((& $dgAt 20))), #13 failed $([regex]::Escape((& $dgAt 5))) \(limit\)\s*$" -and
    $dg12 -match "(?m)^        queue: #14 done $([regex]::Escape((& $dgAt 120)))\s*$" -and $dg12 -notlike '*#7 *' -and $dg12 -notlike '*#99*' -and
    ([regex]::Matches($dg12, 'queue:')).Count -eq 2) $dg12
Check 'chatdigest -Since 2d takes the 30 h chat in, and the header says how many' ($dg2d -match "(?m)^  since \S+( \S+)?  $dgDot  3 chats\s*$" -and $dg2d -like '*Digest gamma*') $dg2d
Check 'chatdigest refuses a -Since that is 0, garbage, backwards or empty, in one line and lists nothing' (
    @($dgBad | Where-Object { $_ -match "^\s*-Since '[^']*': use 1d, 12h, 90m or a time like 09:00\s*$" }).Count -eq 5 -and
    @($dgBad | Where-Object { $_ -like '*since *chat*' -or $_ -like '*Digest*' }).Count -eq 0) ($dgBad -join '|')
Check 'chatdigest -AllProjects widens it to the other project too' (
    @($dgAll.Items | Where-Object { $_.Id -eq $idDgX -and $_.Leaf -eq 'projDgOther' }).Count -eq 1 -and $dgAll.Total -gt @($dgRows.Items).Count) "$($dgAll.Total) / $(@($dgRows.Items).Count)"
Check 'chatdigest: working, waits on you or idle from the live sessions, and -Max cuts the detail but not the count' (
    ($dgRows.Items | Where-Object { $_.Id -eq $idDgA }).State -eq 'working' -and ($dgRows.Items | Where-Object { $_.Id -eq $idDgB }).State -eq 'waits on you' -and
    $dgOne.Total -eq 2 -and @($dgOne.Items).Count -eq 1 -and $dgOne.Items[0].Id -eq $idDgA) "$($dgOne.Total)"
$dgTab = { param($s) @((TabExpansion2 -inputScript $s -cursorColumn $s.Length).CompletionMatches | ForEach-Object CompletionText) }
Check 'chatdigest is on the cheat sheet, has help, completes -Provider and -AllProjects, and the lazy shell has a stand-in for it' (
    (chat *>&1 | Out-String -Width 300).Contains('chatdigest [-Since 12h]') -and (Get-Help chatdigest).Synopsis -like 'What each chat did*' -and
    (@(& $dgTab 'chatdigest -Provider co') -join ',') -eq 'copilot,codex,copilotcli' -and (@(& $dgTab 'chatdigest -All') -join ',') -eq '-AllProjects' -and
    'chatdigest' -in $script:ChatShellCommands) ''

function Get-AlertCount([string]$Like) {
    $f = Join-Path $script:ChatqLogDir 'alerts.log'
    if (-not (Test-Path -LiteralPath $f)) { return 0 }
    @([System.IO.File]::ReadAllLines($f, $utf8) | Where-Object { $_ -like $Like }).Count
}

# chatprompts and chatq -Use: prompts saved by name (data/prompts.json)
Section 'saved prompts'
$spPath = Join-Path $script:ChatqData 'prompts.json'
$spOld = Read-TestFile $spPath
Remove-Item -LiteralPath $spPath -Force -EA SilentlyContinue
$spOut = { param([scriptblock]$Do) (& $Do 6>&1 | Out-String -Width 400) }
$spEmpty = & $spOut { chatprompts }
Check 'chatprompts with none saved says how to save one' ($spEmpty -like '*no saved prompts*chatprompts -Save*') $spEmpty
$spSay = & $spOut { chatprompts -Save Review 'Review the diff' 'and list the faults' }
$spStore = Read-ChatqJson $spPath
Check 'chatprompts -Save keeps the name as typed, the text and an iso date, and says saved' (
    $spSay -like "*saved 'Review'*chatq -Use Review*" -and $spStore.Review.text -ceq 'Review the diff and list the faults' -and $spStore.Review.saved -and (ConvertTo-ChatqDate $spStore.Review.saved)) "$spSay $($spStore | ConvertTo-Json)"
$spSay2 = & $spOut { chatprompts -Save REVIEW 'Second try' }
$spStore = Read-ChatqJson $spPath
Check 'saving again by another case overwrites, says so, and leaves one entry named as last typed' (
    $spSay2 -like "*overwrote 'REVIEW'*" -and @($spStore.PSObject.Properties).Count -eq 1 -and $spStore.REVIEW.text -eq 'Second try') "$spSay2"
$null = & $spOut { chatprompts -Save 'standup.2-x_y' "first line`nsecond line" }
$spBad = foreach ($n in '', 'a b', 'x/y', ('n' * 41), ('caf' + [char]0xE9)) { & $spOut { chatprompts -Save $n 'x' } }
Check 'a bad name (empty, space, slash, 41 long, non-ASCII) is refused in one line and saves nothing' (
    @($spBad | Where-Object { $_ -like '*is not a name*nothing changed*' }).Count -eq 5 -and
    @($spBad | ForEach-Object { @($_ -split "`n" | Where-Object { $_.Trim() }).Count } | Where-Object { $_ -ne 1 }).Count -eq 0 -and
    @((Read-ChatqJson $spPath).PSObject.Properties).Count -eq 2) ($spBad -join ' | ')
$spList = & $spOut { chatprompts }
Check 'the list holds the name, the first line only, and the day saved' (
    $spList -match 'REVIEW\s+Second try\s+\d{4}-\d\d-\d\d' -and $spList -match 'standup\.2-x_y\s+first line\s+\d{4}-\d\d-\d\d' -and $spList -notlike '*second line*') $spList
$spOne = & $spOut { chatprompts standup.2-X_y }
Check 'chatprompts <name> prints the whole text, the name matched case-blind' ($spOne -like '*first line*second line*') $spOne
$spMiss = & $spOut { chatprompts nope }
Check 'an unknown name says so' ($spMiss -like "*no saved prompt 'nope'*") $spMiss

# the editor, as chatq's: a CHATQ_EDITOR command that writes the file it is given
$spEd = Join-Path $sb 'sp-editor.cmd'
[System.IO.File]::WriteAllText($spEd, "@echo off`r`necho written in the editor> %1`r`n", $utf8)
$spEnv = $env:CHATQ_EDITOR
$env:CHATQ_EDITOR = $spEd
try { $spEdSay = & $spOut { chatprompts -Save edited } } finally { $env:CHATQ_EDITOR = $spEnv }
Check '-Save with no text opens the editor, saves what it wrote, and leaves no file in data/' (
    $spEdSay -like "*saved 'edited'*" -and (Find-ChatqSavedPrompt 'edited').Text -eq 'written in the editor' -and -not @(Get-ChildItem -LiteralPath $script:ChatqData -Filter 'prompt-*.md' -EA SilentlyContinue)) $spEdSay
$spEd2 = Join-Path $sb 'sp-editor-empty.cmd'
[System.IO.File]::WriteAllText($spEd2, "@echo off`r`ntype nul> %1`r`n", $utf8)
$env:CHATQ_EDITOR = $spEd2
try { $spEdEmpty = & $spOut { chatprompts -Save blank } } finally { $env:CHATQ_EDITOR = $spEnv }
Check 'an empty editor saves nothing' ($spEdEmpty -like '*nothing saved*' -and -not (Find-ChatqSavedPrompt 'blank')) $spEdEmpty
$null = & $spOut { chatprompts -Remove edited }

# chatq -Use
$spHad = { $h = @{}; foreach ($x in @(Get-ChatqJobs)) { $h[[string]$x.id] = $true }; $h }
$spNew = { param($had) @(Get-ChatqJobs | Where-Object { -not $had[[string]$_.id] })[-1] }
$h0 = & $spHad
$null = Lock-Queue { chatq 'card redesign' -Use review *> $null }
$spJ = & $spNew $h0
Check 'chatq -Use queues the saved text as the prompt, and a plain job has no use' ($spJ -and (Read-ChatqPrompt $spJ) -eq 'Second try' -and $null -eq $spJ.use -and $null -eq $spJ.every) "$($spJ.promptFile)"
$null = & $spOut { chatprompts -Save review 'Third try' }
Check 'saving the prompt again changes no job already queued' ((Read-ChatqPrompt (Find-ChatqJob $spJ.id)) -eq 'Second try')
$spCnt = @(Get-ChatqJobs).Count
$spBoth = Lock-Queue { chatq 'card redesign' -Use review -Prompt 'x' 6>&1 | Out-String -Width 400 }
$spUnk = Lock-Queue { chatq 'card redesign' -Use nosuch 6>&1 | Out-String -Width 400 }
$spBadUse = Lock-Queue { chatq 'card redesign' -Use 'a b' 6>&1 | Out-String -Width 400 }
Check '-Use with -Prompt, or an unknown name, is refused in one line naming chatprompts; nothing queued' (
    $spBoth -like '*-Use is the prompt - not with -Prompt; nothing queued*' -and $spUnk -like "*no saved prompt 'nosuch' - chatprompts lists them; nothing queued*" -and
    $spBadUse -like "*no saved prompt 'a b'*" -and @(Get-ChatqJobs).Count -eq $spCnt) "$spBoth / $spUnk"
$spDir = Join-Path $sb 'sp-newdir'
$null = New-Item -ItemType Directory -Path $spDir -Force
$h0 = & $spHad
$spNewSay = Lock-Queue { chatq -New $spDir 'Used new' -Use review 6>&1 | Out-String -Width 400 }
$spNj = & $spNew $h0
Check 'chatq -New takes -Use too' ($spNj -and (Read-ChatqPrompt $spNj) -eq 'Third try') $spNewSay
$h0 = & $spHad
$null = Lock-Queue { chatq 'card redesign' -Use review -In 2h *> $null }
$spIn = & $spNew $h0
Check 'chatq -Use works with -In' ($spIn -and (Read-ChatqPrompt $spIn) -eq 'Third try' -and $spIn.notBefore) ''

# a -Every series follows the saved prompt while it exists
$h0 = & $spHad
$null = Lock-Queue { chatq 'card redesign' -Use review -Every 'daily 09:00' *> $null }
$spE1 = & $spNew $h0
Check 'chatq -Use -Every stores the name on the job' ($spE1 -and $spE1.use -eq 'review' -and $spE1.every -eq 'daily 09:00' -and (Read-ChatqPrompt $spE1) -eq 'Third try') "$($spE1.use)"
$null = & $spOut { chatprompts -Save review 'Fourth try' }
$h0 = & $spHad
Complete-ChatqJob (Find-ChatqJob $spE1.id) 'done' ([pscustomobject]@{ kind = 'done' }) 'finished'
$spE2 = & $spNew $h0
Check 'the repeat takes the saved prompt as it is now, and carries the name on' ($spE2 -and (Read-ChatqPrompt $spE2) -eq 'Fourth try' -and $spE2.use -eq 'review' -and $spE2.every -eq 'daily 09:00') "$($spE2.use)"
$null = & $spOut { chatprompts -Remove REVIEW }
$h0 = & $spHad
Complete-ChatqJob (Find-ChatqJob $spE2.id) 'done' ([pscustomobject]@{ kind = 'done' }) 'finished'
$spE3 = & $spNew $h0
Check 'once the saved prompt is removed the repeat falls back to the job''s own text' ($spE3 -and (Read-ChatqPrompt $spE3) -eq 'Fourth try' -and $spE3.use -eq 'review') ''
Check 'a second chatprompts -Remove of it finds nothing' (-not (Find-ChatqSavedPrompt 'review') -and (& $spOut { chatprompts -Remove review }) -like "*no saved prompt 'review'*") ''

# a hand-edited entry with blank text is skipped, not a crash in the list; extra words are refused
[System.IO.File]::WriteAllText($spPath, '{"blank":{"text":"   ","saved":"2026-01-01T00:00:00Z"},"ok":{"text":"fine","saved":"2026-01-01T00:00:00Z"}}', $utf8)
$spWs = & $spOut { chatprompts }
Check 'a blank-text entry in prompts.json is left out of the list without an error' ($spWs -match 'ok\s+fine' -and $spWs -notlike '*blank*' -and $spWs -notlike '*cannot*') $spWs
$spMany = & $spOut { chatprompts -Remove ok extra words }
$spMany2 = & $spOut { chatprompts ok extra }
Check 'extra words without -Save are refused in one line and nothing is removed' (
    $spMany -like '*one name at a time*nothing changed*' -and $spMany2 -like '*one name at a time*' -and (Find-ChatqSavedPrompt 'ok')) "$spMany $spMany2"
$null = & $spOut { chatprompts -Remove ok }
foreach ($x in @(Get-ChatqJobs | Where-Object { $_.id -in @($spJ.id, $spNj.id, $spIn.id, $spE1.id, $spE2.id, $spE3.id) })) { $null = Remove-ChatqJob $x 'test' }

# help, cheat sheet, completion, lazy shell
$spTab = { param($s) @((TabExpansion2 -inputScript $s -cursorColumn $s.Length).CompletionMatches | ForEach-Object CompletionText) }
$null = & $spOut { chatprompts -Save alpha-one 'a' }
$null = & $spOut { chatprompts -Save alpha-two 'b' }
$null = & $spOut { chatprompts -Save beta 'c' }
Check 'chatprompts is on the cheat sheet, has help, and a lazy shell stands in for it' (
    (chat *>&1 | Out-String -Width 300).Contains('chatprompts [-Save n t]') -and (Get-Help chatprompts).Synopsis -like 'Saved prompts*' -and 'chatprompts' -in $script:ChatShellCommands -and
    (Get-Help chatq -Parameter Use)) ''
Check 'Tab completes -Use and -Remove names' (
    (@(& $spTab 'chatq x -Use alpha') -join ',') -eq 'alpha-one,alpha-two' -and (@(& $spTab 'chatprompts -Remove be') -join ',') -eq 'beta') ((& $spTab 'chatq x -Use alpha') -join ',')
foreach ($n in 'alpha-one', 'alpha-two', 'beta', 'standup.2-x_y') { $null = & $spOut { chatprompts -Remove $n } }
Restore-TestFile $spPath $spOld


# The frozen oracles (tests/vectors/oracle/): the WPF console's and the
# WPF panel's pure functions that the vector generators call, as v1.5.7
# shipped them. No part loads them and no part defines one again, and a
# generator (or the console loopback, which takes its functions from them by
# AST) calls no "-Chat" function that is in none of a part, an oracle or its
# own file: so overlay-console, jobs-create and overlay-panel reproduce from
# the fixtures alone, the WPF console and overlay sources being gone.
$orDefs = @{}
foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $root 'tests\vectors\oracle') -Filter '*.ps1')) {
    $a = [System.Management.Automation.Language.Parser]::ParseFile($f.FullName, [ref]$null, [ref]$null)
    foreach ($d in $a.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) { $orDefs[$d.Name] = $f.Name }
}
$orClash = @($orDefs.Keys | Where-Object { $gtDefs.ContainsKey($_) } | Sort-Object)
$orMiss = @(@(foreach ($g in 'tests\vectors\jobs-create.ps1', 'tests\vectors\overlay-console.ps1', 'tests\vectors\overlay-panel.ps1', 'tests\m9\console-loopback.ps1') {
        $a = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root $g), [ref]$null, [ref]$null)
        $own = @{}
        foreach ($d in $a.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) { $own[$d.Name] = 1 }
        foreach ($c in $a.FindAll({ param($n) $n -is [System.Management.Automation.Language.CommandAst] }, $true)) {
            $n = $c.GetCommandName()
            if ($n -and $n -match '^[A-Za-z]+-Chat' -and -not $orDefs.ContainsKey($n) -and -not $gtDefs.ContainsKey($n) -and -not $own.ContainsKey($n)) { "$g>$n" }
        }
    }) | Sort-Object -Unique)
Check 'the frozen oracles define what the vector generators and the loopback call, and no part defines one again' (
    $orDefs.Count -ge 30 -and $orClash.Count -eq 0 -and $orMiss.Count -eq 0 -and
    (@(Get-ChildItem -LiteralPath (Join-Path $root 'tests\vectors\oracle') -Filter '*.ps1').Count) -eq 2) "defined $($orDefs.Count); in a part too [$($orClash -join ',')]; called, defined nowhere [$($orMiss -join ',')]"
