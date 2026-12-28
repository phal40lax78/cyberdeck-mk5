# Cyberdeck Mk.5, src/commands.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region commands --------------------------------------------------------------

function New-ChatqSeq {
    # One past the highest number taken. A number is taken by a job's .json,
    # and by a prompt file in data/queue named for it: a job has that file
    # before its .json - for as long as a chatq editor tab stays open, or its
    # files take to copy - and a number counted from the .json alone went to
    # two jobs, which then shared the one prompt file. Read afresh each time,
    # never from a list read earlier: another process may have queued since.
    # Only open jobs count - the states the lists show - so numbering starts
    # at #1 again once nothing is open; a done job keeps its old number, and
    # Find-ChatqJob prefers the open job when two share one. A prompt file
    # counts while no job's .json claims it (a slot still being filled).
    # A failed job counts for 12 h after it ended, as long as the phone's
    # board shows it: one from weeks ago, in no list, held the numbers past
    # #20 with the queue empty to the eye.
    $max = 0
    $claimed = @{}
    $failedSince = (Get-Date).AddHours(-12)
    foreach ($j in @(Get-ChatqJobs)) {
        $pf = [string](Get-ChatField $j 'promptFile')
        if ($pf) { $claimed[$pf] = $true }
        $open = $j.state -in 'queued', 'running', 'needs-input' -or ($j.state -eq 'failed' -and (ConvertTo-ChatqDate (Get-ChatField $j 'endedAt')) -gt $failedSince)
        if ($open -and [int]$j.seq -gt $max) { $max = [int]$j.seq }
    }
    foreach ($f in @(Get-ChildItem -LiteralPath $script:ChatqQueueDir -Filter '#*' -File -EA SilentlyContinue)) {
        if (-not $claimed[$f.Name] -and $f.Name -match '^#(\d{1,9}) ' -and [int]$Matches[1] -gt $max) { $max = [int]$Matches[1] }
    }
    return $max + 1
}

function Get-ChatqPromptFileName {
    # '#<n> <title>.md', a prompt file's name in data/queue. A done job keeps
    # its file and not its number, so a new job of the same chat can meet its
    # own name there: it is '#1 <title> (2).md' then, (3) and so on, and the
    # number stays. -Own is a slot's file about to be renamed, which is no
    # one else's.
    param([int]$Seq, [string]$Name, [string]$Own)
    $base = "#$Seq $(Get-ChatqSafeName $Name)"
    $file = "$base.md"
    for ($n = 2; $file -ne $Own -and (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir $file)); $n++) { $file = "$base ($n).md" }
    return $file
}

function ConvertFrom-ChatqWhen {
    # -At 13:00 (today, or tomorrow once that has passed) / -In 90m, 2h, 1d
    param([string]$At, [string]$In)
    if ($In) {
        if ($In -match '^\s*(\d+(?:\.\d+)?)\s*(m|min|h|hr|d)?\s*$') {
            $n = [double]$Matches[1]
            switch -Wildcard ($Matches[2]) {
                'd' { return (Get-Date).AddDays($n) }
                'h*' { return (Get-Date).AddHours($n) }
                default { return (Get-Date).AddMinutes($n) }
            }
        }
        throw "-In '$In': use 90m, 2h or 1d"
    }
    if ($At) {
        $d = [datetime]::MinValue
        if (-not [datetime]::TryParse($At, [ref]$d)) { throw "-At '$At': use a time like 13:00" }
        if ($At -notmatch '\d{4}|/' -and $d -lt (Get-Date)) { $d = $d.AddDays(1) }
        return $d
    }
    return $null
}

function ConvertFrom-ChatqEvery {
    # -Every's schedule, case-blind: 2h / 90m (15 minutes or more), daily
    # 09:00, weekdays 09:00 (Mon-Fri), mon,thu 09:00 (three-letter days).
    # Times are local. Returns @{ Text; Minutes; Days; Time }: Text is the
    # schedule as stored (normalised), Minutes an interval's length, Days
    # (DayOfWeek numbers) and Time (a TimeSpan) the rest. Throws the line
    # chatq prints. Pure.
    param([string]$Text)
    $use = "-Every '$Text': use 2h or 90m (15 minutes or more), daily 09:00, weekdays 09:00 or mon,thu 09:00"
    $s = ([string]$Text).Trim().ToLower()
    if ($s -match '^(\d{1,4})\s*(m|h)$') {
        $n = [int]$Matches[1]
        $unit = $Matches[2]
        $min = if ($unit -eq 'h') { $n * 60 } else { $n }
        if ($min -lt 15) { throw "-Every '$Text': 15 minutes is the shortest" }
        return [pscustomobject]@{ Text = "$n$unit"; Minutes = $min; Days = $null; Time = $null }
    }
    if ($s -notmatch '^(daily|weekdays|[a-z]{3}(?:\s*,\s*[a-z]{3})*)\s+(\d{1,2}):(\d{2})$') { throw $use }
    $what = $Matches[1]
    $h = [int]$Matches[2]
    $m = [int]$Matches[3]
    if ($h -gt 23 -or $m -gt 59) { throw $use }
    $names = 'sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat'
    if ($what -eq 'daily') { $days = 0..6; $label = 'daily' }
    elseif ($what -eq 'weekdays') { $days = 1..5; $label = 'weekdays' }
    else {
        $days = @($what -split '\s*,\s*' | ForEach-Object { [array]::IndexOf($names, $_) } | Select-Object -Unique)
        if ($days -contains -1) { throw $use }
        # Monday first, each once
        $days = @($days | Sort-Object { ([int]$_ + 6) % 7 })
        $label = ($days | ForEach-Object { $names[$_] }) -join ','
    }
    [pscustomobject]@{ Text = ('{0} {1:00}:{2:00}' -f $label, $h, $m); Minutes = $null; Days = [int[]]$days; Time = [timespan]::new($h, $m, 0) }
}

function Get-ChatqEveryNext {
    # The first time the schedule falls after $After: an interval adds its
    # length, the others take the next listed day's time on the local clock,
    # so a clock change moves nothing in the schedule. Pure.
    param($Every, [datetime]$After)
    if ($Every.Minutes) { return $After.AddMinutes($Every.Minutes) }
    for ($d = 0; $d -le 7; $d++) {
        $at = $After.Date.AddDays($d).Add($Every.Time)
        if ($at -gt $After -and [int]$at.DayOfWeek -in $Every.Days) { return $at }
    }
}

function Add-ChatqRepeat {
    <#
    A job with an 'every' has ended (Complete-ChatqJob, done or failed): the
    next copy goes in the queue - the same chat, the prompt as its file
    reads now (or, for a job queued with chatq -Use, the saved prompt as it
    is now while it still exists), mode, model and config dir - for the
    schedule's next time after now, or after the job's own notBefore when
    that is later. A run
    that came late (the PC slept) so queues one copy for the next slot, never
    one per slot missed. A cancelled run ends the series, and so does a chat
    that is gone; chatqrm on the waiting copy does too. The ended job keeps
    the id of the copy it made (repeatNext), so one run again by chatqrun
    does not start a second series while that copy is still open.
    #>
    param($Job, [string]$Why)
    $text = [string](Get-ChatField $Job 'every')
    if (-not $text -or $Job.state -notin 'done', 'failed') { return }
    if ($Why -like 'cancelled*' -or [string](Get-ChatField (Get-ChatField $Job 'result') 'reason') -like 'cancelled*') { return }
    $prior = [string](Get-ChatField $Job 'repeatNext')
    if ($prior) {
        $p = Find-ChatqJob $prior -Exact
        if ($p -and $p.state -in 'queued', 'running', 'needs-input') { return }
    }
    # an older run of the series, run again by chatqrun after a newer copy was
    # made, has no repeatNext of its own: an open job of the same chat and
    # schedule is that series still going
    $open = @(Get-ChatqJobs | Where-Object {
            $_.id -ne $Job.id -and $_.state -in 'queued', 'running', 'needs-input' -and
            [string]$_.sessionId -eq [string]$Job.sessionId -and [string]$_.provider -eq [string]$Job.provider -and
            [string](Get-ChatField $_ 'every') -eq $text })
    if ($open.Count) { return }
    $say = { param($t) Write-ChatqJobLog "#$($Job.seq) repeats: $t $($script:ChatqDot) $($Job.title)" }
    try {
        $every = ConvertFrom-ChatqEvery $text
        $row = Get-ChatqRowById ([string]$Job.sessionId) ([string]$Job.provider) ([string](Get-ChatField $Job 'path')) ([string](Get-ChatField $Job 'cwd'))
        $prompt = if ($row) { Read-ChatqPrompt $Job } else { $null }
        # a series made with chatq -Use follows the saved prompt, while it is there
        $use = [string](Get-ChatField $Job 'use')
        $saved = if ($use) { Find-ChatqSavedPrompt $use }
        if ($saved) { $prompt = $saved.Text }
        if (-not $row -or -not $prompt) { & $say 'not queued - its chat or its prompt is gone'; return }
        $from = Get-Date
        $nb = ConvertTo-ChatqDate (Get-ChatField $Job 'notBefore')
        if ($nb -and $nb -gt $from) { $from = $nb }
        # run early from the console's When (Set-ChatqJobWhen): a schedule by
        # the clock counts from the slot it left, or that slot sends it again;
        # an interval counts from now
        $slot = if (-not $every.Minutes) { ConvertTo-ChatqDate (Get-ChatField $Job 'repeatFrom') }
        if ($slot -and $slot -gt $from) { $from = $slot }
        $next = Get-ChatqEveryNext $every $from
        $rset = @{ every = $every.Text }
        if ($use) { $rset.use = $use }
        # a series for spare quota stays one (chatq -WhenSpare)
        $spareMin = Get-ChatqSpareMinutes $Job
        if ($spareMin) { $rset.whenSpare = $spareMin }
        $made = New-ChatqJob -Row $row -Prompt $prompt -Mode ([string](Get-ChatField $Job 'mode')) -Model ([string](Get-ChatField $Job 'runModel')) `
            -NotBefore $next -Typed ([string](Get-ChatField $Job 'typed')) -Rule 'repeat' -JobHome ([string](Get-ChatField $Job 'home')) `
            -Set $rset -LogNote "repeat of #$($Job.seq)"
        if ($made.Error) { & $say "not queued - $($made.Error)"; return }
        Set-ChatqProp $Job 'repeatNext' ([string]$made.Job.id)
        [void](Save-ChatqJob $Job -Existing)
        & $say "queued #$($made.Job.seq) for $(Format-ChatqClockTime $next)"
    }
    catch { & $say "not queued - $($_.Exception.Message)" }
}

function Add-ChatqRepeatOwed {
    # The next copies a chatqd that died owed: it notes one before it writes
    # a repeating job's end (repeat::owe, data/native/repeat-<id>.json). None
    # for a job whose repeatNext has changed since: its copy was made after
    # all, and may have been removed to end the series.
    $dir = Split-Path -Parent (Get-ChatqNativeFile 'x')
    if (-not (Test-Path -LiteralPath $dir)) { return }
    foreach ($f in @(Get-ChildItem -LiteralPath $dir -Filter 'repeat-*.json' -File)) {
        $note = try { [System.IO.File]::ReadAllText($f.FullName) | ConvertFrom-Json } catch { $null }
        $job = Find-ChatqJob ($f.BaseName.Substring(7)) -Exact
        if ($job -and [string](Get-ChatField $job 'repeatNext') -eq [string](Get-ChatField $note 'next')) {
            Add-ChatqRepeat $job ([string](Get-ChatField $note 'why'))
        }
        Remove-Item -LiteralPath $f.FullName -Force -EA SilentlyContinue
    }
}

function Invoke-ChatqEditor {
    # code --wait first: in VS Code's terminal it opens a tab in this window and
    # returns when the tab is closed. $CHATQ_EDITOR overrides the choice.
    param([string]$Path, [switch]$NoWait)
    $spec = if ($env:CHATQ_EDITOR) { $env:CHATQ_EDITOR }
    elseif (Get-Command code -EA SilentlyContinue) { 'code --wait' }
    elseif ($env:VISUAL) { $env:VISUAL }
    elseif ($env:EDITOR) { $env:EDITOR }
    elseif ($script:ChatqIsWindows) { 'notepad' }
    else { 'nano' }
    $parts = @($spec -split '\s+' | Where-Object { $_ })
    $exe = $parts[0]
    $rest = @($parts | Select-Object -Skip 1)
    if ($NoWait) { $rest = @($rest | Where-Object { $_ -notin '--wait', '-w' }) }
    if ($exe -match '^notepad(\.exe)?$') {
        $p = Start-Process -FilePath 'notepad.exe' -ArgumentList "`"$Path`"" -PassThru
        if (-not $NoWait) { $p.WaitForExit() }
        return
    }
    & $exe @rest $Path
}

function Get-ChatqJobInfo {
    # what the run needs to know about the chat: where it ran, in which mode.
    # A Codex chat's sandbox only as a word codex takes: one it does not -
    # 'managed' - is workspace-write, and SandboxUnknown keeps the word for
    # Write-ChatqJobInfo to say (ConvertTo-ChatqCodexSandbox)
    param($Row)
    if ($Row.Provider -eq 'codex') {
        $m = Get-ChatqCodexMeta $Row.Path
        $c = ConvertTo-ChatqCodexSandbox ([string]$m.Sandbox)
        $sb = $c.Sandbox
        return @{
            Cwd = $m.Cwd; Mode = $sb; Sandbox = $sb; SandboxUnknown = $c.Unknown; Network = $m.Network; Model = $m.Model; Effort = $m.Effort; CutOff = $false
            Error = if (-not $m.Cwd) { "can't tell which folder this Codex chat ran in" } else { $null }
        }
    }
    if ($Row.Provider -eq 'antigravity') {
        # The folder is in agy's summaries db (the row's own is the same read,
        # indexed), never in the transcript; the model is the last step's that
        # names one. No mode is recorded, so a run goes as agy starts one.
        $cwd = $null
        # the summaries of the store the chat is in
        $agyStore = Get-ChatAgyStore ([string]$Row.Path)
        $agyHome = if ($agyStore) { $agyStore.Home } else { $script:ChatAgyHome }
        $sum = if ($Row.Id) { (Get-AgySummaries -AgyHome $agyHome)[[string]$Row.Id] }
        if ($sum -and $sum.Cwd) { $cwd = $sum.Cwd }
        elseif ($Row.PSObject.Properties['Cwd'] -and $Row.Cwd) { $cwd = [string]$Row.Cwd }
        $model = if ($Row.Path -and (Test-Path -LiteralPath $Row.Path)) { Find-ChatqTailMatch $Row.Path '"model"\s*:\s*"([^"]+)"' }
        return @{
            Cwd = $cwd; Mode = 'default'; Sandbox = $null; Network = $false; Model = $model; CutOff = $false
            Error = if (-not $cwd) { "can't tell which folder this Antigravity chat ran in" } else { $null }
        }
    }
    if ($Row.Provider -eq 'copilotcli') {
        # the folder is in workspace.yaml (the row's own is the same read,
        # indexed); the model is the last event's that names one. No mode is
        # recorded, so a run goes as copilot starts one.
        $cwd = (Read-CopilotCliWorkspace ([string]$Row.Path))['cwd']
        if (-not $cwd -and $Row.PSObject.Properties['Cwd'] -and $Row.Cwd) { $cwd = [string]$Row.Cwd }
        $model = if ($Row.Path -and (Test-Path -LiteralPath $Row.Path)) { Find-ChatqTailMatch $Row.Path '"(?:selectedModel|model)"\s*:\s*"([^"]+)"' }
        return @{
            Cwd = $cwd; Mode = 'default'; Sandbox = $null; Network = $false; Model = $model; CutOff = $false
            Error = if (-not $cwd) { "can't tell which folder this Copilot CLI chat ran in" } else { $null }
        }
    }
    $m = Get-ChatqClaudeMeta $Row.Path $Row.Group
    return @{
        Cwd = $m.Cwd; Mode = if ($m.Mode) { $m.Mode } else { 'default' }; Model = $m.Model
        CutOff = [bool]($m.LastTurn -and ($m.LastTurn.Limit -or $m.LastTurn.Overloaded)); Sandbox = $null; Network = $false
        Error = if (-not $m.Exists) { 'that chat''s transcript is gone' }
        elseif (-not $m.Cwd) { "can't tell which folder this chat ran in - its recorded folder no longer exists" }
        else { $null }
    }
}

function Get-ChatqCodexStickSay {
    # The words for a Codex job given a sandbox other than its chat's, or
    # $null: exec resume writes the run's sandbox into the turn_context it
    # adds (spike S11), whatever its rank, and that is what the next job
    # reads as the chat's own (Get-ChatqCodexMeta) - so the pick stays, for
    # every job after it that picks none: a wider one leaves the chat wider,
    # a narrower one - read-only, or the phone's cap - leaves it unable to
    # do what it did. A chat whose own is not known yet (rank -1: a console
    # target whose row did not load) says nothing rather than guess. Pure.
    param([string]$Chat, [string]$Run)
    $r = Get-ChatqCodexSandboxRank $Run
    $c = Get-ChatqCodexSandboxRank $Chat
    if ($r -lt 0 -or $c -lt 0 -or $r -eq $c) { return $null }
    return "a sandbox picked sticks: the chat keeps $Run after this run, not its $Chat, so later jobs for it run in $Run too unless given -Sandbox"
}

function Write-ChatqJobInfo {
    # -New: a chat not made yet, which has no last run to go by. -Mode: the
    # one given - for a Codex chat the sandbox -Sandbox gave.
    param($Info, [string]$Mode, [switch]$Continue, [string]$Provider, [switch]$New)
    $m = if ($Mode) { $Mode } else { $Info.Mode }
    # an Antigravity chat records no mode: with none given, no --mode goes
    # and the user's own agy preset decides
    $src = if ($Mode) { 'given' } elseif ($New) { 'as a new chat starts' } elseif ($Provider -eq 'antigravity') { "agy's own" } elseif ($Provider -eq 'copilotcli') { "copilot's own" } else { 'as the chat last ran' }
    Write-Host "     $m ($src) $($script:ChatqDot) $($Info.Cwd)" -ForegroundColor DarkGray
    if ($Provider -eq 'claude') {
        switch ($m) {
            'plan' { Write-Host '     plan mode: it will stop at a plan - -Mode auto lets it act' -ForegroundColor Yellow }
            'bypassPermissions' { Write-Host '     bypassPermissions: it runs everything without asking' -ForegroundColor Yellow }
            { $_ -in 'default', 'manual' } {
                # the run's bridge sends such a request to the phone only when
                # Test-ChatqPermitReady says Ok (Claude only - Codex never reaches
                # here); on but not ready, the denial and why. The job is the one
                # being described: no permitOff yet, a job that has not run. The
                # version is cached per path; Find-ChatqExe is a PATH lookup.
                $ask = if (-not (Get-ChatqPermitConfig).On) { 'is denied unattended' }
                else {
                    $ready = Test-ChatqPermitReady $null ([pscustomobject]@{ provider = 'claude'; mode = $m })
                    if ($ready.Ok) { 'goes to your phone (permissions from the phone on)' }
                    else { "is denied unattended (permissions from the phone: $($ready.Why))" }
                }
                Write-Host "     anything that would ask $ask - -Mode auto or acceptEdits lets it edit" -ForegroundColor DarkGray
            }
        }
    }
    if ($Provider -eq 'antigravity') {
        switch ($m) {
            'plan' { Write-Host '     plan mode: it will stop at a plan - -Mode default lets it act' -ForegroundColor Yellow }
            'acceptEdits' { Write-Host '     acceptEdits: it edits files without asking' -ForegroundColor Yellow }
            default { Write-Host '     no --mode: your agy preset decides what it does unasked - -Mode plan holds it to a plan' -ForegroundColor DarkGray }
        }
        if ($Info.Model) { Write-Host "     $($Info.Model) (as the chat last ran)" -ForegroundColor DarkGray }
    }
    if ($Provider -eq 'copilotcli') {
        switch ($m) {
            'plan' { Write-Host '     plan mode: it will stop at a plan - -Mode default lets it act' -ForegroundColor Yellow }
            'bypassPermissions' { Write-Host '     bypassPermissions: every tool runs without asking' -ForegroundColor Yellow }
            default { Write-Host '     a tool that would ask is denied unattended - -Mode bypassPermissions allows every tool' -ForegroundColor DarkGray }
        }
        if ($Info.Model) { Write-Host "     $($Info.Model) (as the chat last ran)" -ForegroundColor DarkGray }
    }
    if ($Provider -eq 'codex') {
        # A Codex chat's mode is its sandbox. The model and effort it last
        # ran on beside it: shown, not sent - a resume runs on the thread's
        # own (Get-ChatqCodexMeta).
        $on = (@($Info.Model, $(if ($Info.Effort) { "at effort $($Info.Effort)" })) | Where-Object { $_ }) -join ' '
        if ($on) { Write-Host "     $on (as the chat last ran)" -ForegroundColor DarkGray }
        if ($Info.SandboxUnknown -and -not $Mode) {
            Write-Host "     its sandbox reads '$($Info.SandboxUnknown)', which codex does not take - it runs in workspace-write; -Sandbox picks another" -ForegroundColor Yellow
        }
        switch ($m) {
            'read-only' { Write-Host '     read-only: it can read, not edit - -Sandbox workspace-write lets it edit' -ForegroundColor DarkGray }
            'danger-full-access' { Write-Host '     danger-full-access: it runs everything with no sandbox, and nobody is there to stop it' -ForegroundColor Yellow }
        }
        $stick = Get-ChatqCodexStickSay ([string]$Info.Sandbox) $Mode
        if ($stick) { Write-Host "     $stick" -ForegroundColor Yellow }
    }
    if ($Continue -and -not $Info.CutOff) {
        Write-Host '     this chat was not cut off by the limit or a 529 - "continue" is sent anyway' -ForegroundColor Yellow
    }
    if ($env:ANTHROPIC_API_KEY -and $Provider -eq 'claude') {
        Write-Host '     ANTHROPIC_API_KEY is set here - chatq leaves it out, so runs use your subscription' -ForegroundColor DarkGray
    }
}

#region the job core ------------------------------------------------------------
# What chatq, chatqrm, chatqrun and chatqlog do to jobs, apart from what they
# print: the overlay's console does the same things from a window, where
# there is no console to print to and no editor to wait on. Nothing here
# writes to the host or starts the watcher.

function New-ChatqJobSlot {
    # A new job's number, id and file names, and its prompt file, written
    # now with the header alone: that file holds the number (New-ChatqSeq)
    # until the job's .json does. Its folder is made now too, and holds the
    # id the same way; Register-ChatqJob removes it again if no file went
    # in. Both are taken holding data/job-numbers.lock, so a shell, the
    # overlay and the watcher never take one number, or one id, between
    # them; a lock not had within 3 s takes them without it, rather than
    # make no job. A caller that gives the job up removes the prompt file
    # and the folder, and the number is free again.
    # An id is the time to the second and the chat's first four hex digits;
    # one already taken - two jobs for one chat inside a second, which the
    # console can make - gets -2, -3.
    param($Row, [string]$Title)
    New-ChatqDir $script:ChatqQueueDir
    $take = {
        $seq = New-ChatqSeq
        $name = if ($Title) { $Title } else { [string]$Row.Title }
        $hex = if ($Row.Id) { ([string]$Row.Id).Substring(0, [Math]::Min(4, ([string]$Row.Id).Length)) } else { [guid]::NewGuid().ToString('N').Substring(0, 4) }
        $base = '{0}-{1}' -f (Get-Date).ToString('yyyyMMdd-HHmmss'), $hex
        $id = $base
        for ($n = 2; (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir "$id.json")) -or (Test-Path -LiteralPath (Join-Path $script:ChatqQueueDir $id)); $n++) { $id = "$base-$n" }
        # no run of dashes survives into the comment, so no title can close it early
        $safe = $name -replace '-{2,}', '-'
        $file = Get-ChatqPromptFileName $seq $name
        $slot = [pscustomobject]@{
            Seq = $seq; Id = $id; File = $file; Path = (Join-Path $script:ChatqQueueDir $file); Dir = (Join-Path $script:ChatqQueueDir $id)
            Header = "<!-- chatq: prompt for '$safe' ($($Row.Provider)). Everything after this comment is sent as it is when the limit resets. Save and close the tab to queue it; leave it empty to cancel. -->`n`n"
        }
        New-ChatqDir $slot.Dir
        Save-ChatqText $slot.Path $slot.Header
        $slot
    }
    try { return (Invoke-ChatqLocked $script:ChatqSeqLockPath $take) }
    catch { if ($_.Exception.Message -notlike '* is held by another process') { throw } }
    return (& $take)
}

function New-ChatqJobRecord {
    # The job as data/queue/<id>.json holds it. Pure: nothing is written.
    # -Resolve: how Resolve-ChatqTarget picked the chat, when it did.
    # -JobHome: the config dir the chat lives under, when the caller knows it
    # better than this process's environment does - $null for the default
    # one. Left out, the environment's is taken.
    param($Slot, $Row, $Info, [string]$Kind = 'prompt', [string]$Mode, [string]$Model, $NotBefore,
        [switch]$First, [switch]$SendNow, [string]$Typed, $Resolve, [string]$Rule, [string]$Title, $JobHome)
    $jobHomeGiven = $PSBoundParameters.ContainsKey('JobHome')
    [pscustomobject][ordered]@{
        v = 1
        # set before the prompt, when the files went in - the chat a re-pick
        # lands on does not rename the folder they are in
        id = $Slot.Id
        seq = $Slot.Seq
        provider = $Row.Provider
        sessionId = $(if ($Row.Id) { $Row.Id } else { $null })
        title = $(if ($Title) { $Title } else { $Row.Title })
        group = $Row.Group
        path = $(if ($Row.Path) { $Row.Path } else { $null })
        cwd = $Info.Cwd
        # only when the user set one: pointing CLAUDE_CONFIG_DIR at the default
        # makes Claude look for .claude.json inside it, where it never lives
        home = if ($jobHomeGiven) { if ($JobHome) { [string]$JobHome } else { $null } }
        elseif ($Row.Provider -eq 'codex') { $env:CODEX_HOME }
        # agy has no config-dir variable of its own: its home is found, not chosen
        elseif ($Row.Provider -eq 'antigravity') { $null }
        elseif ($Row.Provider -eq 'copilotcli') { $env:COPILOT_HOME }
        else { $env:CLAUDE_CONFIG_DIR }
        chatWhen = $Row.When
        typed = $(if ($Typed) { $Typed } else { $null })
        rule = $(if ($Resolve) { $Resolve.Rule } elseif ($Rule) { $Rule } else { $null })
        score = $(if ($Resolve) { $Resolve.Score } else { $null })
        runnerUp = if ($Resolve -and $Resolve.RunnerUp) { $Resolve.RunnerUp.Title } else { $null }
        kind = $Kind
        promptFile = $Slot.File
        # for a Codex chat a sandbox word: the job's own pick, while sandbox
        # below stays the chat's (Get-ChatqCodexRunSandbox)
        mode = if ($Mode) { $Mode } else { $null }
        modeAtQueue = $Info.Mode
        # the chat's own model - what the probe asks with - and, apart from it,
        # the one -Model asked this run to use
        model = $Info.Model
        runModel = if ($Model) { $Model.Trim() } else { $null }
        first = if ($First) { Get-ChatqStamp } else { $null }
        sandbox = $Info.Sandbox
        network = $Info.Network
        notBefore = if ($NotBefore) { ([datetime]$NotBefore).ToUniversalTime().ToString('o') } else { $null }
        state = 'queued'
        attempts = 0
        retryAs = 'full'
        # set when the watcher itself turned the job into a "continue" (limit or
        # 529 mid-run); only then is it dropped if the chat moved on meanwhile.
        # Not the auto-continue setting, and not what auto means below.
        autoContinue = $false
        # true for the continue auto-continue queued for a chat the limit cut
        # off (src/auto-continue.ps1), with that cut-off's id past its chat -
        # its limit record's uuid (Get-ChatqCutId)
        auto = $false
        cutUuid = $null
        deferUntil = $null
        # why it waits till deferUntil: vscode, auto-continue's hold for a
        # chat open in a VS Code panel; background, a command the chat's own
        # process started (the watcher adds deferSince and deferNote); in-use,
        # its tab in front of you at the handover; unset, a chat that was busy
        deferWhy = $null
        deferredSince = $null
        busyAlerted = $false
        createdAt = Get-ChatqStamp
        startedAt = $null
        endedAt = $null
        runnerPid = $null
        result = $null
        history = @([pscustomobject]@{ at = (Get-ChatqStamp); state = 'queued'; why = 'added' })
        # sent as Next from the console: a chat busy in VS Code is looked at
        # again every 30 s rather than every 5 minutes
        sendNow = [bool]$SendNow
        # the effort a Codex chat last ran at, for the words beside its model
        # (Format-ChatqRunCarry) - never sent; a Claude chat's is read at
        # its run's start instead (Get-ChatqRunCarry)
        effortAtQueue = if ($Info.Effort) { [string]$Info.Effort } else { $null }
        # the word a Codex chat's sandbox read that codex does not take -
        # 'managed' - while sandbox above holds the workspace-write it runs
        # in: kept so the run can say so in jobs.log (Get-ChatqCodexRunSandbox)
        sandboxUnknown = if ($Info.SandboxUnknown) { [string]$Info.SandboxUnknown } else { $null }
    }
}

function Register-ChatqJob {
    # Saved, with what the prompt links to in data/queue - an image pasted in
    # the editor tab - brought into its folder, and a line in jobs.log.
    # Returns the files it has and those it could not take in. -NoLinks: the
    # prompt's links are left as text and bring nothing in - a prompt typed
    # on the phone, where nobody at the PC chose a file.
    # -LogNote: more for the jobs.log line - auto-continue's "auto - limit
    # 12:40, resets 13:00"
    param($Job, [switch]$NoLinks, [string]$LogNote)
    Save-ChatqJob $Job
    $missed = if ($NoLinks) { @() } else { @(Sync-ChatqAttachments $Job) }
    $files = @(Get-ChatqAttachments $Job)
    # the folder New-ChatqJobSlot made to hold the id, which the .json holds
    # now; only while empty - Delete refuses a folder with anything in it
    if (-not $files) { try { [System.IO.Directory]::Delete((Get-ChatqAttachDir $Job), $false) } catch {} }
    Write-ChatqJobLog "#$($Job.seq) queued ($($Job.kind)$(if ($LogNote) { ", $LogNote" })$(if ($files) { ", $($files.Count) file$(if ($files.Count -ne 1) { 's' })" })) $($script:ChatqDot) $($Job.title)"
    return [pscustomobject]@{ Files = $files; Missed = $missed }
}

function Format-ChatqNewChatTitle {
    # A new chat's name from its prompt's first line. A control or format
    # character - an ESC or BEL pasted in - becomes a space: the name goes to
    # the console, jobs.log and claude --name. Pure.
    param([string]$Prompt)
    return Format-ChatTitle (((Get-ChatqPromptStats $Prompt).First) -replace '[\p{Cc}\p{Cf}]', ' ') 60
}

function Get-ChatqNewChatTarget {
    <#
    A brand-new Claude chat in -Cwd, before its first run makes it: the row
    and info New-ChatqJob takes for any chat. Its session id is chosen now
    and handed to claude --session-id on the first run (spike S25), so its
    transcript's path is known from the start; -Title names it, else the
    prompt's first line. -Cwd as given, made absolute against the process's
    folder - chatq resolves a relative one against the shell's first.
    -Provider antigravity: a chat agy makes, and names, when its first run
    starts - the row has no id and no path yet (Save-ChatqAgyChat gives the
    job both once the init line has said), and the chat's group is its
    folder's name, as the index's Describe has it.
    -Provider copilotcli: its id is chosen now, as Claude's, and handed to
    copilot --session-id, so its events.jsonl's path is known from the start.
    Returns @{ Error; Row; Info }. Writes nothing.
    #>
    param([string]$Cwd, [string]$Title, [string]$Prompt, [string]$Provider = 'claude')
    $dir = if ($Cwd) { try { [System.IO.Path]::GetFullPath($Cwd) } catch { $null } } else { $null }
    # C:\ stays C:\ - as a working folder C: is wherever that drive last was
    if ($dir -and $dir -ne [System.IO.Path]::GetPathRoot($dir)) { $dir = $dir.TrimEnd('\', '/') }
    if (-not $dir -or -not (Test-Path -LiteralPath $dir -PathType Container)) {
        return [pscustomobject]@{ Error = "no such folder: $Cwd"; Row = $null; Info = $null }
    }
    if (-not $Title) { $Title = Format-ChatqNewChatTitle $Prompt }
    if ($Provider -eq 'antigravity') {
        $row = [pscustomobject]@{
            Provider = 'antigravity'; Id = $null; Title = $Title; Group = (Split-Path $dir.TrimEnd('\', '/') -Leaf); When = $null; Path = $null
        }
        $info = @{ Cwd = $dir; Mode = 'default'; Model = $null; CutOff = $false; Sandbox = $null; Network = $false; Error = $null }
        return [pscustomobject]@{ Error = $null; Row = $row; Info = $info }
    }
    $sid = [guid]::NewGuid().ToString()
    if ($Provider -eq 'copilotcli') {
        $row = [pscustomobject]@{
            Provider = 'copilotcli'; Id = $sid; Title = $Title; Group = (Split-Path $dir.TrimEnd('\', '/') -Leaf); When = $null
            Path = (Join-Path (Join-Path (Join-Path $script:ChatCopilotCliHome 'session-state') $sid) 'events.jsonl')
        }
        $info = @{ Cwd = $dir; Mode = 'default'; Model = $null; CutOff = $false; Sandbox = $null; Network = $false; Error = $null }
        return [pscustomobject]@{ Error = $null; Row = $row; Info = $info }
    }
    $slug = Get-ChatSlug $dir
    $row = [pscustomobject]@{
        Provider = 'claude'; Id = $sid; Title = $Title; Group = $slug; When = $null
        Path = (Join-Path (Join-Path (Join-Path $script:ChatClaudeHome 'projects') $slug) "$sid.jsonl")
    }
    $info = @{ Cwd = $dir; Mode = 'default'; Model = $null; CutOff = $false; Sandbox = $null; Network = $false; Error = $null }
    return [pscustomobject]@{ Error = $null; Row = $row; Info = $info }
}

function Get-ChatqModelRefusal {
    # Why -Model cannot name a model, or $null: a model's name has no space,
    # quote or %. One typed with them could never reach an npm claude.cmd
    # (Get-ChatqCmdArgRefusal), and is turned away as it is queued rather
    # than failing the run hours later. Pure.
    param([string]$Model)
    $m = ([string]$Model).Trim()
    if ($m -and $m -match '[\s"%]') { return "-Model '$m': a model's name holds no space, quote or %" }
    return $null
}

function Get-ChatqModeRefusal {
    # Why a job for a chat of -Provider cannot run in -Mode, or $null: a
    # Codex chat's mode is its sandbox, one of the three words codex takes,
    # and a Claude chat's is never one of those. An older chatq stored a
    # Claude mode for a Codex job and the run ignored it; now it is turned
    # away as it is given. None given is the chat's own. Pure.
    param([string]$Provider, [string]$Mode)
    $m = ([string]$Mode).Trim()
    if (-not $m) { return $null }
    if ($Provider -eq 'codex' -and $m -cnotin $script:ChatqCodexSandboxes) {
        return "a Codex chat runs in a sandbox - -Sandbox read-only, workspace-write or danger-full-access - not in mode $m"
    }
    # agy takes three: its own default, plan and accept-edits. Nothing runs
    # with no asking at all (bypassPermissions), and the run would fail on any
    # other word (New-ChatqRunLaunch), so it is turned away here instead.
    if ($Provider -eq 'antigravity') {
        if ($m -cin $script:ChatqCodexSandboxes) { return "$m is a Codex sandbox - an Antigravity chat takes -Mode" }
        if ($m -cnotin @($script:ChatProviders['antigravity'].Modes.Keys)) { return "an Antigravity chat takes -Mode default, plan or acceptEdits - not $m" }
        return $null
    }
    # copilot takes its default, --plan and --allow-all-tools
    if ($Provider -eq 'copilotcli') {
        if ($m -cin $script:ChatqCodexSandboxes) { return "$m is a Codex sandbox - a Copilot CLI chat takes -Mode" }
        if ($m -cnotin @($script:ChatProviders['copilotcli'].Modes.Keys)) { return "a Copilot CLI chat takes -Mode default, plan or bypassPermissions - not $m" }
        return $null
    }
    if ($Provider -ne 'codex' -and $m -cin $script:ChatqCodexSandboxes) {
        return "$m is a Codex sandbox - a Claude chat takes -Mode"
    }
    return $null
}

function New-ChatqJob {
    <#
    A job from a chat already picked, a prompt and files, in one call and
    without a word to the host - what chatq does once it knows the chat,
    and what the console does on Send. Returns @{ Error; Code; Job; Files;
    Missed }: Error is the line chatq prints, and nothing is left behind.
    Code: provider, kind, empty, info, copy, model, mode. The watcher is not
    started. -Mode: a permission mode for a Claude chat, a sandbox word for
    a Codex one (Get-ChatqModeRefusal).
    -Sources: what Read-ChatqAttachSources gives, or @{ Files; Images }.
    -MoveSources: those files are the console's staged copies; they move in.
    -Kind new, with -Cwd and no -Row: a brand-new chat in that folder
    (Get-ChatqNewChatTarget), Claude's unless -Provider antigravity or
    copilotcli;
    -Title names it, or the prompt's first line does.
    -JobHome: the chat's config dir, $null for the default one (see
    New-ChatqJobRecord). -NoLinks: the prompt's links pull no files in -
    text from the phone, where nobody at the PC chose a file: every "]("
    in it is written "]\(", which no markdown link reads, so neither the
    first sync nor the watcher's before it sends finds one. A link added
    later at the PC (chatq <n>) works as in any job.
    -Set: fields put on the job before it is saved - auto-continue's auto,
    cutUuid, deferUntil and deferWhy - so no watcher ever reads it without
    them. -LogNote goes on its jobs.log line. A job into a phone-made chat
    Claude has not titled yet takes the neutral title it runs under
    (Get-ChatqHeldTitle).
    #>
    param($Row, [string]$Prompt, [ValidateSet('prompt', 'continue', 'new')][string]$Kind = 'prompt', $Info,
        [string]$Mode, [string]$Model, $NotBefore, [switch]$First, [switch]$SendNow, $Sources, [switch]$MoveSources,
        [string]$Typed, $Resolve, [string]$Rule, [string]$Title, [string]$Cwd, $JobHome, [switch]$NoLinks,
        [hashtable]$Set, [string]$LogNote, [string]$Provider)
    $fail = { param($c, $t) [pscustomobject]@{ Error = $t; Code = $c; Job = $null; Files = @(); Missed = @() } }
    $no = Get-ChatqModelRefusal $Model
    if ($no) { return & $fail 'model' "$no - nothing queued" }
    if ($Kind -eq 'new') {
        $nt = Get-ChatqNewChatTarget -Cwd $Cwd -Title $Title -Prompt $Prompt -Provider $(if ($Provider) { $Provider } else { 'claude' })
        if ($nt.Error) { return & $fail 'info' $nt.Error }
        if (-not ([string]$Prompt).Trim()) { return & $fail 'empty' 'empty prompt - nothing queued' }
        $Row = $nt.Row
        $Info = $nt.Info
        $Title = $Row.Title
        if (-not $Rule) { $Rule = 'new' }
    }
    if (-not $Row -or $Row.Provider -notin 'claude', 'codex', 'antigravity', 'copilotcli') {
        return & $fail 'provider' "only a Claude, Codex, Antigravity or Copilot CLI chat can take a prompt - nothing can resume a $(if ($Row) { $Row.Provider } else { 'missing' }) chat"
    }
    $no = Get-ChatqModeRefusal $Row.Provider $Mode
    if ($no) { return & $fail 'mode' "$no - nothing queued" }
    $hasFiles = $Sources -and (@($Sources.Files | Where-Object { $_ }).Count -or $Sources.Image -or ($Sources -is [hashtable] -and @($Sources['Images']).Count))
    if ($Kind -eq 'continue' -and $hasFiles) { return & $fail 'kind' '-Continue sends "continue" and nothing else - give the files with -Prompt instead' }
    if ($Kind -ne 'continue' -and -not ([string]$Prompt).Trim()) { return & $fail 'empty' 'empty prompt - nothing queued' }
    if (-not $Info) { $Info = Get-ChatqJobInfo $Row }
    if ($Info.Error) { return & $fail 'info' $Info.Error }
    # a phone-made chat Claude has not titled yet keeps its neutral title
    if ($Kind -ne 'new' -and -not $Title) {
        $held = Get-ChatqHeldTitle $Row
        if ($held) {
            $Title = $held
            $Set = if ($Set) { $Set.Clone() } else { @{} }
            $Set['titleHeld'] = $true
        }
    }
    $slot = New-ChatqJobSlot $Row $Title
    # the files before the prompt: one that cannot be copied stops the job
    # before anything of it is written, and gives its number back
    if ($hasFiles) {
        try { $null = Save-ChatqAttachSources $slot.Dir $Sources -Move:$MoveSources }
        catch {
            Remove-Item -LiteralPath $slot.Path -Force -EA SilentlyContinue
            return & $fail 'copy' "a file could not be copied - nothing queued: $($_.Exception.Message)"
        }
    }
    if ($NoLinks -and $Kind -ne 'continue') { $Prompt = ([string]$Prompt).Replace('](', ']\(') }
    Save-ChatqText $slot.Path ($slot.Header + $(if ($Kind -eq 'continue') { $script:ChatqContinueText } else { $Prompt }))
    $homeArg = @{}
    if ($PSBoundParameters.ContainsKey('JobHome')) { $homeArg['JobHome'] = $JobHome }
    $job = New-ChatqJobRecord $slot $Row $Info -Kind $Kind -Mode $Mode -Model $Model -NotBefore $NotBefore -First:$First -SendNow:$SendNow -Typed $Typed -Resolve $Resolve -Rule $Rule -Title $Title @homeArg
    if ($Set) { foreach ($k in @($Set.Keys)) { Set-ChatqProp $job $k $Set[$k] } }
    $reg = Register-ChatqJob $job -NoLinks:$NoLinks -LogNote $LogNote
    # the neutral title outlives the job too (Set-ChatqHeldTitleMark)
    if ($Kind -eq 'new' -and (Get-ChatField $job 'titleHeld')) { Set-ChatqHeldTitleMark ([string]$job.sessionId) $Title }
    return [pscustomobject]@{ Error = $null; Code = $null; Job = $job; Files = $reg.Files; Missed = $reg.Missed }
}

# chatq's job has two writers: chatqd.exe (`job create`, and `job slot` and
# `job register` for the editor's, native/crates/chatqd/src/jobcli.rs, the
# store the console and the phone use) and PowerShell, for what the exe cannot
# do and for all of it where the exe is not used. CHATQ_ENGINE_JOBS=ps leaves
# every job to PowerShell.
# What the request and the record have to be, jobcli.rs' FORMAT: both go up
# with any change to either, so an exe older than the scripts refuses
$script:ChatqJobFormat = 1
# how long the exe may take: files of any size are copied in it
$script:ChatqJobExeSeconds = 600
# a slot copies nothing, and the editor's tab waits for it
$script:ChatqJobSlotSeconds = 30
# an exe that refused these arguments, not started again by this session
$script:ChatqJobExeRefused = $null

function Get-ChatqJobExe {
    # the exe of the version that is running, or '' for PowerShell to write
    if (-not $script:ChatqIsWindows -or ([string]$env:CHATQ_ENGINE_JOBS).Trim() -eq 'ps') { return '' }
    # the exe writes the root's own data/queue, whatever this says
    if ($script:ChatqQueueDir -ne (Join-Path (Join-Path $script:ChatRoot 'data') 'queue')) { return '' }
    $exe = Get-ChatqNativePath
    if (-not $exe -or $exe -eq $script:ChatqJobExeRefused -or -not [System.IO.File]::Exists($exe)) { return '' }
    return $exe
}

function Invoke-ChatqJobExe {
    # `chatqd job <Verb>` on $Request. State: made (Answer is its line), said
    # (Text is why nothing is queued), powershell (no job was written:
    # PowerShell does it), doubt (a job may have been written: never again,
    # unless it can be looked for). Ended is false only where the process is
    # still there, and may write yet
    param([string]$Verb, $Request)
    $was = @{ Process = $null }
    $is = {
        param($s, $a, $t)
        $ended = -not $was.Process -or $(try { $was.Process.HasExited } catch { $false })
        [pscustomobject]@{ State = $s; Answer = $a; Text = $t; Ended = [bool]$ended }
    }
    $exe = Get-ChatqJobExe
    if (-not $exe) { return & $is 'powershell' }
    $seconds = if ($Verb -eq 'slot') { $script:ChatqJobSlotSeconds } else { $script:ChatqJobExeSeconds }
    try {
        # a full path: a relative one is taken from $PWD here, and would be
        # from the process's folder there
        $root = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($script:ChatRoot)
        $json = ConvertTo-Json -InputObject $Request -Depth 10 -Compress
        $said = [System.Collections.Generic.List[string]]::new()
        $r = Invoke-ChatqProcess -Exe $exe -ArgList @('job', $Verb, '--format', [string]$script:ChatqJobFormat, '--root', $root) `
            -StdIn $json -TimeoutSec $seconds -TimedStdIn -OnSpawn { param($proc) $was.Process = $proc } -OnLine { param($line) $said.Add($line) }
        if ($r.Stopped) { return & $is 'doubt' }
        # 3 another format, 64 arguments it does not read: nothing is written,
        # and it would say so again
        if ($r.ExitCode -in 3, 64) { $script:ChatqJobExeRefused = $exe; return & $is 'powershell' }
        if ($r.ExitCode -eq 2) { return & $is 'powershell' }
        $a = ($said -join "`n") | ConvertFrom-Json
        # 1 is also what a process ended from outside can leave: only with
        # its reason is it an answer
        $why = [string](Get-ChatField $a 'error')
        if ($r.ExitCode -eq 1 -and $why) { return & $is 'said' $null $why }
        # the slot's line is the slot itself; the others hold the job
        $made = if ($Verb -eq 'slot') { if (Get-ChatField $a 'file') { $a } } else { Get-ChatField $a 'job' }
        if ($r.ExitCode -eq 0 -and (Get-ChatField $made 'id') -and (Get-ChatField $made 'seq')) { return & $is 'made' $a }
        return & $is 'doubt'
    }
    catch {
        if (-not $was.Process) { return & $is 'powershell' }
        return & $is 'doubt'
    }
}

function ConvertTo-ChatqJobRequest {
    # New-ChatqShellJob's parameters as jobcli.rs reads them, or $null where
    # one of them cannot be carried as PowerShell would have stored it.
    # -Verb register: Register-ChatqShellJob's, where a new chat has its row
    # and info already.
    # A string is cast: 5.1 writes one read from a file, which carries note
    # properties, as an object. A null stays null.
    param($Bound, [string]$Verb = 'create')
    $P = @{}
    foreach ($k in $Bound.Keys) { $P[$k] = $Bound[$k] }
    $text = { param($v) if ($null -eq $v) { $null } else { [string]$v } }
    $plain = { param($v) $null -eq $v -or $v -is [string] }
    $given = { param($v) if ($v) { [string]$v } else { $null } }
    $kind = if ($P.Kind) { [string]$P.Kind } else { 'prompt' }
    $row = $P.Row
    $info = $P.Info
    $toBeMade = $kind -eq 'new' -and $Verb -eq 'create'
    $provider = if ($toBeMade) { 'claude' } else { [string]$row.Provider }
    $req = [ordered]@{ ps = $(if ($PSVersionTable.PSEdition -eq 'Core') { 'core' } else { 'desktop' }); kind = $kind }
    if ($toBeMade) {
        $req.newChat = [ordered]@{ cwd = [string]$P.Cwd; title = [string]$P.Title; claudeHome = [string]$script:ChatClaudeHome }
    }
    else {
        if (-not $row -or -not $info -or $info.Error -or $P.Title) { return $null }
        foreach ($v in $row.Id, $row.Titled, $row.Path, $row.When, $info.Mode, $info.Model, $info.Sandbox, $info.Effort, $info.SandboxUnknown) {
            if (-not (& $plain $v)) { return $null }
        }
        foreach ($v in $row.Provider, $row.Title, $row.Group, $info.Cwd) { if ($v -isnot [string]) { return $null } }
        if ($null -ne $info.Network -and $info.Network -isnot [bool]) { return $null }
        $req.row = [ordered]@{
            provider = [string]$row.Provider; id = & $text $row.Id; title = [string]$row.Title
            titled = & $text $row.Titled; group = [string]$row.Group; path = & $text $row.Path
        }
        $req.info = [ordered]@{
            cwd = [string]$info.Cwd; mode = & $text $info.Mode; model = & $text $info.Model; sandbox = & $text $info.Sandbox
            network = $info.Network; effort = & $text $info.Effort; sandboxUnknown = & $text $info.SandboxUnknown
        }
    }
    $req.prompt = [string]$P.Prompt
    $req.rule = if ($P.Resolve) { [string]$P.Resolve.Rule } elseif ($kind -eq 'new') { 'new' } else { '' }
    $req.mode = & $given $P.Mode
    $req.model = & $given $P.Model
    # New-ChatqJobRecord's rule, taken here: the exe has this process's
    # environment, but the rule stays in one language
    $req.home = & $given $(if ($provider -eq 'codex') { $env:CODEX_HOME }
        elseif ($provider -eq 'copilotcli') { $env:COPILOT_HOME }
        elseif ($provider -ne 'antigravity') { $env:CLAUDE_CONFIG_DIR })
    $req.files = [string[]]@(if ($P.Sources) { $P.Sources.Files | Where-Object { $_ } })
    # the record's fields this shell alone knows, put on the job as -Set is
    $set = [System.Collections.Generic.List[object]]::new()
    if (-not $toBeMade) { $set.Add(@('chatWhen', (& $text $row.When))) }
    $set.Add(@('typed', (& $given $P.Typed)))
    $score = if ($P.Resolve) { $P.Resolve.Score } else { $null }
    $set.Add(@('score', $score))
    $set.Add(@('runnerUp', $(if ($P.Resolve -and $P.Resolve.RunnerUp) { & $text $P.Resolve.RunnerUp.Title } else { $null })))
    $set.Add(@('first', $(if ($P.First) { [string](Get-ChatqStamp) } else { $null })))
    $set.Add(@('notBefore', $(if ($P.NotBefore) { ([datetime]$P.NotBefore).ToUniversalTime().ToString('o') } else { $null })))
    if ($P.Set) {
        foreach ($k in @($P.Set.Keys | Sort-Object)) {
            $v = $P.Set[$k]
            if ($v -is [string]) { $v = [string]$v }
            elseif ($v -is [System.Management.Automation.PSCustomObject]) {
                $o = [ordered]@{}
                foreach ($f in $v.PSObject.Properties) { $o[$f.Name] = & $text $f.Value }
                $v = $o
            }
            $set.Add(@([string]$k, $v))
        }
    }
    $req.set = $set.ToArray()
    return $req
}

function Test-ChatqJobMine {
    # a job PowerShell keeps whatever the exe: a pasted image is in memory,
    # and agy's and copilot's new chats are described here
    # (Get-ChatqNewChatTarget)
    param($Sources, [string]$Kind, [string]$Provider)
    return [bool](($Sources -and ($Sources.Image -or ($Sources -is [hashtable] -and $Sources['Images']))) -or
        ($Kind -eq 'new' -and $Provider -and $Provider -ne 'claude'))
}

function New-ChatqShellJob {
    # New-ChatqJob for a shell's chatq, written by the exe where it can be:
    # the same parameters and the same answer. Code 'doubt': the exe ended
    # with no word on whether it wrote the job, so nothing writes it again.
    # Deferred: DEFERRED.md "What the shell's chatq still leaves to PowerShell"
    param($Row, [string]$Prompt, [ValidateSet('prompt', 'continue', 'new')][string]$Kind = 'prompt', $Info,
        [string]$Mode, [string]$Model, $NotBefore, [switch]$First, $Sources,
        [string]$Typed, $Resolve, [string]$Title, [string]$Cwd, [hashtable]$Set, [string]$Provider)
    if (-not (Test-ChatqJobMine $Sources $Kind $Provider) -and (Get-ChatqJobExe)) {
        # a request that cannot be built has written nothing
        $req = try { ConvertTo-ChatqJobRequest $PSBoundParameters } catch { $null }
        if ($req) {
            $said = Invoke-ChatqJobExe 'create' $req
            if ($said.State -eq 'made') {
                return [pscustomobject]@{ Error = $null; Code = $null; Job = $said.Answer.job; Files = @($said.Answer.files); Missed = @($said.Answer.missed) }
            }
            if ($said.State -ne 'powershell') {
                $why = if ($said.State -eq 'said') { $said.Text }
                else { "chatq's program ended without an answer - the prompt may be queued. Look at chatqlist before you send it again." }
                return [pscustomobject]@{ Error = $why; Code = $said.State; Job = $null; Files = @(); Missed = @() }
            }
        }
    }
    return New-ChatqJob @PSBoundParameters
}

function New-ChatqShellSlot {
    # New-ChatqJobSlot for chatq's editor, taken by the exe where it can be.
    # $null when the exe said why there is none. A doubt takes another here:
    # no job can be there yet, and the worst left is a prompt file of the
    # exe's that no job claims.
    param($Row, [string]$Title, [bool]$Mine)
    if (-not $Mine -and (Get-ChatqJobExe)) {
        $said = Invoke-ChatqJobExe 'slot' ([ordered]@{
                ps = $(if ($PSVersionTable.PSEdition -eq 'Core') { 'core' } else { 'desktop' }); kind = 'prompt'
                row = [ordered]@{ provider = [string]$Row.Provider; id = $(if ($Row.Id) { [string]$Row.Id } else { $null }); title = [string]$Row.Title }
                title = [string]$Title
            })
        if ($said.State -eq 'made') {
            $a = $said.Answer
            return [pscustomobject]@{
                Seq = [int]$a.seq; Id = [string]$a.id; File = [string]$a.file
                Path = (Join-Path $script:ChatqQueueDir ([string]$a.file)); Dir = (Join-Path $script:ChatqQueueDir ([string]$a.id))
                Header = [string]$a.header
            }
        }
        if ($said.State -eq 'said') { Write-Host "  $($said.Text)" -ForegroundColor Yellow; return $null }
    }
    return New-ChatqJobSlot $Row $Title
}

function Register-ChatqShellJob {
    # The job of a slot whose prompt is written: New-ChatqJobRecord,
    # Set-ChatqProp for -Set's keys in their order, and Register-ChatqJob, or
    # the exe's `job register` for all three. Answers as New-ChatqShellJob
    # does. Unlike `create`, a doubt here can be settled: the id is known, so
    # once the process has ended <id>.json is there or it is not.
    param($Slot, $Row, $Info, [string]$Kind = 'prompt', [string]$Mode, [string]$Model, $NotBefore, [switch]$First,
        [string]$Typed, $Resolve, [System.Collections.IDictionary]$Set, [bool]$Mine)
    $answer = { param($job, $files, $missed) [pscustomobject]@{ Error = $null; Code = $null; Job = $job; Files = @($files); Missed = @($missed) } }
    $none = { param($why, $code) [pscustomobject]@{ Error = $why; Code = $code; Job = $null; Files = @(); Missed = @() } }
    if (-not $Mine -and (Get-ChatqJobExe)) {
        $req = try { ConvertTo-ChatqJobRequest $PSBoundParameters -Verb register } catch { $null }
        if ($req) {
            $req.slot = [ordered]@{ seq = [int]$Slot.Seq; id = [string]$Slot.Id; file = [string]$Slot.File }
            $said = Invoke-ChatqJobExe 'register' $req
            if ($said.State -eq 'made') { return & $answer $said.Answer.job $said.Answer.files $said.Answer.missed }
            if ($said.State -eq 'said') { return & $none $said.Text 'said' }
            if ($said.State -eq 'doubt') {
                $unsettled = "chatq's program ended without an answer - the prompt may be queued. Look at chatqlist before you send it again."
                if (-not $said.Ended) { return & $none $unsettled 'doubt' }
                $file = Join-Path $script:ChatqQueueDir "$($Slot.Id).json"
                if (Test-Path -LiteralPath $file) {
                    $job = Read-ChatqJson $file
                    if (-not $job) { return & $none $unsettled 'doubt' }
                    return & $answer $job @(Get-ChatqAttachments $job) @()
                }
            }
        }
    }
    $how = @{ Kind = $Kind; Mode = $Mode; Model = $Model; NotBefore = $NotBefore; First = $First; Typed = $Typed; Resolve = $Resolve }
    # a new chat is named by now, and says how it came to be
    if ($Kind -eq 'new') { $how.Rule = 'new'; $how.Title = $Row.Title }
    $job = New-ChatqJobRecord $Slot $Row $Info @how
    if ($Set) { foreach ($k in @($Set.Keys)) { Set-ChatqProp $job $k $Set[$k] } }
    $reg = Register-ChatqJob $job
    return & $answer $job $reg.Files $reg.Missed
}

function Write-ChatqNotMade {
    # why chatq queued nothing; after a doubt the watcher is started all the
    # same, for the job that may be there - where one is queued, as chatqrun
    # looks: with an empty queue it ends at once, which is no failure to say
    param($Made)
    Write-Host "  $($Made.Error)" -ForegroundColor Yellow
    if ($Made.Code -eq 'doubt' -and @(Get-ChatqJobs | Where-Object { $_.state -eq 'queued' }) -and -not (Start-ChatqWatcher)) {
        Write-Host '  the watcher did not start - chatqrun to try again, chatqrun -Foreground to see why' -ForegroundColor Yellow
    }
}

function Get-ChatqRowById {
    <#
    The index's row for a chat known by its id: the console picks chats from
    lists, so nothing fuzzy, and no Sync-ChatIndex on the window's thread.
    A Claude chat not in the index yet - one the limit has just cut off often
    is not - is described from its transcript: -Path, or found by -Cwd and
    id. Hidden (sidechain) chats are not rows. A Codex or Antigravity chat
    not in the index is described from -Path alone, when it is the chat -Id
    names.
    A Claude row whose file is gone is described from the transcript as well:
    Claude Code moves a chat's transcript when its project folder is renamed,
    and the index keeps the old path until it is synced again. Only when no
    transcript is found is that row returned, for its caller to say so.
    #>
    param([string]$Id, [string]$Provider, [string]$Path, [string]$Cwd)
    if (-not $Id) { return $null }
    $stale = $null
    foreach ($r in @(Get-ChatIndex)) {
        if ($r.Id -and $r.Id -eq $Id -and (-not $Provider -or $r.Provider -eq $Provider)) {
            if ($r.Hidden) { return $null }
            if ($r.Provider -ne 'claude' -or ($r.Path -and (Test-Path -LiteralPath $r.Path))) { return $r }
            $stale = $r
            break
        }
    }
    # A Codex or Antigravity chat not in the index is described the same way,
    # but only from its -Path (their transcripts do not move, and are not
    # found by folder and id), and only when it is the chat -Id names.
    $prov = if ($Provider) { $Provider.ToLowerInvariant() } else { 'claude' }
    if ($prov -notin 'claude', 'codex', 'antigravity', 'copilotcli') { return $null }
    $hasPath = [bool]($Path -and (Test-Path -LiteralPath $Path))
    if ($prov -ne 'claude' -and -not $hasPath) { return $null }
    $p = if ($hasPath) { $Path } else { Find-ChatOverlayTranscript $script:ChatClaudeHome $Cwd $Id }
    if (-not $p) { return $stale }
    $f = Get-Item -LiteralPath $p -EA SilentlyContinue
    if (-not $f) { return $stale }
    $rec = try { & $script:ChatProviders[$prov].Describe $f } catch { $null }
    if (-not $rec -or $rec.Hidden -or ($prov -ne 'claude' -and [string]$rec.Id -ne $Id)) { return $stale }
    [pscustomobject]@{
        Provider = $prov; Path = $f.FullName; Size = $f.Length; Mtime = $f.LastWriteTimeUtc.Ticks
        Id = $rec.Id; Title = $rec.Title; Titled = $rec.TitleSource; Group = $rec.Group; Hidden = $false
        When = $(if ($rec.When) { $rec.When.ToString('o') } else { $null }); First = @($rec.First); Last = @($rec.Last)
    }
}

function Invoke-ChatqContinueChats {
    <#
    "Continue from where you left off." for each chat the limit or a 529
    stopped - one New-ChatqJob each - for the console's Continue all and the
    overlay's reset ask. A chat that already has a job waiting or running is
    left alone and named in Had: a list is redrawn only on the next pass,
    and a second click would queue it twice. -Items: objects with Id, Title,
    Path and Cwd. Returns @{ Queued = the job records; Had = session ids;
    Fails = "title: why" }. The watcher is not asked: a caller does that
    once, when Queued is not empty.
    A chat a window's restart cut off (Why restart, Get-ChatRestartCutOffs)
    gets a prompt in place of the bare continue: one that says what the
    restart took with it (Get-ChatqRestartPrompt), since a background
    workflow or agent does not come back with the chat - in the chat's own
    mode all the same, and with its cut-off's message uuid (restartUuid),
    so the watcher drops it once the chat has moved on (Invoke-ChatqJob).
    #>
    param([object[]]$Items)
    $queued = [System.Collections.Generic.List[object]]::new()
    $had = [System.Collections.Generic.List[string]]::new()
    $fails = [System.Collections.Generic.List[string]]::new()
    $taken = @{}
    foreach ($j in @(Get-ChatqJobs)) { if ($j.state -in 'queued', 'running' -and $j.sessionId) { $taken[[string]$j.sessionId] = $true } }
    foreach ($i in @($Items)) {
        if (-not $i) { continue }
        $id = [string](Get-ChatField $i 'Id')
        $title = [string](Get-ChatField $i 'Title')
        if ($id -and $taken[$id]) { $had.Add($id); continue }
        $row = Get-ChatqRowById $id 'claude' ([string](Get-ChatField $i 'Path')) ([string](Get-ChatField $i 'Cwd'))
        if (-not $row) { $fails.Add("${title}: not found"); continue }
        $made = if ([string](Get-ChatField $i 'Why') -eq 'restart') {
            $u = [string](Get-ChatField $i 'LimitUuid')
            $set = @{}
            # "h<host pid>" stands in for a message with no uuid: nothing to
            # compare the chat's last message with
            if ($u -and $u -notmatch '^h\d+$') { $set['restartUuid'] = $u }
            New-ChatqJob -Row $row -Prompt (Get-ChatqRestartPrompt $i) -Kind prompt -Rule 'restart' -NoLinks -Set $set -LogNote 'after a restart'
        }
        else { New-ChatqJob -Row $row -Kind continue -Rule 'continue' }
        if ($made.Error) { $fails.Add("${title}: $($made.Error)") }
        else { $queued.Add($made.Job); $taken[$id] = $true }
    }
    return [pscustomobject]@{ Queued = $queued.ToArray(); Had = $had.ToArray(); Fails = $fails.ToArray() }
}

function Format-ChatqStopSay {
    # What -Stop says: 'stopping - within a few seconds'. With several jobs
    # run side by side (N above 1) and some going, it names them and says
    # each ends first - a stop cancels every run, and the watcher takes it
    # once the last has finished. Pure.
    param([string[]]$Running, [int]$Slots = 1)
    $run = @($Running | Where-Object { $_ })
    if ($Slots -le 1 -or -not $run.Count) { return 'stopping - within a few seconds' }
    $names = ($run | ForEach-Object { "#$_" }) -join ' '
    if ($run.Count -eq 1) { return "stopping - $names ends first, within a few seconds" }
    return "stopping - each of $names ends first, within a few seconds"
}

function Format-ChatqContinueSay {
    # What a Continue said it did, in the console and for the reset ask: how
    # many it queued, that they go ahead of the prompts waiting (Get-ChatqJobs
    # puts continues there) and one at a time - the watcher runs one job,
    # then the next, so chats one limit cut off are continued one after
    # another, never side by side. -Restart: every one of them is a chat a
    # window's restart cut off, which has no limit to wait for. -Slots: the
    # N the watcher runs with (state.json's when not given): the continues
    # are one per chat, so with N they go side by side - Format-ChatqGoWords,
    # 'one at a time' at 1 (words::continue_say in Rust). Pure.
    param([int]$Queued, [int]$Had, [switch]$Restart, [int]$Slots)
    if ($Slots -lt 1) { $Slots = Get-ChatqSlots }
    $go = Format-ChatqGoWords $Slots $Queued $Queued
    $how = if ($Queued -lt 1) { '' }
    elseif ($Restart) { ' ahead of the prompts waiting' + $(if ($Queued -gt 1) { " - $go" } else { '' }) }
    elseif ($Queued -gt 1) { " ahead of the prompts waiting - $go, each when its limit is over" } else { ' ahead of the prompts waiting - it goes when its limit is over' }
    return "queued $Queued continue$(if ($Queued -ne 1) { 's' })$how$(if ($Had) { "; $Had had one already" })"
}

function New-ChatqRemovedMark {
    # A waiting continue about to be removed marks the cut-off it was for as
    # answered, so auto-continue does not queue it again. An auto job's
    # marker is there from before its job; one you queued, or a prompt a run
    # left at the limit (retryAs), has none, and the next scan put it back
    # within seconds. The marker's path when this made it, for the caller to
    # take away where the job stays; $null where the chat's last turn is no
    # cut-off, or there is a marker already. Never throws.
    param($Job, [string]$By)
    if ([string]$Job.state -ne 'queued' -or ([string](Get-ChatField $Job 'kind') -ne 'continue' -and [string](Get-ChatField $Job 'retryAs') -ne 'continue')) { return $null }
    if ([string](Get-ChatField $Job 'provider') -notin '', 'claude') { return $null }
    $path = [string](Get-ChatField $Job 'path')
    if (-not $path) { return $null }
    try {
        $last = Get-ChatqLastTurn $path
        if (-not $last -or -not ($last.Limit -or $last.Overloaded)) { return $null }
        $sid = [string](Get-ChatField $Job 'sessionId')
        $cut = [pscustomobject]@{ Id = $sid; LimitUuid = [string]$last.Uuid; At = $last.At }
        $key = Get-ChatqCutKey $cut
        if (-not $key) { return $null }
        $utc = { param($x) if ($x) { $x.ToUniversalTime().ToString('o') } else { $null } }
        $made = New-ChatqAutoMarker $key ([ordered]@{
                at = (Get-ChatqStamp); answer = 'continue'; source = $By; seq = @($Job.seq); sessionId = $sid; cutUuid = (Get-ChatqCutId $cut)
                cutAt = (& $utc $last.At); resetsAt = $(if ($last.Limit) { & $utc $last.ResetsAt } else { $null }); jobId = [string]$Job.id
                why = $(if ($last.Limit) { 'limit' } else { 'overloaded' })
            })
        if ($made) { return (Join-Path $script:ChatqAutoDir "$key.json") }
    }
    catch {}
    return $null
}

function Remove-ChatqJob {
    # A job and everything it has: its file, prompt, log, and the copies of
    # its files - the originals were never touched - and a run's own
    # settings a watcher that died left (Invoke-ChatqRun). Not a running one.
    param($Job, [string]$By = 'chatqrm')
    # its state as the file has it now, not as the caller read it: the
    # watcher may have started it since
    # found by its id, so the file removed is the job's own, whatever it is
    # named; an id two files hold is no one job, and neither is touched
    $same = @(Get-ChatqJobsById ([string]$Job.id))
    if ($same.Count -gt 1) {
        Write-ChatqJobLog "#$($Job.seq) not removed - its id is in $($same.Count) job files $($script:ChatqDot) $($Job.title)"
        return $false
    }
    if ($same.Count) { $Job = $same[0] }
    $file = Get-ChatqJobPath $Job
    if ($Job.state -eq 'running') { return $false }
    # before its file goes: a scan between the two would queue it again
    $mark = New-ChatqRemovedMark $Job $By
    # its file first, and only on: a reader holding it open (the watcher,
    # a board write) is waited out, as Read-ChatqJson waits - and a file
    # that stays is said, never logged as removed
    for ($try = 1; $try -le 3 -and (Test-Path -LiteralPath $file); $try++) {
        Remove-Item -LiteralPath $file -Force -EA SilentlyContinue
        if (Test-Path -LiteralPath $file) { Start-Sleep -Milliseconds 100 }
    }
    if (Test-Path -LiteralPath $file) {
        if ($mark) { Remove-Item -LiteralPath $mark -Force -EA SilentlyContinue }
        return $false
    }
    foreach ($p in @((Get-ChatqPromptPath $Job), (Join-Path $script:ChatqLogDir "$($Job.id).jsonl"),
            (Join-Path $script:ChatqRunSettingsDir "$($Job.id).json"))) {
        # files only: a job with no promptFile names the queue folder
        if (Test-Path -LiteralPath $p -PathType Leaf) { Remove-Item -LiteralPath $p -Force -EA SilentlyContinue }
    }
    $ad = Get-ChatqAttachDir $Job
    if (Test-Path -LiteralPath $ad) { Remove-Item -LiteralPath $ad -Recurse -Force -EA SilentlyContinue }
    Write-ChatqJobLog "#$($Job.seq) removed by $By (was $($Job.state)) $($script:ChatqDot) $($Job.title)"
    return $true
}

function Stop-ChatqJobRun {
    # A running job stopped: 'cancelling' - a cancel file its watcher reads
    # within seconds - or 'failed', when no watcher is alive to read one:
    # the job was left running by one that died, and there is nothing to stop.
    # 'not running': it ended before the click, and what it ended with stands.
    param($Job)
    if ($Job.state -ne 'running') { return 'not running' }
    if (Test-ChatqWatcherAlive) {
        Save-ChatqText (Join-Path $script:ChatqQueueDir "$($Job.id).cancel") 'cancel'
        return 'cancelling'
    }
    Complete-ChatqJob $Job 'failed' ([pscustomobject]@{ kind = 'failed'; reason = 'cancelled - its watcher was already gone' }) 'cancelled'
    return 'failed'
}

function Set-ChatqJobFirst {
    # to the front of its lane: the latest one put first goes ahead
    param($Job)
    Set-ChatqProp $Job 'first' (Get-ChatqStamp)
    Save-ChatqJob $Job
}

function Set-ChatqJobRunAs {
    <#
    A waiting job's permission mode (-What mode) or model (-What model)
    changed before it sends, as the console's chips in its details pane
    do: '' puts back the chat's own - the mode it last ran in, its own
    model. A Codex job's mode is its sandbox: read-only, workspace-write or
    danger-full-access (Get-ChatqModeRefusal); its model goes out as -m.
    Returns why it could not, or $null. Only while it waits: the watcher
    reads both as the run starts.
    #>
    param($Job, [ValidateSet('mode', 'model')][string]$What, [string]$Value)
    # its state as the file has it now, not as the caller read it: the
    # watcher may have started it since, and a copy saved over that would
    # put a running job back in the queue (Remove-ChatqJob reads it so too)
    # (found by its id, so the file saved is its own; an id two files hold
    # is refused, as Remove-ChatqJob does)
    $same = @(Get-ChatqJobsById ([string]$Job.id))
    if ($same.Count -gt 1) { return "#$($Job.seq)'s id is in $($same.Count) job files - put that right first" }
    if ($same.Count) { $Job = $same[0] }
    if ($Job.state -ne 'queued') { return "#$($Job.seq) is $($Job.state) - its $What is fixed now" }
    $v = ([string]$Value).Trim()
    if ($What -eq 'model') {
        $no = Get-ChatqModelRefusal $v
        if ($no) { return $no }
        Set-ChatqProp $Job 'runModel' $(if ($v) { $v } else { $null })
    }
    else {
        $no = Get-ChatqModeRefusal $Job.provider $v
        if ($no) { return "#$($Job.seq) is a $(Format-ChatqProvider $Job.provider) chat's: $no" }
        Set-ChatqProp $Job 'mode' $(if ($v) { $v } else { $null })
    }
    # over its file only: one removed meanwhile is not made again
    if (-not (Save-ChatqJob $Job -Existing)) { return "#$($Job.seq) is gone" }
    $word = if ($What -eq 'mode' -and $Job.provider -eq 'codex') { 'sandbox' } else { $What }
    Write-ChatqJobLog "#$($Job.seq) $word $(if ($v) { $v } else { 'as the chat has it' }) $($script:ChatqDot) $($Job.title)"
    return $null
}

function Set-ChatqJobWhen {
    <#
    A waiting job's place changed, as the console's When dropdown does:
    now and first put it at the front of its lane (the console then has the
    watcher try a now), turn puts it back behind what is queued, a send past
    the usage reserve given up with it. Each drops the set time; whenSpare is
    never touched. Returns @{ Error; Dropped }: why it could not, or $null,
    and whether a set time still ahead was dropped. A repeating job keeps
    that time as repeatFrom, which Add-ChatqRepeat counts from. Only while
    it waits.
    #>
    param($Job, [ValidateSet('now', 'first', 'turn')][string]$When)
    # its state as the file has it now, found by its id, and an id two files
    # hold refused, as Set-ChatqJobRunAs does
    $same = @(Get-ChatqJobsById ([string]$Job.id))
    if ($same.Count -gt 1) { return [pscustomobject]@{ Error = "#$($Job.seq)'s id is in $($same.Count) job files - put that right first"; Dropped = $false } }
    if ($same.Count) { $Job = $same[0] }
    if ($Job.state -ne 'queued') { return [pscustomobject]@{ Error = "#$($Job.seq) is $($Job.state) - its place is fixed now"; Dropped = $false } }
    $at = ConvertTo-ChatqDate (Get-ChatField $Job 'notBefore')
    $dropped = [bool]($at -and $at -gt (Get-Date))
    if ($dropped -and (Get-ChatField $Job 'every')) { Set-ChatqProp $Job 'repeatFrom' (([datetime]$at).ToUniversalTime().ToString('o')) }
    Set-ChatqProp $Job 'first' $(if ($When -eq 'turn') { $null } else { Get-ChatqStamp })
    Set-ChatqProp $Job 'notBefore' $null
    if ($When -eq 'turn') { Set-ChatqProp $Job 'sendNow' $false }
    # over its file only: one removed meanwhile is not made again
    if (-not (Save-ChatqJob $Job -Existing)) { return [pscustomobject]@{ Error = "#$($Job.seq) is gone"; Dropped = $false } }
    return [pscustomobject]@{ Error = $null; Dropped = $dropped }
}

function Reset-ChatqJob {
    # A finished job queued again, as chatqrun <n> does. One whose prompt
    # already reached the chat goes as "continue", never the prompt twice.
    # Returns @{ Error; Landed }. -Mode: a Codex job's is a sandbox word
    # (Get-ChatqModeRefusal).
    param($Job, [string]$Mode)
    if ($Job.state -notin 'failed', 'needs-input', 'done', 'skipped') { return [pscustomobject]@{ Error = "#$($Job.seq) is $($Job.state) - nothing to requeue"; Landed = $false } }
    $no = Get-ChatqModeRefusal $Job.provider $Mode
    if ($no) { return [pscustomobject]@{ Error = "#$($Job.seq): $no"; Landed = $false } }
    if ($Mode) { Set-ChatqProp $Job 'mode' $Mode }
    # looked for from its start; a job that never started - cancelled during
    # its handover, given up while busy - from its end, as its prompt was
    # never sent: from nothing, any earlier turn of the chat opening with
    # the same words would read as the prompt landed, and it never would
    $from = Get-ChatField $Job 'startedAt'
    if (-not $from) { $from = Get-ChatField $Job 'endedAt' }
    # parked behind a question it never went in (Invoke-ChatqJob, behindAsk)
    $parked = [bool](Get-ChatField (Get-ChatField $Job 'result') 'behindAsk')
    $landed = -not $parked -and ($Job.state -in 'needs-input', 'done' -or $Job.retryAs -eq 'continue' -or
        (Test-ChatqPromptLanded $Job.path ([string](Read-ChatqPrompt $Job)) $from $Job.provider))
    Set-ChatqProp $Job 'retryAs' $(if ($landed) { 'continue' } else { 'full' })
    # asked for by you: sent even if the chat has moved on since
    Set-ChatqProp $Job 'autoContinue' $false
    Set-ChatqProp $Job 'deferUntil' $null
    Set-ChatqProp $Job 'deferredSince' $null
    # asked for by hand: the retry counts start over
    Set-ChatqProp $Job 'retryAt' $null
    Set-ChatqProp $Job 'noProgress' 0
    Set-ChatqProp $Job 'netRetries' 0
    if (Get-ChatField $Job 'limitTries') { Set-ChatqProp $Job 'limitTries' 0 }
    Set-ChatqJobState $Job 'queued' 'requeued'
    return [pscustomobject]@{ Error = $null; Landed = [bool]$landed }
}

function Get-ChatqJobFilesRefusal {
    # why a job can take no more files, or $null
    param($Job)
    if ($Job.state -ne 'queued') { return "#$($Job.seq) is $($Job.state) - files added now would go nowhere" }
    if ($Job.kind -eq 'continue') { return "#$($Job.seq) sends ""continue"" and nothing else - files would go nowhere" }
    return $null
}

function Add-ChatqJobFiles {
    # more files for a job still waiting - the screenshot that was forgotten.
    # Returns @{ Error; Files }.
    param($Job, $Sources, [switch]$Move)
    $no = Get-ChatqJobFilesRefusal $Job
    if ($no) { return [pscustomobject]@{ Error = $no; Files = @() } }
    $new = try { @(Save-ChatqAttachSources (Get-ChatqAttachDir $Job) $Sources -Move:$Move) }
    catch { return [pscustomobject]@{ Error = "a file could not be copied - nothing added: $($_.Exception.Message)"; Files = @() } }
    Write-ChatqJobLog "#$($Job.seq) +$($new.Count) file$(if ($new.Count -ne 1) { 's' }) $($script:ChatqDot) $($Job.title)"
    return [pscustomobject]@{ Error = $null; Files = $new }
}

# Deferred: DEFERRED.md "Run reply streamed into the console"
function Get-ChatqLogEntries {
    <#
    What a run did, from data/logs/<id>.jsonl, as @{ Type; Text } in order:
    init, denied, text (a reply), tool, result, error. -MaxBytes reads only
    the log's tail - a long run's stream runs to megabytes, and the console
    reads it on the window's thread. The user's own lines are skipped: they
    are the prompt, and tool output fed back.
    The log is read in 40 KB pieces, and a line is made a string only when
    it is kept: the user's lines - most of a long run's bytes - and lines
    over 1 MB are passed over as bytes. Read whole, a 10 MB log was a 20 MB
    string and its lines besides, on the large object heap.
    #>
    param($Job, [int]$MaxBytes = 0)
    $log = Join-Path $script:ChatqLogDir "$($Job.id).jsonl"
    if (-not (Test-Path -LiteralPath $log)) { return @() }
    $user = '{"type":"user"'
    $utf8 = [System.Text.Encoding]::UTF8
    $lines = [System.Collections.Generic.List[string]]::new()
    # not File.ReadLines: it shares only Read, and a running job's log is held
    # open for writing
    $fs = try { Open-ChatRead $log } catch { return @() }
    try {
        $len = $fs.Length
        $start = if ($MaxBytes -gt 0 -and $len -gt $MaxBytes) { $len - $MaxBytes } else { [int64]0 }
        $cutFirst = $start -gt 0   # the first line of a tail is cut in two
        $buf = [byte[]]::new(40KB)
        $at = $start       # where in the file $buf starts
        $lineAt = $start   # where the line being read starts
        $take = {
            # the line from $lineAt to -End, kept as a string or passed over
            param([int64]$End)
            $n = $End - $lineAt
            if ($cutFirst -or $n -le 0 -or $n -gt 1MB) { return }
            if ($lineAt -ge $at) {
                $off = [int]($lineAt - $at)
                if ($n -ge $user.Length -and $utf8.GetString($buf, $off, $user.Length) -eq $user) { return }
                $lines.Add($utf8.GetString($buf, $off, [int]$n))
                return
            }
            # begun in an earlier piece: read again from its start
            $back = $fs.Position
            try {
                if ($n -ge $user.Length -and (Read-ChatTextAt $fs $lineAt $user.Length) -eq $user) { return }
                $lines.Add((Read-ChatTextAt $fs $lineAt ([int]$n)))
            }
            finally { $null = $fs.Seek($back, [System.IO.SeekOrigin]::Begin) }
        }
        $null = $fs.Seek($start, [System.IO.SeekOrigin]::Begin)
        while (($got = $fs.Read($buf, 0, $buf.Length)) -gt 0) {
            # a byte order mark, as Read-ChatAllText's StreamReader dropped it
            if ($at -eq 0 -and $got -ge 3 -and $buf[0] -eq 0xEF -and $buf[1] -eq 0xBB -and $buf[2] -eq 0xBF) { $lineAt = 3 }
            $i = 0
            while ($i -lt $got -and ($nl = [Array]::IndexOf($buf, [byte]10, $i, $got - $i)) -ge 0) {
                . $take ($at + $nl)
                $cutFirst = $false
                $lineAt = $at + $nl + 1
                $i = $nl + 1
            }
            $at += $got
        }
        # the last line, its newline not yet written
        if ($lineAt -lt $at) { . $take $at }
    }
    catch { }
    finally { $fs.Dispose() }
    $d = $script:ChatqDot
    $out = [System.Collections.Generic.List[object]]::new()
    $add = { param($t, $x) $out.Add([pscustomobject]@{ Type = $t; Text = [string]$x }) }
    $agyPending = @{}   # step_index to the fragments of a step not yet DONE
    $copilotTools = @{}   # Copilot CLI's toolCallId to toolName
    foreach ($line in $lines) {
        $o = try { $line.TrimEnd([char]13) | ConvertFrom-Json } catch { continue }
        switch ($o.type) {
            'system' {
                if ($o.subtype -eq 'init') { & $add 'init' "session $($o.session_id) $d $($o.model) $d $($o.permissionMode) $d Claude Code $($o.claude_code_version)" }
                elseif ($o.subtype -eq 'permission_denied') { & $add 'denied' $o.tool_name }
            }
            'assistant' {
                foreach ($c in @($o.message.content)) {
                    if ($c.type -eq 'text' -and $c.text) { & $add 'text' $c.text }
                    elseif ($c.type -eq 'tool_use') {
                        $arg = if ($c.input.command) { $c.input.command } elseif ($c.input.file_path) { $c.input.file_path } elseif ($c.input.pattern) { $c.input.pattern } else { '' }
                        & $add 'tool' "$($c.name) $(([string]$arg -split "`n")[0])"
                    }
                }
            }
            'result' {
                # Copilot CLI's last line is a result too, with an exitCode
                # where Claude's has none
                if ($o.PSObject.Properties['exitCode']) {
                    $ms = Get-ChatField (Get-ChatField $o 'usage') 'sessionDurationMs'
                    $t = if ($ms) { [TimeSpan]::FromMilliseconds($ms).ToString('hh\:mm\:ss') } else { '' }
                    & $add 'result' "exit $($o.exitCode) $d $t"
                }
                else {
                    $t = if ($o.duration_ms) { [TimeSpan]::FromMilliseconds($o.duration_ms).ToString('hh\:mm\:ss') } else { '' }
                    & $add 'result' "$($o.subtype) $d $($o.num_turns) turns $d $t"
                }
            }
            'session.start' { & $add 'init' "session $(Get-ChatField (Get-ChatField $o 'data') 'sessionId') $d $(Get-ChatField (Get-ChatField $o 'data') 'selectedModel') $d Copilot CLI" }
            'session.resume' { & $add 'init' "session resumed $d $(Get-ChatField (Get-ChatField $o 'data') 'selectedModel') $d Copilot CLI" }
            'assistant.message' {
                $t = [string](Get-ChatField (Get-ChatField $o 'data') 'content')
                if ($t.Trim()) { & $add 'text' $t }
            }
            'tool.execution_start' {
                $cd = Get-ChatField $o 'data'
                $name = [string](Get-ChatField $cd 'toolName')
                $copilotTools[[string](Get-ChatField $cd 'toolCallId')] = $name
                $ca = Get-ChatField $cd 'arguments'
                $arg = Get-ChatField $ca 'command'
                if (-not $arg) { $arg = Get-ChatField $ca 'path' }
                $first = ([string]$arg -split "`n")[0]
                & $add 'tool' $(if ($first) { "$name $first" } else { $name })
            }
            'tool.execution_complete' {
                $cd = Get-ChatField $o 'data'
                $ce = Get-ChatField $cd 'error'
                if ([string](Get-ChatField $ce 'code') -eq 'denied') { & $add 'denied' $copilotTools[[string](Get-ChatField $cd 'toolCallId')] }
                elseif (Get-ChatField $ce 'message') { & $add 'error' (Get-ChatField $ce 'message') }
            }
            'session.error' { & $add 'error' (Get-ChatField (Get-ChatField $o 'data') 'message') }
            'item.completed' {
                if ($o.item.type -eq 'agent_message') { & $add 'text' $o.item.text }
                elseif ($o.item.type -eq 'command_execution') { & $add 'tool' $o.item.command }
            }
            'turn.failed' { & $add 'error' $o.error.message }
            'error' { & $add 'error' $o.message }
        }
        # agy's lines have no type: a string `event` (init, step_update,
        # result) keys them, and a Claude stream_event line, whose `event` is
        # an object, stays Claude's. An agent_response's text arrives as
        # fragments over several lines (Get-ChatqAgyStepText), so a step is
        # shown whole when it is DONE; the stream does not carry the prompt
        # (its user_input step has no text) or a duration worth showing
        # (duration_seconds on a resumed chat counts from the chat's last
        # prompt). A run's end names what Get-ChatqAgyOutcome would: timed
        # out, the error, what agy refused; the result entry closes the run.
        $agyEvent = Get-ChatField $o 'event'
        if ($agyEvent -is [string]) {
            switch ($agyEvent) {
                'init' {
                    $agyPending.Clear()
                    & $add 'init' "session $(Get-ChatField $o 'conversation_id') $d $(Get-ChatField (Get-ChatField $o 'init') 'cwd') $d Antigravity"
                }
                'step_update' {
                    $agyStep = Get-ChatField $o 'step_update'
                    $agyType = [string](Get-ChatField $agyStep 'step_type')
                    if ($agyType -eq 'agent_response') {
                        $agyText = Get-ChatqAgyStepText $agyPending $agyStep
                        if ($agyText) { & $add 'text' $agyText }
                    }
                    elseif ($agyType -eq 'tool') {
                        $agyState = [string](Get-ChatField $agyStep 'state')
                        if ($agyState -eq 'DONE' -or $agyState -eq 'ERROR') {
                            $agyInfo = Get-ChatField $agyStep 'tool_info'
                            $agyParams = Get-ChatField $agyInfo 'parameters'
                            $agyArg = Get-ChatField $agyParams 'CommandLine'
                            if (-not $agyArg) { $agyArg = Get-ChatField $agyParams 'Path' }
                            $agyFirst = ([string]$agyArg -split "`n")[0]
                            $agyName = [string](Get-ChatField $agyStep 'tool_name')
                            & $add 'tool' $(if ($agyFirst) { "$agyName $agyFirst" } else { $agyName })
                            $agyWhy = Get-ChatField (Get-ChatField $agyInfo 'error') 'message'
                            if ($agyState -eq 'ERROR' -and $agyWhy) { & $add 'error' $agyWhy }
                        }
                    }
                }
                'result' {
                    $agyRes = Get-ChatField $o 'result'
                    $agyErr = Get-ChatField $agyRes 'error'
                    if ([string](Get-ChatField $agyRes 'finished_reason') -eq 'print_timeout') { & $add 'error' 'timed out' }
                    elseif ($agyErr) { & $add 'error' $agyErr }
                    foreach ($agyName in @(Get-ChatqAgyDenied $agyRes)) { & $add 'denied' $agyName }
                    & $add 'result' "$(Get-ChatField $agyRes 'status') $d $(Get-ChatField $agyRes 'num_turns') turns"
                }
            }
        }
    }
    return $out.ToArray()
}

function Request-ChatqWatcher {
    <#
    Start-ChatqWatcher for a window's thread, which it must never put to
    sleep. The wake goes first - 'poke' (look again) or 'now' (stop waiting),
    one write, as Start-ChatqWatcher does - and a process is started only
    when none holds the lock. Whether one came up is for
    Test-ChatqWatcherRequest to say, on a later tick.
    #>
    param([ValidateSet('poke', 'now')][string]$Wake = 'poke')
    $alive = [bool](Test-ChatqWatcherAlive)
    Send-ChatqWake $Wake
    $spawned = if ($alive) { $false } else { [bool](Start-ChatqWatcherProcess) }
    return [pscustomobject]@{ Alive = $alive; Spawned = $spawned; Respawned = $false; At = (Get-Date) }
}

function Test-ChatqWatcherRequest {
    <#
    What came of a Request-ChatqWatcher: 'up' once a watcher holds the lock,
    'waiting' for up to 10 s, then 'failed'. A watcher running when poked may
    have been on its way out - it had found the queue empty and not yet let
    go - so one gone with jobs still queued is started again, once. With
    nothing queued a watcher ends at once, so not seeing it is no failure.
    #>
    param($Request, [bool]$Queued)
    if (-not $Request) { return 'none' }
    if (Test-ChatqWatcherAlive) { return 'up' }
    if (-not $Queued) { return 'up' }
    if ($Request.Alive -and -not $Request.Respawned) {
        $Request.Respawned = $true
        $Request.Spawned = [bool](Start-ChatqWatcherProcess)
        $Request.At = Get-Date
        return 'waiting'
    }
    if (((Get-Date) - $Request.At).TotalSeconds -lt 10) { return 'waiting' }
    return 'failed'
}

#endregion

function chatq {
    <#
    .SYNOPSIS
    Queue a prompt for a chat - an existing one, or a new one with -New. It is
    sent when the usage limit resets.
    .DESCRIPTION
    Picks the chat now, while you are here to see the pick, and hands the job to
    a background watcher that sends it once the limit has reset - into the chat
    itself, in the permission mode that chat last used. Without -Prompt an
    editor tab opens for the prompt; save and close it to queue.

    chatq <n> opens queued prompt n in the editor instead, and chatq alone shows
    the cheat sheet and the queue.

    chatq -New <folder> queues it for a new Claude chat in that folder instead:
    its first run makes the chat, which then takes prompts like any other.
    .PARAMETER Target
    Part or all of a chat title, or a session id. Tab completes titles. With
    -New, the new chat's name - left out, the prompt's first line names it.
    .PARAMETER New
    A new Claude chat in this folder (. for the one you are in), rather than
    an existing chat. Its first run is claude -p with an id chosen now, so
    afterwards chatq <first 8 of that id> writes to it and claude --resume
    opens it; VS Code's chat list does not show chats started that way.
    With -Provider antigravity it is an agy chat instead: its first run is
    agy -p with no --conversation, and the job takes the id agy names. With
    -Provider copilotcli it is a Copilot CLI chat, its id chosen now as a
    Claude one's.
    .PARAMETER Prompt
    The prompt, instead of writing it in the editor.
    .PARAMETER Use
    A saved prompt (chatprompts -Save) by name, instead of -Prompt: its text
    is the prompt, wherever -Prompt works. Tab completes names. Not with
    -Prompt. With -Every each repeat takes the saved prompt as it is then
    (its own text if it was removed), so a hand edit of one copy's prompt
    (chatq <n>) changes that run only; otherwise the job keeps the text it
    was queued with.
    .PARAMETER Continue
    Send "Continue from where you left off." - for a chat the limit cut off.
    .PARAMETER Mode
    Run in this permission mode instead of the one the chat last used. A
    Claude chat's, an Antigravity chat's (default, plan or acceptEdits), or a
    Copilot CLI chat's (default, plan or bypassPermissions); a Codex chat
    takes -Sandbox.
    .PARAMETER Sandbox
    A Codex chat's: run in this sandbox - read-only, workspace-write or
    danger-full-access - instead of the one it last used. It stays with the
    chat, wider or narrower: the run records it, and later jobs take it as
    the chat's own.
    .PARAMETER At
    Not before this time (13:00 - tomorrow if already past).
    .PARAMETER In
    Not before this long from now (90m, 2h, 1d).
    .PARAMETER Every
    Repeat the prompt: 2h or 90m (15 minutes or more), daily 09:00, weekdays
    09:00 (Mon-Fri) or mon,thu 09:00, local time. The first run is the next
    such time, or -At / -In; when a run ends, done or failed, the next copy
    is queued for the time after - one copy only, however many were missed
    while the PC slept. chatqrm on the waiting copy, or chatqrun -Stop on a
    running one, ends it. Not with -New, -Continue, -Attach or -Paste.
    .PARAMETER WhatIf
    Show which chat would be picked, queue nothing.
    .PARAMETER Model
    Run this one job on another model (claude --model / codex -m / agy
    --model). Without it the chat keeps its own, which is what a resume
    does anyway.
    .PARAMETER First
    Put the job at the front of the queue instead of the back.
    .PARAMETER Attach
    Files to send with the prompt - images, text, code, PDF - comma-separated.
    They are copied into the job now, so moving or editing the originals
    changes nothing. Codex gets images as real attachments (-i); everything
    else, and everything for Claude, is named in the prompt for it to open.
    .PARAMETER Paste
    Take what is on the clipboard now: a screenshot, files copied in Explorer,
    or text. Text becomes the prompt, or is added under the one given. In the
    editor tab, Ctrl+V pastes an image into the prompt too.
    .PARAMETER AutoContinue
    What becomes of a chat the usage limit cuts off. With no title, the
    switch for every chat: ask (the default) - once the limit is over, the
    overlay says how many chats it cut off, and continues them if you say
    so; on - "continue" is queued for each by itself, a minute after the
    reset; off - they are only marked. With a title or a job number, that
    chat's own: always (continued even with the switch on ask or off),
    never, or default (follow the switch). Run it on its own - it queues
    nothing.
    .PARAMETER Reserve
    Keep part of the 5-hour and weekly usage windows free for your own work:
    queued jobs - auto-continue's too, bar one sent now - wait while a window
    has that much used, until it resets. 5h=20,week=15 keeps 20% of the 5-hour
    window and 15% of the week (1 to 99 each, either one alone); off clears
    it. It reads the overlay's usage figure, so with none fresh nothing waits.
    Run it on its own - it queues nothing.
    .PARAMETER Checkpoint
    A checkpoint before the usage limit, for Claude chats on Windows: once the
    5-hour or the weekly window is that used (50 to 99, 90 is a good one), a
    chat at work is told - once per window - to write a short handoff note as
    a message of its own, and the "continue" sent after the reset quotes that
    note, which a turn cut off in the middle of a tool call resumes much
    better from. off clears it (the default). The hook that tells is in the
    Claude Code plugin chatq-ask, so new chats have it and a VS Code window
    needs a reload for the chats open in it. It reads the overlay's usage
    figure, so with none fresh no chat is told. Run it on its own - it
    queues nothing.
    .PARAMETER WhenSpare
    Run this job only in the last minutes of the current Claude 5-hour usage
    window, while that window still has quota left (under the reserve, when
    one is set), so quota that would reset unused gets used. -WhenSpare
    alone is the last 30 minutes; -WhenSpare 45 the last 45 (5 to 120). Until
    then the job stays queued and chatqlist says "waits for spare quota, from
    14:20". It reads the overlay's usage figure, so with none fresh it waits
    - it never runs blind - and chatqlist says why. For a Claude chat; Codex
    has its own limit, so a Codex job is refused. With -Every, each repeat
    waits for spare quota too. The minutes are read from the line as typed
    (any shortening of the name too, -WhenS 45); from a splat or a wrapper
    there is no line, so it is 30 and says so.
    .EXAMPLE
    chatq 'Parser rewrite and plugin unification' -Prompt 'Also update the changelog'
    .EXAMPLE
    chatq card redesign -WhatIf
    .EXAMPLE
    chatq 'Card layout redesign' -Prompt 'Match these two mock-ups' -Attach .\a.png, .\b.png
    .EXAMPLE
    chatq 'Card layout redesign' -Prompt 'What is wrong in this screenshot?' -Paste
    .EXAMPLE
    chatq -New . 'Release notes' -Prompt 'Draft the 0.11 release notes from CHANGELOG.md'
    .EXAMPLE
    chatq -New D:\src\site -Attach .\mock.png -At 13:00
    .EXAMPLE
    chatq 'Release notes' -Prompt 'Summarise yesterday''s commits' -Every 'weekdays 09:00'
    .EXAMPLE
    chatq -AutoContinue off
    .EXAMPLE
    chatq 'Parser rewrite' -AutoContinue never
    .EXAMPLE
    chatq -Reserve '5h=20,week=15'
    .EXAMPLE
    chatq -Checkpoint 90
    .PARAMETER Worktree
    With -New: the new chat's first run starts in a git worktree of its own,
    on a branch of its own - chatq/<n>-<name>, from HEAD of the folder's
    repository as it is when the job runs - so it never edits the files of a
    chat open in the main checkout. The worktree is made beside the repo, in
    <repo>.chatq-worktrees, when the job first runs; the chat stays in it, so
    later prompts for it (and an -Every series on it) run there too. Only
    HEAD's files are in it: your uncommitted changes, untracked and ignored
    files (.env, node_modules), submodules and LFS objects are not set up or
    copied - except, as with claude --worktree, the git-ignored files that
    a .worktreeinclude at the repository's top names (gitignore syntax), when
    HEAD's own rules ignore them too. jobs.log says what was copied and what
    could not be. Claude Code's own checks that keep a chat out of the main
    checkout are not there - a prompt naming absolute paths there can still
    edit it. The job's end names the branch (chatqlist, jobs.log, the done
    and failed alerts). Refused for an existing chat - a transcript is filed
    under the folder it ran in, so it cannot move to a worktree and stay the
    same chat - and for a folder that is not in a git repository with a
    commit. Nothing is removed by itself: chatqlist -Worktrees shows them,
    chatqrm -Worktrees removes the clean ones of finished jobs.
    .EXAMPLE
    chatq 'Parser rewrite' -Prompt 'Run the full test suite and fix what fails' -WhenSpare 45
    .EXAMPLE
    chatq -New D:\src\site 'Fix the parser' -Prompt 'Make the failing parser tests pass' -Worktree
    #>
    param(
        [Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Target,
        [string]$Prompt,
        [switch]$Continue,
        [ValidateSet('default', 'acceptEdits', 'auto', 'bypassPermissions', 'manual', 'dontAsk', 'plan')][string]$Mode,
        [ValidateSet('read-only', 'workspace-write', 'danger-full-access')][string]$Sandbox,
        [string]$At,
        [string]$In,
        [ValidateSet('claude', 'codex', 'antigravity', 'copilotcli')][string[]]$Provider,
        [switch]$AllProjects,
        [switch]$WhatIf,
        [string]$Model,
        [switch]$First,
        [string[]]$Attach,
        [switch]$Paste,
        [ValidateSet('on', 'ask', 'off', 'always', 'never', 'default')][string]$AutoContinue,
        [string]$New,
        [string]$Reserve,
        [string]$Checkpoint,
        [string]$Every,
        [string]$Use,
        [switch]$WhenSpare,
        [switch]$Worktree
    )
    Set-StrictMode -Off
    # chatq -Reserve: a setting, not a job (src/queue.ps1), alone like -AutoContinue
    if ($PSBoundParameters.ContainsKey('Reserve')) {
        Invoke-ChatqReserveCommand -Value $Reserve -Given @($PSBoundParameters.Keys)
        return
    }
    # chatq -Checkpoint: a setting too (src/queue.ps1), alone as -Reserve is
    if ($PSBoundParameters.ContainsKey('Checkpoint')) {
        Invoke-ChatqCheckpointCommand -Value $Checkpoint -Given @($PSBoundParameters.Keys)
        return
    }
    # chatq -AutoContinue: a setting, not a job (src/auto-continue.ps1).
    # Refused beside anything that would queue, so a prompt typed with it is
    # never taken as queued.
    if ($PSBoundParameters.ContainsKey('AutoContinue')) {
        Invoke-ChatqAutoCommand -Value $AutoContinue -Target ((@($Target) -join ' ').Trim()) -Given @($PSBoundParameters.Keys) -WhatIf:$WhatIf -Provider $Provider -AllProjects:$AllProjects
        return
    }
    # before -New too: its editor path (New-ChatqJobRecord) has no model check of its own
    $no = Get-ChatqModelRefusal $Model
    if ($no) { Write-Host "  $no - nothing queued" -ForegroundColor Yellow; return }
    # -Use: the saved text becomes -Prompt, for everything below (-New, the
    # pick, the job) - which reads PSBoundParameters to know a prompt was given
    $useName = $null
    if ($PSBoundParameters.ContainsKey('Use')) {
        if ($PSBoundParameters.ContainsKey('Prompt')) { Write-Host '  -Use is the prompt - not with -Prompt; nothing queued' -ForegroundColor Yellow; return }
        $saved = if (Test-ChatqPromptName $Use) { Find-ChatqSavedPrompt $Use }
        if (-not $saved) { Write-Host "  no saved prompt '$Use' - chatprompts lists them; nothing queued" -ForegroundColor Yellow; return }
        $Prompt = $saved.Text
        $PSBoundParameters['Prompt'] = $Prompt
        $useName = $saved.Name
    }
    # -Every: refused before anything is read or picked. Files move into the
    # first job only, and a new chat is made once - neither repeats.
    # $repeat, not $every: variable names are case-blind, so that is -Every.
    $repeat = $null
    if ($PSBoundParameters.ContainsKey('Every')) {
        if ($PSBoundParameters.ContainsKey('New') -or $Continue -or $Attach -or $Paste) {
            Write-Host '  -Every repeats a prompt for an existing chat - not with -New, -Continue, -Attach or -Paste; nothing queued' -ForegroundColor Yellow
            return
        }
        try { $repeat = ConvertFrom-ChatqEvery $Every } catch { Write-Host "  $($_.Exception.Message) - nothing queued" -ForegroundColor Yellow; return }
    }
    # -WhenSpare [<minutes>]: a switch, so the number typed after it has
    # landed among the words of -Target; Resolve-ChatqWhenSpare takes it out
    # (read from the line as typed, so a splat or wrapper gets 30 and a note)
    $spareMin = $null
    if ($WhenSpare) {
        $sp = Resolve-ChatqWhenSpare $Target $MyInvocation.Line $MyInvocation.OffsetInLine $MyInvocation.MyCommand.Parameters
        if ($sp.Error) { Write-Host "  $($sp.Error) - nothing queued" -ForegroundColor Yellow; return }
        if ($sp.Note) { Write-Host "     $($sp.Note)" -ForegroundColor DarkGray }
        $spareMin = $sp.Minutes
        $Target = $sp.Target
    }
    $t = (@($Target) -join ' ').Trim()
    # chatq -New <folder>: no chat to pick - one is made. Relative to the
    # shell's folder, which is not the process's (Set-Location moves only
    # the first).
    if ($PSBoundParameters.ContainsKey('New')) {
        if ($Sandbox) {
            $what = if (@($Provider) -contains 'antigravity') { 'a new Antigravity chat takes -Mode' }
            elseif (@($Provider) -contains 'copilotcli') { 'a new Copilot CLI chat takes -Mode' }
            else { 'a new chat is a Claude chat, which takes -Mode' }
            Write-Host "  -Sandbox is for a Codex chat - $what" -ForegroundColor Yellow
            return
        }
        $dir = if (([string]$New).Trim()) { try { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($New) } catch { $New } } else { '' }
        $pass = @{ Folder = $dir; Name = $t; Prompt = $Prompt; PromptGiven = $PSBoundParameters.ContainsKey('Prompt'); Mode = $Mode; Model = $Model; At = $At; In = $In
            First = $First; Attach = $Attach; Paste = $Paste; WhatIf = $WhatIf; Continue = $Continue; Provider = $Provider }
        if ($spareMin) { $pass.WhenSpare = $spareMin }
        if ($Worktree) { $pass.Worktree = $true }
        Invoke-ChatqNewChat @pass
        return
    }
    # -Worktree is a new chat's: an existing chat is filed under the folder it
    # runs in (Claude Code's transcript slug), so a resume from a worktree is
    # not the same chat's and is not proved to run there at all
    if ($Worktree) {
        Write-Host '  -Worktree is for a new chat - chatq -New <folder> -Worktree. An existing chat is filed under the folder it runs in, so it cannot move to a worktree and stay the same chat; nothing queued' -ForegroundColor Yellow
        return
    }
    if (-not $t) { Write-ChatqCheatSheet; Write-ChatqList; return }

    # chatq 3 - open queued prompt 3
    if ($t -match '^#?\d{1,4}$' -and -not $PSBoundParameters.ContainsKey('Prompt') -and -not $Continue) {
        $job = Find-ChatqJob $t
        if ($job -and $spareMin) { Write-Host "  -WhenSpare is for a job being queued - chatq $($job.seq) only opens one; nothing changed" -ForegroundColor Yellow; return }
        if ($job -and $repeat) { Write-Host "  -Every is for a job being queued - chatq $($job.seq) only opens one; nothing changed" -ForegroundColor Yellow; return }
        # chatq 3 -Attach / -Paste - add to it: the screenshot that was
        # forgotten. Only while it waits, and only files - text belongs in the
        # prompt, which chatq 3 opens.
        if ($job -and ($Attach -or $Paste)) {
            $no = Get-ChatqJobFilesRefusal $job
            if ($no) { Write-Host "  $no" -ForegroundColor Yellow; return }
            $got = Read-ChatqAttachSources $Attach -Paste:$Paste
            foreach ($s in @($got.Skipped)) { Write-Host "     skipped $s - only files go, not folders" -ForegroundColor DarkGray }
            if ($got.Error) { Write-Host "  $($got.Error) - nothing added" -ForegroundColor Yellow; return }
            if ($got.Text) { Write-Host "  the clipboard holds text, not files - chatq $($job.seq) opens the prompt to paste it in" -ForegroundColor Yellow; return }
            $add = Add-ChatqJobFiles $job $got
            if ($add.Error) { Write-Host "  $($add.Error)" -ForegroundColor Yellow; return }
            Write-Host "  #$($job.seq) '$($job.title)' now has $(Format-ChatqAttachSummary @(Get-ChatqAttachments $job))" -ForegroundColor Green
            Write-ChatqBoard
            return
        }
        if ($job) {
            $p = Get-ChatqPromptPath $job
            Write-Host "  #$($job.seq) '$($job.title)' $($script:ChatqDot) $($job.state) $($script:ChatqDot) $p" -ForegroundColor DarkGray
            if ($job.state -ne 'queued') { Write-Host '  already sent - editing it changes nothing now' -ForegroundColor DarkGray }
            elseif ($job.kind -eq 'continue') { Write-Host '  a -Continue job always sends "continue" - the file is only for show' -ForegroundColor DarkGray }
            $af = @(Get-ChatqAttachments $job)
            if ($af) { Write-Host "  $(Format-ChatqAttachSummary $af) $($script:ChatqDot) $(Get-ChatqAttachDir $job)" -ForegroundColor DarkGray }
            if (Test-Path -LiteralPath $p -PathType Leaf) { Invoke-ChatqEditor $p -NoWait }
            return
        }
    }
    try { $notBefore = ConvertFrom-ChatqWhen $At $In } catch { Write-Host "  $($_.Exception.Message)" -ForegroundColor Yellow; return }
    # a repeating job's first run is the schedule's next time unless -At / -In
    if ($repeat -and -not $notBefore) { $notBefore = Get-ChatqEveryNext $repeat (Get-Date) }

    # The files and the clipboard before the pick: text pasted as the prompt
    # should weigh in on which chat it is for, as a typed one does.
    if (($Attach -or $Paste) -and $Continue) {
        Write-Host '  -Continue sends "continue" and nothing else - give the files with -Prompt instead' -ForegroundColor Yellow
        return
    }
    $read = Read-ChatqPromptSources -Attach $Attach -Paste:$Paste -Prompt $Prompt -Given ($PSBoundParameters.ContainsKey('Prompt'))
    if ($read.Error) { Write-Host "  $($read.Error) - nothing queued" -ForegroundColor Yellow; return }
    $got = $read.Got; $Prompt = $read.Prompt; $given = $read.Given; $textNote = $read.Note

    $res = Resolve-ChatqTarget $t $(if ($given) { $Prompt } else { '' }) $Provider -AllProjects:$AllProjects
    if ($res.Error) { Write-Host "  $($res.Error)" -ForegroundColor Yellow; return }
    Write-ChatqPick $res
    # -Mode is a Claude chat's, -Sandbox a Codex one's: the one that does
    # not fit the chat picked is refused, never stored and then ignored
    $runAs = if ($res.Row.Provider -eq 'codex') { $Sandbox } else { $Mode }
    if ($res.Row.Provider -eq 'codex' -and $Mode) { Write-Host "  a Codex chat runs in a sandbox, not a mode - -Sandbox read-only, workspace-write or danger-full-access; nothing queued" -ForegroundColor Yellow; return }
    if ($res.Row.Provider -ne 'codex' -and $Sandbox) { Write-Host "  -Sandbox is for a Codex chat - $(if ($res.Row.Provider -eq 'antigravity') { 'an Antigravity' } elseif ($res.Row.Provider -eq 'copilotcli') { 'a Copilot CLI' } else { 'a Claude' }) chat takes -Mode; nothing queued" -ForegroundColor Yellow; return }
    # Codex has its own limit, which the spare-quota wait does not read
    # Deferred: DEFERRED.md "Spare quota for an Antigravity job"
    if ($spareMin -and $res.Row.Provider -ne 'claude') { Write-Host "  -WhenSpare is for a Claude chat - $(Format-ChatqProvider $res.Row.Provider) has its own limit; nothing queued" -ForegroundColor Yellow; return }
    Write-ChatqPromptHint $t $res -HasPrompt:$given -Continue:$Continue
    $info = Get-ChatqJobInfo $res.Row
    if ($info.Error) { Write-Host "     $($info.Error)" -ForegroundColor Yellow; return }
    Write-ChatqJobInfo $info $runAs -Continue:$Continue $res.Row.Provider
    if ($Model) { Write-Host "     model $Model for this run (the chat's own: $(if ($info.Model) { $info.Model } else { 'unknown' }))" -ForegroundColor DarkGray }
    if ($textNote) { Write-Host "     $textNote" -ForegroundColor DarkGray }
    Write-ChatqPendingFiles $got
    if ($spareMin) { Write-Host "     runs only in the last $spareMin min of the 5h window, while it has quota left" -ForegroundColor DarkGray }
    if ($WhatIf) { Write-Host '     -WhatIf: nothing queued' -ForegroundColor DarkGray; return }

    $how = @{ Mode = $runAs; Model = $Model; NotBefore = $notBefore; First = $First; Typed = $t }
    if ($Continue -or $given) {
        $set = if ($repeat) { @{ Set = @{ every = $repeat.Text } } } else { @{} }
        if ($repeat -and $useName) { $set.Set.use = $useName }
        if ($spareMin) { if (-not $set.Set) { $set.Set = @{} }; $set.Set.whenSpare = $spareMin }
        $made = New-ChatqShellJob -Row $res.Row -Prompt $Prompt -Kind $(if ($Continue) { 'continue' } else { 'prompt' }) -Info $info -Sources $got -Resolve $res @how @set
        if ($made.Error) { Write-ChatqNotMade $made; return }
        $job = $made.Job
        $missed = $made.Missed
    }
    else {
        # The editor. The slot writes the prompt file, header and all, and
        # that file holds the job's number for as long as the tab stays open.
        # The files go in before the tab opens: a copy that fails - one moved
        # or locked since it was checked - then stops the job before a word of
        # it has been typed, rather than after.
        $mine = Test-ChatqJobMine $got 'prompt' ''
        $slot = New-ChatqShellSlot $res.Row -Mine $mine
        if (-not $slot) { return }
        if (-not (Initialize-ChatqEditorSlot $slot $got)) { return }
        Invoke-ChatqEditor $slot.Path
        $text = Read-ChatqEditorSlot $slot
        if (-not $text) { return }
        # relevance was scored on the title alone - now the prompt can weigh in.
        # Not over to the other provider's chat with a -Mode or -Sandbox
        # given: that one would not fit it.
        if ($res.Rule -like '*/relevance') {
            $res2 = Resolve-ChatqTarget $t $text $Provider -AllProjects:$AllProjects
            if (-not $res2.Error -and $res2.Row.Path -ne $res.Row.Path -and (-not $runAs -or $res2.Row.Provider -eq $res.Row.Provider)) {
                $info2 = Get-ChatqJobInfo $res2.Row
                if (-not $info2.Error) {
                    Write-ChatqPick $res2 '  re-picked with the prompt ->'
                    Write-ChatqJobInfo $info2 $runAs -Continue:$Continue $res2.Row.Provider
                    $res = $res2; $info = $info2
                    $slot.File = Get-ChatqPromptFileName $slot.Seq $res.Row.Title $slot.File
                    $new = Join-Path $script:ChatqQueueDir $slot.File
                    Move-Item -LiteralPath $slot.Path -Destination $new -Force
                    $slot.Path = $new
                }
            }
        }
        $set = [ordered]@{}
        if ($repeat) { $set.every = $repeat.Text }
        if ($spareMin) { $set.whenSpare = $spareMin }
        $made = Register-ChatqShellJob -Slot $slot -Row $res.Row -Info $info -Resolve $res -Set $set -Mine $mine @how
        if ($made.Error) { Write-ChatqNotMade $made; return }
        $job = $made.Job
        $missed = $made.Missed
    }
    Write-ChatqQueued $job $missed
}

function Get-ChatqPromptsPath { Join-Path $script:ChatqData 'prompts.json' }

function Get-ChatqSavedPrompts {
    # data/prompts.json as a list of @{ Name; Text; Saved } (Saved a local
    # [datetime] or $null), in file order; none when the file is missing or
    # unreadable
    $o = Read-ChatqJson (Get-ChatqPromptsPath)
    if (-not $o) { return }
    foreach ($p in $o.PSObject.Properties) {
        $text = [string](Get-ChatField $p.Value 'text')
        if ($text.Trim()) { [pscustomobject]@{ Name = $p.Name; Text = $text; Saved = (ConvertTo-ChatqDate (Get-ChatField $p.Value 'saved')) } }
    }
}

function Find-ChatqSavedPrompt {
    # one saved prompt by name, case-blind, or $null
    param([string]$Name)
    return (@(Get-ChatqSavedPrompts) | Where-Object { $_.Name -eq $Name } | Select-Object -First 1)
}

function Test-ChatqPromptName {
    # 1-40 of letters, digits . _ -
    param([string]$Name)
    return [bool]($Name -match '^[A-Za-z0-9._-]{1,40}$')
}

function Save-ChatqSavedPrompts {
    # $All: the list Get-ChatqSavedPrompts gives, written whole and atomically
    param($All)
    $store = [ordered]@{}
    foreach ($p in @($All)) {
        $when = if ($p.Saved) { $p.Saved } else { Get-Date }
        $store[$p.Name] = [ordered]@{ text = $p.Text; saved = $when.ToUniversalTime().ToString('o') }
    }
    Save-ChatqJson (Get-ChatqPromptsPath) $store
}

function chatprompts {
    <#
    .SYNOPSIS
    Saved prompts: keep a prompt under a name, queue or send it by name.
    .DESCRIPTION
    Without arguments lists the saved prompts - name, first line, the day
    saved. chatprompts <name> prints one whole. chatq -Use <name> sends one
    wherever -Prompt would (an existing chat, -New, -Every, -In, -At). The
    text is copied into the job as any prompt is, so saving it again later
    changes no job already queued - except a -Every series, which each time
    takes the saved prompt as it is then (its own text if that is removed).
    They live in data/prompts.json.
    .PARAMETER Save
    Save the prompt under this name (letters, digits . _ -, up to 40; case
    does not matter, a name saved again is overwritten). The text follows
    (blank space around it is trimmed); without it the editor opens, as
    chatq's does with no -Prompt.
    .PARAMETER Remove
    Delete the saved prompt of this name.
    .PARAMETER Name
    With no switch: the prompt to print. With -Save: the text to save.
    .EXAMPLE
    chatprompts -Save review 'Review the diff since the last commit and list what is wrong'
    .EXAMPLE
    chatprompts -Save standup
    .EXAMPLE
    chatprompts review
    .EXAMPLE
    chatprompts -Remove review
    .LINK
    chatq
    #>
    param(
        [Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Name,
        [string]$Save,
        [string]$Remove
    )
    Set-StrictMode -Off
    $word = (@($Name) -join ' ').Trim()
    $all = @(Get-ChatqSavedPrompts)
    $bad = { param($n) Write-Host "  '$n' is not a name - 1 to 40 letters, digits, . _ or -; nothing changed" -ForegroundColor Yellow }
    # words after a name are text only with -Save; anywhere else they are a slip
    if (@($Name).Count -gt 1 -and -not $PSBoundParameters.ContainsKey('Save')) {
        Write-Host "  one name at a time - '$word' is more than one; nothing changed" -ForegroundColor Yellow; return
    }
    if ($PSBoundParameters.ContainsKey('Save') -and $PSBoundParameters.ContainsKey('Remove')) {
        Write-Host '  -Save and -Remove do not go together; nothing changed' -ForegroundColor Yellow; return
    }
    if ($PSBoundParameters.ContainsKey('Remove')) {
        if (-not (Test-ChatqPromptName $Remove)) { & $bad $Remove; return }
        $had = $all | Where-Object { $_.Name -eq $Remove } | Select-Object -First 1
        if (-not $had) { Write-Host "  no saved prompt '$Remove' - chatprompts lists them" -ForegroundColor Yellow; return }
        Save-ChatqSavedPrompts @($all | Where-Object { $_.Name -ne $Remove })
        Write-Host "  removed '$($had.Name)'" -ForegroundColor Green
        return
    }
    if ($PSBoundParameters.ContainsKey('Save')) {
        if (-not (Test-ChatqPromptName $Save)) { & $bad $Save; return }
        $old = $all | Where-Object { $_.Name -eq $Save } | Select-Object -First 1
        $text = $word
        if (-not $text) {
            # the editor: a file under data/, holding the old text when it is overwritten
            $file = Join-Path $script:ChatqData "prompt-$([guid]::NewGuid().ToString('N').Substring(0, 8)).md"
            Save-ChatqText $file $(if ($old) { $old.Text } else { '' })
            Write-Host '     write the prompt in the editor tab, then save and close it (empty = cancel)' -ForegroundColor DarkGray
            try {
                Invoke-ChatqEditor $file
                $text = ([System.IO.File]::ReadAllText($file, [System.Text.Encoding]::UTF8)).Trim([char]0xFEFF).Trim()
            }
            finally { Remove-Item -LiteralPath $file -Force -EA SilentlyContinue }
        }
        if (-not $text) { Write-Host '  an empty prompt - nothing saved' -ForegroundColor Yellow; return }
        $new = [pscustomobject]@{ Name = $Save; Text = $text; Saved = (Get-Date) }
        Save-ChatqSavedPrompts @(@($all | Where-Object { $_.Name -ne $Save }) + $new)
        Write-Host "  $(if ($old) { 'overwrote' } else { 'saved' }) '$Save' $($script:ChatqDot) use it with chatq -Use $Save" -ForegroundColor Green
        return
    }
    if ($word) {
        $p = Find-ChatqSavedPrompt $word
        if (-not $p) { Write-Host "  no saved prompt '$word' - chatprompts lists them" -ForegroundColor Yellow; return }
        Write-Host "  $($p.Name)" -ForegroundColor Cyan
        Write-Host $p.Text
        return
    }
    if (-not $all) {
        Write-Host '  no saved prompts - chatprompts -Save <name> <text> keeps one' -ForegroundColor DarkGray
        return
    }
    $width = try { [Math]::Max(40, $Host.UI.RawUI.WindowSize.Width - 1) } catch { 100 }
    $nameW = [Math]::Min(40, ($all | ForEach-Object { $_.Name.Length } | Measure-Object -Maximum).Maximum)
    # 2 + name + 2 + first line + 2 + date 10
    $room = $width - $nameW - 16
    foreach ($p in ($all | Sort-Object Name)) {
        $first = @($p.Text -split '\r?\n' | Where-Object { $_.Trim() })[0].Trim()
        $day = if ($p.Saved) { $p.Saved.ToString('yyyy-MM-dd') } else { '' }
        Write-Host "  $(Format-ChatCell $p.Name $nameW)  " -NoNewline -ForegroundColor Cyan
        Write-Host "$(Format-ChatCell $first $room)  $day" -ForegroundColor DarkGray
    }
}

function Write-ChatqPendingFiles {
    # what -Attach and -Paste read (Read-ChatqAttachSources), before it is
    # copied in: the files and a pasted screenshot, and a word when that is
    # a lot for one run
    param($Got)
    if (-not $Got) { return }
    $pending = @(foreach ($s in $Got.Files) { Get-Item -LiteralPath $s })
    if ($Got.Image) { $pending += [pscustomobject]@{ Name = 'clip.png'; Length = $Got.Image.Length } }
    if (-not $pending) { return }
    Write-Host "     with $(Format-ChatqAttachSummary $pending)" -ForegroundColor DarkGray
    $bytes = ($pending | Measure-Object -Property Length -Sum).Sum
    if ($pending.Count -gt $script:ChatqAttachWarnCount -or $bytes -gt $script:ChatqAttachWarnBytes) {
        Write-Host '     that is a lot for one run - every file costs context, and usage' -ForegroundColor Yellow
    }
}

function Read-ChatqPromptSources {
    # -Attach and -Paste for chatq and chatq -New: read, each folder skipped
    # said, the clipboard's text made the prompt or put under the one given.
    # Returns @{ Error; Got; Prompt; Given; Note }
    param([string[]]$Attach, [switch]$Paste, [string]$Prompt, [bool]$Given)
    $got = $null
    $note = $null
    if ($Attach -or $Paste) {
        $got = Read-ChatqAttachSources $Attach -Paste:$Paste
        foreach ($s in @($got.Skipped)) { Write-Host "     skipped $s - only files go, not folders" -ForegroundColor DarkGray }
        if ($got.Error) { return [pscustomobject]@{ Error = $got.Error } }
    }
    if ($got -and $got.Text) {
        if ($Given) { $Prompt = $Prompt.TrimEnd() + "`n`n" + $got.Text; $note = "the clipboard's text goes under the prompt" }
        else { $Prompt = $got.Text; $Given = $true; $note = "the clipboard's text is the prompt" }
    }
    return [pscustomobject]@{ Error = $null; Got = $got; Prompt = $Prompt; Given = $Given; Note = $note }
}

function Initialize-ChatqEditorSlot {
    # chatq's and chatq -New's editor, up to the tab: the files into the slot
    # first - a copy that fails takes the prompt file back, is said, and gives
    # $false - then what to do in the tab. The editor stays its caller's call:
    # what it prints is never captured here.
    param($Slot, $Got)
    if ($Got) {
        try { $null = Save-ChatqAttachSources $Slot.Dir $Got }
        catch {
            Remove-Item -LiteralPath $Slot.Path -Force -EA SilentlyContinue
            Write-Host "  a file could not be copied - nothing queued: $($_.Exception.Message)" -ForegroundColor Yellow
            return $false
        }
    }
    Write-Host '     write the prompt in the editor tab, then save and close it (empty = cancel)' -ForegroundColor DarkGray
    Write-Host '     Ctrl+V there pastes a screenshot into it, and it goes with the prompt' -ForegroundColor DarkGray
    return $true
}

function Read-ChatqEditorSlot {
    # the prompt written in a slot's tab, header left out; left empty, the
    # slot's file and folder go, it is said, and $null comes back
    param($Slot)
    $text = Remove-ChatqPromptHeader ([System.IO.File]::ReadAllText($Slot.Path, [System.Text.Encoding]::UTF8))
    if ($text) { return $text }
    Remove-Item -LiteralPath $Slot.Path -Force -EA SilentlyContinue
    Remove-Item -LiteralPath $Slot.Dir -Recurse -Force -EA SilentlyContinue
    Write-Host '  cancelled - nothing queued' -ForegroundColor DarkGray
    return $null
}

function Invoke-ChatqNewChat {
    <#
    chatq -New: a prompt for a Claude chat that does not exist yet, in
    -Folder - the console's + New chat, from a shell; -Provider antigravity
    or copilotcli for an agy or Copilot CLI chat instead (-Worktree is
    Claude's alone). -Name - what chatq
    takes after the folder, its positional words - is its title, else the
    prompt's first line. The prompt comes from -Prompt, the
    clipboard's text (-Paste) or the editor tab, and the files from -Attach
    and -Paste, as for any chat; -Mode, -Model, -At, -In, -First and
    -WhatIf as well. A given prompt is New-ChatqShellJob -Kind new; with the
    editor the slot is made first, as chatq's own, and the title taken
    from the first line once the tab closes. -Folder is absolute already:
    chatq resolves it against the shell's folder. Prints as chatq does.
    #>
    param([string]$Folder, [string]$Name, [string]$Prompt, [switch]$PromptGiven, [string]$Mode, [string]$Model, [string]$At, [string]$In,
        [switch]$First, [string[]]$Attach, [switch]$Paste, [switch]$WhatIf, [switch]$Continue, [string[]]$Provider, [int]$WhenSpare, [switch]$Worktree)
    if ($Continue) { Write-Host '  a new chat has nothing to continue - give it a prompt, or leave -Prompt off for the editor' -ForegroundColor Yellow; return }
    # one provider: none or claude is a Claude chat, antigravity an agy one,
    # copilotcli a Copilot CLI one
    $provs = @($Provider | Where-Object { $_ } | ForEach-Object { ([string]$_).ToLowerInvariant() } | Select-Object -Unique)
    if ($provs.Count -gt 1) { Write-Host '  a new chat is one provider''s - give -Provider claude, antigravity or copilotcli, not both' -ForegroundColor Yellow; return }
    if ($provs.Count -and $provs[0] -notin 'claude', 'antigravity', 'copilotcli') { Write-Host '  a new chat is a Claude chat - start a Codex one in Codex' -ForegroundColor Yellow; return }
    $prov = if ($provs.Count) { $provs[0] } else { 'claude' }
    if ($Worktree -and $prov -ne 'claude') { Write-Host '  -Worktree is for a Claude chat - nothing queued' -ForegroundColor Yellow; return }
    # Get-ChatqSpareHold waits only a Claude job, so an agy one would run at once
    # Deferred: DEFERRED.md "Spare quota for an Antigravity job"
    if ($WhenSpare -and $prov -ne 'claude') { Write-Host "  -WhenSpare is for a Claude chat - $(Format-ChatqProvider $prov) has its own limit; nothing queued" -ForegroundColor Yellow; return }
    $no = Get-ChatqModeRefusal $prov $Mode
    if ($no) { Write-Host "  $no - nothing queued" -ForegroundColor Yellow; return }
    if (-not ([string]$Folder).Trim()) { Write-Host "  -New takes the new chat's folder - chatq -New . for the one you are in" -ForegroundColor Yellow; return }
    try { $notBefore = ConvertFrom-ChatqWhen $At $In } catch { Write-Host "  $($_.Exception.Message)" -ForegroundColor Yellow; return }
    $read = Read-ChatqPromptSources -Attach $Attach -Paste:$Paste -Prompt $Prompt -Given ([bool]$PromptGiven)
    if ($read.Error) { Write-Host "  $($read.Error) - nothing queued" -ForegroundColor Yellow; return }
    $got = $read.Got; $Prompt = $read.Prompt; $given = $read.Given; $textNote = $read.Note
    if ($given -and -not ([string]$Prompt).Trim()) { Write-Host '  empty prompt - nothing queued' -ForegroundColor Yellow; return }
    # as the phone's new chat: nothing that would break a line or a file name
    $title = (([string]$Name) -replace '[\p{Cc}\p{Cf}]', ' ').Trim()
    $nt = Get-ChatqNewChatTarget -Cwd $Folder -Title $title -Prompt $(if ($given) { $Prompt } else { '' }) -Provider $prov
    if ($nt.Error) { Write-Host "  $($nt.Error) - nothing queued" -ForegroundColor Yellow; return }
    $row = $nt.Row
    $info = $nt.Info
    # -Worktree: refused now, with nothing queued, for a folder no worktree
    # can start from; the same look is taken again when the job runs
    $wtBase = $null
    if ($Worktree) {
        $wtBase = Get-ChatqWorktreeBase $info.Cwd -WithDirty
        if ($wtBase.Error) { Write-Host "  $($wtBase.Error); nothing queued" -ForegroundColor Yellow; return }
    }
    $named = if ($title) { "'$title'" } elseif ($given) { "'$($row.Title)' (its first line)" } else { '- named by the prompt''s first line' }
    Write-Host "  -> a new chat $named  $prov" -ForegroundColor Cyan
    Write-ChatqJobInfo $info $Mode -Provider $prov -New
    $wtField = $null
    if ($wtBase) {
        $h7 = $wtBase.Head.Substring(0, [Math]::Min(7, $wtBase.Head.Length))
        $of = if ($wtBase.HeadName) { "HEAD of $($wtBase.HeadName)" } else { 'a detached HEAD' }
        Write-Host "     in a worktree of its own: a new branch chatq/<n>-<name> from $of ($h7 now), beside the repo in $($wtBase.Home)" -ForegroundColor DarkGray
        if ($wtBase.Dirty) { Write-Host "     its $($wtBase.Dirty) uncommitted change$(if ($wtBase.Dirty -ne 1) { 's' }) here $(if ($wtBase.Dirty -ne 1) { 'stay' } else { 'stays' }) out of it - it starts from HEAD" -ForegroundColor Yellow }
        $wtField = [pscustomobject][ordered]@{ from = $info.Cwd; repo = $wtBase.Main; sub = $wtBase.Sub }
    }
    if ($Model) { Write-Host "     model $Model for this run" -ForegroundColor DarkGray }
    if ($textNote) { Write-Host "     $textNote" -ForegroundColor DarkGray }
    Write-ChatqPendingFiles $got
    if ($WhenSpare) { Write-Host "     runs only in the last $WhenSpare min of the 5h window, while it has quota left" -ForegroundColor DarkGray }
    if ($WhatIf) { Write-Host '     -WhatIf: nothing queued' -ForegroundColor DarkGray; return }

    $how = @{ Mode = $Mode; Model = $Model; NotBefore = $notBefore; First = $First }
    if ($given) {
        $set = if ($WhenSpare) { @{ Set = @{ whenSpare = $WhenSpare } } } else { @{} }
        if ($wtField) { if (-not $set.Set) { $set.Set = @{} }; $set.Set.worktree = $wtField }
        $made = New-ChatqShellJob -Kind new -Provider $prov -Cwd $info.Cwd -Title $title -Prompt $Prompt -Sources $got @how @set
        if ($made.Error) { Write-ChatqNotMade $made; return }
        Write-ChatqQueued $made.Job $made.Missed
        return
    }
    # the editor, as chatq's own: the slot - and the files - before the tab
    $leaf = Split-Path $info.Cwd -Leaf
    $mine = Test-ChatqJobMine $got 'new' $prov
    $slot = New-ChatqShellSlot $row $(if ($title) { $title } else { "a new chat in $(if ($leaf) { $leaf } else { $info.Cwd })" }) -Mine $mine
    if (-not $slot) { return }
    if (-not (Initialize-ChatqEditorSlot $slot $got)) { return }
    Invoke-ChatqEditor $slot.Path
    $text = Read-ChatqEditorSlot $slot
    if (-not $text) { return }
    if (-not $title) {
        # named now the prompt is written; its file is renamed to match, as
        # chatq's re-pick does
        $row.Title = Format-ChatqNewChatTitle $text
        $slot.File = Get-ChatqPromptFileName $slot.Seq $row.Title $slot.File
        $to = Join-Path $script:ChatqQueueDir $slot.File
        Move-Item -LiteralPath $slot.Path -Destination $to -Force
        $slot.Path = $to
        Write-Host "     named '$($row.Title)', its first line" -ForegroundColor DarkGray
    }
    $set = [ordered]@{}
    if ($WhenSpare) { $set.whenSpare = $WhenSpare }
    if ($wtField) { $set.worktree = $wtField }
    $made = Register-ChatqShellJob -Slot $slot -Row $row -Info $info -Kind new -Set $set -Mine $mine @how
    if ($made.Error) { Write-ChatqNotMade $made; return }
    Write-ChatqQueued $made.Job $made.Missed
}

function Write-ChatqQueued {
    # chatq's last words on a job it queued - its number, when it sends and
    # why, its files - then the watcher started and the board written
    param($Job, $Missed)
    $seq = $job.seq
    # what the prompt links to in data/queue: an image pasted in the tab.
    # None missed can come as $null (New-ChatqJob's), which @() would make
    # one blank line of.
    foreach ($x in @($Missed | Where-Object { $_ })) { Write-Host "     could not take in $x - it goes without it" -ForegroundColor Yellow }
    $files = @(Get-ChatqAttachments $job)

    $jobs = @(Get-ChatqJobs)
    # the watcher's own view if it is running - it knows about an overload -
    # else a scan of the transcripts
    $blocks = Get-ChatqBlocks
    $eta = (Get-ChatqEta $jobs $blocks)[$job.id]
    $b = $blocks[(Get-ChatqLane $job)]
    # Codex has no status page read: its outage is a backoff alone
    $why = if ($b -and $b.Type -eq 'overloaded' -and $job.provider -eq 'claude') { ' (Claude is overloaded - watching status.claude.com)' }
    elseif ($b -and $b.Type -eq 'overloaded') { " ($(Format-ChatqProvider $job.provider) is overloaded - tried again after 1, 2, 5, 10, then every 15 min)" }
    elseif ($b -and $b.Until) { " ($($b.Type) limit resets $(Format-ChatqClockTime $b.Until))" }
    else { ' (not limited right now)' }
    Write-Host "  queued #$seq  sends $eta$why" -ForegroundColor Green
    if ($files) { Write-Host "     $(Format-ChatqAttachSummary $files)" -ForegroundColor DarkGray }
    $every = [string](Get-ChatField $job 'every')
    if ($every) { Write-Host "     $(Format-ChatqEvery $every) - chatqrm $seq or chatqrun -Stop ends the series" -ForegroundColor DarkGray }
    if ($job.kind -eq 'new') {
        # VS Code's chat list never shows a chat claude -p started (README,
        # Chats Claude Code hides): say how it is reached instead
        $sid = [string]$job.sessionId
        if ($job.provider -eq 'antigravity') {
            # agy names the chat when its first run starts: no id to give yet
            Write-Host '     its first run makes the chat; agy --conversation <id> opens it once chatq has the id (chatqlog shows it; chatfind <words> -Provider antigravity finds the chat from its folder)' -ForegroundColor DarkGray
        }
        elseif ($job.provider -eq 'copilotcli') {
            Write-Host "     its first run makes the chat; then chatq $($sid.Substring(0, 8)) writes to it, and copilot --resume=$sid opens it in a terminal" -ForegroundColor DarkGray
        }
        else {
            Write-Host "     its first run makes the chat; then chatq $($sid.Substring(0, 8)) writes to it, and claude --resume $sid opens it in a terminal" -ForegroundColor DarkGray
        }
        if (Get-ChatField $job 'worktree') { Write-Host '     it runs in a worktree of its own - chatqlist names the branch once it is made' -ForegroundColor DarkGray }
    }
    if (-not (Start-ChatqWatcher)) {
        Write-Host '  the watcher did not start - chatqrun to try again, chatqrun -Foreground to see why' -ForegroundColor Yellow
    }
    Write-ChatqBoard
}

function Write-ChatqWorktreeList {
    # chatqlist -Worktrees: one row for each worktree chatq made
    # (data/worktrees.json), what it holds now, and what became of its job
    $entries = @(Get-ChatqWorktreeEntries | Sort-Object { [int]$_.seq })
    Write-Host ''
    if (-not $entries.Count) {
        Write-Host "  no worktrees of chatq's - chatq -New <folder> -Worktree makes one" -ForegroundColor DarkGray
        Write-Host ''
        return
    }
    $jobs = @(Get-ChatqJobs)
    foreach ($e in $entries) {
        $st = Get-ChatqWorktreeStatus $e
        $job = @($jobs | Where-Object { [string]$_.id -eq [string]$e.jobId } | Select-Object -First 1)
        $state = if ($job.Count) { [string]$job[0].state } else { 'job removed' }
        $work = if ($st.Error -and -not $st.Exists) { 'folder gone' } elseif ($st.Error) { "git: $($st.Error)" } else { Format-ChatqWorktreeWork $st }
        $color = if ($st.Error -or $st.Changes) { 'Yellow' } else { 'Gray' }
        Write-Host "  #$($e.seq) $($e.branch)  $work  $state  $($e.Path)" -ForegroundColor $color
    }
    Write-Host '  chatqrm -Worktrees removes those of finished jobs with no uncommitted changes; a branch with commits stays' -ForegroundColor DarkGray
    Write-Host '  "folder gone": deleted by hand, chatqrm -Worktrees prunes it; "job removed": its job was; "git: ...": git could not say' -ForegroundColor DarkGray
    Write-Host ''
}

function Remove-ChatqWorktrees {
    <#
    chatqrm -Worktrees: the worktrees chatq made that are done with. One is
    kept while its job - or any later job of its chat - is queued, running or
    needs input, or failed before its chat was made (which chatqrun sends
    again into the same worktree); while its chat is open; while it holds an
    uncommitted change; and while a file .worktreeinclude copied in has been
    changed there. A skipped job, or one already removed, is no reason.
    Ignored files (build output, a .env) are not changes: they go with the
    folder, and the line says how many. Its branch is deleted only
    when it has no commit of its own. Never --force: git's own refusal (a
    locked file, a submodule) keeps it, said.
    #>
    $entries = @(Get-ChatqWorktreeEntries | Sort-Object { [int]$_.seq })
    if (-not $entries.Count) { Write-Host "  no worktrees of chatq's" -ForegroundColor DarkGray; return }
    $jobs = @(Get-ChatqJobs)
    $live = @(try { Get-ChatqLiveSessions $null -RegistryOnly } catch { @() })
    foreach ($e in $entries) {
        $tag = "#$($e.seq) $($e.branch)"
        # the job that made it, and every later job of its chat (chatq <n>, a
        # phone reply, an -Every series, a continue): each has its folder here.
        # skipped and cancelled-by-removal jobs never ran in it - not a reason.
        $under = ([string]$e.Path).TrimEnd('\', '/') + '\'
        $mine = @($jobs | Where-Object {
                [string]$_.id -eq [string]$e.jobId -or ($e.sessionId -and [string]$_.sessionId -eq [string]$e.sessionId) -or
                ([string]$_.cwd + '\').StartsWith($under, [System.StringComparison]::OrdinalIgnoreCase) })
        $keptFor = $null
        foreach ($m in $mine) {
            $s = [string]$m.state
            $who = if ([string]$m.id -eq [string]$e.jobId) { 'its job' } else { "job #$($m.seq) of its chat" }
            if ($s -in 'queued', 'running') { $keptFor = "$who is still $s" }
            elseif ($s -eq 'needs-input') { $keptFor = "$who needs input" }
            elseif ($s -eq 'failed' -and (Test-ChatqFreshChat $m)) { $keptFor = "$who failed before its chat was made - chatqrun $($m.seq) sends it again there" }
            if ($keptFor) { break }
        }
        if ($keptFor) { Write-Host "  kept ${tag}: $keptFor" -ForegroundColor DarkGray; continue }
        if ($e.sessionId -and @($live | Where-Object { [string](Get-ChatField $_ 'SessionId') -eq [string]$e.sessionId }).Count) {
            Write-Host "  kept ${tag}: its chat is open" -ForegroundColor DarkGray
            continue
        }
        $st = Get-ChatqWorktreeStatus $e
        $gone = -not $st.Exists
        if ($st.Error -and -not $gone) { Write-Host "  kept ${tag}: git: $($st.Error)" -ForegroundColor Yellow; continue }
        if ($st.Changes) {
            Write-Host "  kept ${tag}: $($st.Changes) uncommitted change$(if ($st.Changes -ne 1) { 's' }) - commit or discard them in $($e.Path)" -ForegroundColor Yellow
            continue
        }
        # a .worktreeinclude copy is ignored, so not a change to git - but one
        # edited here would go with the folder
        $edited = @(if (-not $gone) { Get-ChatqWorktreeEditedCopies $e })
        if ($edited.Count) {
            $n = $edited.Count
            Write-Host "  kept ${tag}: $n file$(if ($n -ne 1) { 's' }) .worktreeinclude copied in $(if ($n -ne 1) { 'have' } else { 'has' }) changed ($($edited[0])$(if ($n -gt 1) { ', ...' })) - save what you need, then delete $(if ($n -ne 1) { 'them' } else { 'it' }) in $($e.Path)" -ForegroundColor Yellow
            continue
        }
        $git = if ($gone) { Invoke-ChatqGit ([string]$e.repo) @('worktree', 'prune') } else { Invoke-ChatqGit ([string]$e.repo) @('worktree', 'remove', [string]$e.Path) }
        if ($git.Code -ne 0) { Write-Host "  kept ${tag}: git: $(Get-ChatqGitLine $git)" -ForegroundColor Yellow; continue }
        # the branch: gone with the worktree only if it never got a commit
        $st2 = Get-ChatqWorktreeStatus $e
        $said = if ($st2.Error) { "branch $($e.branch) kept: $($st2.Error)" }
        elseif ($st2.Commits -gt 0) { "branch $($e.branch) kept: $($st2.Commits) commit$(if ($st2.Commits -ne 1) { 's' })" }
        elseif ($st2.Tip -ne [string]$e.base) { "branch $($e.branch) kept: its tip is not the commit it started from" }
        else {
            $del = Invoke-ChatqGit ([string]$e.repo) @('branch', '-D', [string]$e.branch)
            if ($del.Code -eq 0) { 'branch deleted, it had no commits' } else { "branch $($e.branch) kept: git: $(Get-ChatqGitLine $del)" }
        }
        Set-ChatqWorktreeEntry ([string]$e.Path) $null
        # the folder beside the repo goes once it holds no worktree
        try { [System.IO.Directory]::Delete((Split-Path ([string]$e.Path) -Parent), $false) } catch {}
        if ($gone) { Write-Host "  #$($e.seq) $($e.branch): its folder was gone - pruned, dropped from chatqlist -Worktrees; $said" -ForegroundColor DarkGray }
        else {
            # ignored files (build output, a .env) are not changes but go with the folder
            $ign = if ($st.Ignored) { "; $($st.Ignored) ignored path$(if ($st.Ignored -ne 1) { 's' }) went with it" } else { '' }
            Write-Host "  removed worktree $tag - $said$ign" -ForegroundColor DarkGray
        }
    }
}

function chatqlist {
    <#
    .SYNOPSIS
    What is queued, when it sends, and what already ran.
    .PARAMETER Board
    Open the live board (data/queue.md) in VS Code - Ctrl+Shift+V there for the
    preview, which follows every change. Long prompts fold away.
    .PARAMETER All
    Include every finished job, not just the last day's.
    .PARAMETER Worktrees
    The worktrees chatq made for chatq -New -Worktree jobs: the branch, what
    it holds now (commits, uncommitted changes), its job's state and its
    folder. chatqrm -Worktrees removes the clean ones of finished jobs.
    #>
    param([switch]$Board, [switch]$All, [switch]$Worktrees)
    Set-StrictMode -Off
    if ($Worktrees) { Write-ChatqWorktreeList; return }
    if ($Board) {
        Write-ChatqBoard
        Invoke-ChatqEditor $script:ChatqBoardPath -NoWait
        Write-Host '  opened data/queue.md - Ctrl+Shift+V there for the live preview' -ForegroundColor DarkGray
        return
    }
    Write-ChatqList -All:$All
}

function chatqrm {
    <#
    .SYNOPSIS
    Drop queued jobs by number or id. -Force cancels one that is running.
    .PARAMETER Finished
    Drop every job that is done, skipped, failed or needs input.
    .PARAMETER Worktrees
    Remove the worktrees chatq made (chatq -New -Worktree) whose job is over,
    whose chat is not open, that hold no uncommitted change and no changed
    copy of a .worktreeinclude file. A branch is deleted only if it has no
    commits of its own; one with commits stays. Nothing else is touched. On
    its own.
    #>
    param([Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Ref, [switch]$Force, [switch]$Finished, [switch]$Worktrees)
    Set-StrictMode -Off
    if ($Worktrees) {
        if (@($Ref | Where-Object { $_ }).Count -or $Force -or $Finished) { Write-Host '  -Worktrees removes worktrees and nothing else - run it on its own' -ForegroundColor Yellow; return }
        Remove-ChatqWorktrees
        return
    }
    $jobs = @(Get-ChatqJobs)
    $targets = if ($Finished) { @($jobs | Where-Object { $_.state -in 'done', 'skipped', 'failed', 'needs-input' }) }
    else { @(foreach ($r in @($Ref)) { $j = Find-ChatqJob $r $jobs; if ($j) { $j } else { Write-Host "  no job $r" -ForegroundColor Yellow } }) }
    if (-not $targets) { if (-not $Ref -and -not $Finished) { Write-Host '  usage: chatqrm <n> [-Force] | chatqrm -Finished' -ForegroundColor DarkGray }; return }
    foreach ($j in $targets) {
        if ($j.state -eq 'running') {
            if (-not $Force) { Write-Host "  #$($j.seq) is running - chatqrm $($j.seq) -Force cancels it" -ForegroundColor Yellow; continue }
            $stop = Stop-ChatqJobRun $j
            if ($stop -eq 'cancelling') {
                Write-Host "  #$($j.seq) cancelling - stopped within a few seconds" -ForegroundColor DarkGray
                continue
            }
            if ($stop -eq 'not running') { Write-Host "  #$($j.seq) had already ended - chatqrm $($j.seq) removes it" -ForegroundColor DarkGray; continue }
            Write-Host "  #$($j.seq) was left running by a watcher that stopped - marked failed" -ForegroundColor DarkGray
            Write-Host "    chatqrm $($j.seq) removes it, chatqrun $($j.seq) sends it again" -ForegroundColor DarkGray
            continue
        }
        if (Remove-ChatqJob $j) {
            Write-Host "  removed #$($j.seq) '$($j.title)'" -ForegroundColor DarkGray
            # its worktree is the work's: it stays, with its branch, until clean
            $wtr = Get-ChatField $j 'worktree'
            if ([string](Get-ChatField $wtr 'branch') -and (Test-Path -LiteralPath ([string]$wtr.path))) {
                Write-Host "     its worktree stays: branch $($wtr.branch) in $($wtr.path) - chatqrm -Worktrees removes it once clean" -ForegroundColor DarkGray
            }
        }
        else { Write-Host "  #$($j.seq) could not be removed - it started running, or its file is in use" -ForegroundColor Yellow }
    }
    Write-ChatqBoard
}

function chatqrun {
    <#
    .SYNOPSIS
    Start the watcher, requeue a job, skip the wait, or stop.
    .PARAMETER Ref
    A failed or needs-input job to queue again. One whose prompt already reached
    the chat is sent as "continue" rather than twice.
    .PARAMETER Now
    Stop waiting for the reset: probe now, and send if the limit is over.
    .PARAMETER Foreground
    Run the watcher in this console and watch what it does.
    .PARAMETER Stop
    Stop the watcher. A running job is cut off and marked failed.
    .PARAMETER Mode
    With a job number: requeue it in this permission mode. A Claude job's,
    an Antigravity job's (default, plan or acceptEdits), or a Copilot CLI
    job's (default, plan or bypassPermissions).
    .PARAMETER Sandbox
    With a Codex job's number: requeue it in this sandbox - read-only,
    workspace-write or danger-full-access.
    .PARAMETER First
    With a job number: put it at the front of the queue - a queued one moves
    up, a finished one is requeued there.
    #>
    param(
        [Parameter(Position = 0)][string]$Ref,
        [switch]$Now, [switch]$Foreground, [switch]$Stop,
        [ValidateSet('default', 'acceptEdits', 'auto', 'bypassPermissions', 'manual', 'dontAsk', 'plan')][string]$Mode,
        [ValidateSet('read-only', 'workspace-write', 'danger-full-access')][string]$Sandbox,
        [switch]$First
    )
    Set-StrictMode -Off
    if ($Stop) {
        # Listening for phone replies stops too, and before data/stop is
        # written: while the window is open every new shell - and a watcher
        # on its way out - starts a watcher to listen. The next alert that
        # can be answered opens it again.
        $closed = Close-ChatqReplyWindow
        if (-not (Test-ChatqWatcherAlive)) {
            Write-Host "  the watcher is not running$(if (-not $closed) { ' - data/replies.json could not be written, so a new shell may start one to listen for phone replies' })" -ForegroundColor DarkGray
            return
        }
        Save-ChatqText $script:ChatqStopPath 'stop'
        Write-Host "  $(Format-ChatqStopSay @(Get-ChatqJobs | Where-Object { $_.state -eq 'running' } | ForEach-Object { [string]$_.seq }) (Get-ChatqSlots))" -ForegroundColor DarkGray
        return
    }
    if ($Ref) {
        $j = Find-ChatqJob $Ref
        if (-not $j) { Write-Host "  no job $Ref" -ForegroundColor Yellow; return }
        # -Mode for a Claude job, -Sandbox for a Codex one, as chatq takes them
        if ($j.provider -eq 'codex' -and $Mode) { Write-Host "  #$($j.seq) is a Codex chat's - it runs in a sandbox: -Sandbox read-only, workspace-write or danger-full-access" -ForegroundColor Yellow; return }
        if ($j.provider -ne 'codex' -and $Sandbox) { Write-Host "  #$($j.seq) is $(if ($j.provider -eq 'antigravity') { 'an Antigravity' } elseif ($j.provider -eq 'copilotcli') { 'a Copilot CLI' } else { 'a Claude' }) chat's - -Sandbox is for a Codex one; it takes -Mode" -ForegroundColor Yellow; return }
        if ($First -and $j.state -eq 'queued') {
            Set-ChatqJobFirst $j
            Write-Host "  #$($j.seq) moved to the front" -ForegroundColor Green
            Write-ChatqBoard
            Write-ChatqList
            return
        }
        # a finished one put first is requeued there
        if ($First -and $j.state -in 'failed', 'needs-input', 'done', 'skipped') { Set-ChatqProp $j 'first' (Get-ChatqStamp) }
        $again = Reset-ChatqJob $j $(if ($j.provider -eq 'codex') { $Sandbox } else { $Mode })
        if ($again.Error) { Write-Host "  $($again.Error)" -ForegroundColor DarkGray; return }
        $how = if ($again.Landed) { 'as "continue" - the prompt already reached the chat' } else { 'with its prompt' }
        Write-Host "  #$($j.seq) queued again, $how" -ForegroundColor Green
        $stick = if ($Sandbox) { Get-ChatqCodexStickSay (ConvertTo-ChatqCodexSandbox ([string]$j.sandbox)).Sandbox $Sandbox } else { $null }
        if ($stick) { Write-Host "     $stick" -ForegroundColor Yellow }
    }
    if ($Foreground) {
        if ($Now) { Send-ChatqWake 'now' }
        Invoke-ChatqWatchLoop -Foreground
        return
    }
    # -Now travels as the watcher's one wake-up write: sent separately, the
    # poke that follows would overwrite it before the watcher read it
    $wake = if ($Now) { 'now' } else { 'poke' }
    if (@(Get-ChatqJobs | Where-Object { $_.state -eq 'queued' })) {
        if (-not (Start-ChatqWatcher -Wake $wake)) { Write-Host '  the watcher did not start - chatqrun -Foreground to see why' -ForegroundColor Yellow }
    }
    Write-ChatqList
}

# chatrun and chatruns hold no logic: chatqd run has all of it, and prints
# every line (native/crates/chatq-core/src/runs).
# Deferred: DEFERRED.md "Runs without chatqd"
function Invoke-ChatRunNative {
    # The plumbing both forwarders and the tab completer share: find chatqd,
    # let it print, wait for it. Its pipe is what makes PowerShell wait for a
    # GUI-subsystem exe and read it; $LASTEXITCODE stays chatqd's. -Capture
    # returns the text and says nothing when there is no exe.
    param([string[]]$ArgList, [switch]$Capture)
    $exe = Get-ChatqNativeStablePath
    if (-not (Test-ChatqNativeRunnable $exe)) { $exe = Get-ChatqNativePath }
    if (-not (Test-ChatqNativeRunnable $exe)) {
        $global:LASTEXITCODE = 1
        if (-not $Capture) { Write-Host '  runs need chatqd: native\stage.ps1' -ForegroundColor Yellow }
        return
    }
    $was = [Console]::OutputEncoding
    try {
        [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
        if ($Capture) { & $exe run @ArgList --root $script:ChatRoot | Out-String }
        else { & $exe run @ArgList --root $script:ChatRoot | Out-Host }
    }
    finally { [Console]::OutputEncoding = $was }
}

function chatrun {
    <#
    .SYNOPSIS
    Run a long command in the background, past this chat: -Wait, -Stop. Not chatqrun, which starts the queue.
    .PARAMETER Command
    The command, one line. It runs through cmd.exe, hidden, and goes on when the
    chat or this shell ends. Its output goes to data/runs/<id>.log.
    .PARAMETER Name
    A name to refer to it by.
    .PARAMETER Cwd
    The folder to run it in; this shell's by default.
    .PARAMETER Wait
    A run's number, id or name: print nothing until it ends, then how it ended.
    The exit code is the run's own (130 stopped, 255 lost).
    .PARAMETER Stop
    A run's number, id or name: end it and its processes.
    .PARAMETER Go
    A run that was asked for (by an MCP tool) and waits for a yes.
    .PARAMETER Refuse
    The same, to say no.
    #>
    param([Parameter(Position = 0)][string]$Command, [string]$Name, [string]$Cwd = (Get-Location).ProviderPath, [string]$Stop, [string]$Wait, [string]$Go, [string]$Refuse)
    Set-StrictMode -Off
    try {
        $env:CHATQ_RUN_START = $Command; $env:CHATQ_RUN_NAME = $Name; $env:CHATQ_RUN_CWD = $Cwd
        $env:CHATQ_RUN_STOP = $Stop; $env:CHATQ_RUN_WAIT = $Wait; $env:CHATQ_RUN_GO = $Go; $env:CHATQ_RUN_REFUSE = $Refuse
        Invoke-ChatRunNative
    }
    finally { foreach ($n in 'START', 'NAME', 'CWD', 'STOP', 'WAIT', 'GO', 'REFUSE') { Remove-Item "env:CHATQ_RUN_$n" -EA SilentlyContinue } }
}

function chatruns {
    <#
    .SYNOPSIS
    The runs chatrun started: the open ones and those that ended in the last day.
    .PARAMETER All
    Every run, not just the last day's.
    .PARAMETER Json
    The same as JSON.
    #>
    param([switch]$All, [switch]$Json)
    Set-StrictMode -Off
    try { $env:CHATQ_RUN_ALL = $All.IsPresent; $env:CHATQ_RUN_JSON = $Json.IsPresent; Invoke-ChatRunNative list }
    finally { Remove-Item env:CHATQ_RUN_ALL, env:CHATQ_RUN_JSON -EA SilentlyContinue }
}

$script:ChatRunCompleter = {
    param($cmd, $param, $word)
    Set-StrictMode -Off
    (Invoke-ChatRunNative -Capture -ArgList 'complete', $word) -split '\r?\n' | Where-Object { $_ } | ForEach-Object { [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_) }
}
# -ParameterName takes one name
foreach ($chatRunParam in 'Stop', 'Wait', 'Go', 'Refuse') { Register-ArgumentCompleter -CommandName chatrun -ParameterName $chatRunParam -ScriptBlock $script:ChatRunCompleter }
Remove-Variable chatRunParam -EA SilentlyContinue

function chatqlog {
    <#
    .SYNOPSIS
    What a run did: the reply, the tools it used, how it ended. -Raw for the stream.
    #>
    param([Parameter(Position = 0)][string]$Ref, [switch]$Raw)
    Set-StrictMode -Off
    $j = if ($Ref) { Find-ChatqJob $Ref } else { @(Get-ChatqJobs | Where-Object { $_.startedAt } | Sort-Object startedAt)[-1] }
    if (-not $j) { Write-Host '  no such job' -ForegroundColor Yellow; return }
    Write-Host ''
    Write-Host "  #$($j.seq) '$($j.title)' $($script:ChatqDot) $($j.state)" -ForegroundColor Cyan
    foreach ($h in @($j.history)) {
        $at = ConvertTo-ChatqDate $h.at
        Write-Host ("    {0}  {1,-11} {2}" -f $at.ToString('MM-dd HH:mm'), $h.state, $h.why) -ForegroundColor DarkGray
    }
    $log = Join-Path $script:ChatqLogDir "$($j.id).jsonl"
    if (-not (Test-Path -LiteralPath $log)) { Write-Host '  no run yet'; Write-Host ''; return }
    if ($Raw) { Get-Content -LiteralPath $log -Encoding UTF8; return }
    Write-Host ''
    foreach ($e in @(Get-ChatqLogEntries $j)) {
        switch ($e.Type) {
            'init' { Write-Host "  $($e.Text)" -ForegroundColor DarkGray }
            'denied' { Write-Host "  ! denied $($e.Text)" -ForegroundColor Yellow }
            'text' { Write-Host ''; Write-Host $e.Text }
            'tool' { Write-Host "  > $($e.Text)" -ForegroundColor DarkGray }
            'result' { Write-Host ''; Write-Host "  = $($e.Text)" -ForegroundColor DarkGray }
            'error' { Write-Host "  ! $($e.Text)" -ForegroundColor Yellow }
        }
    }
    Write-Host ''
}

function Test-ChatqCanAsk {
    # Can this shell ask a question and have it answered at the keyboard?
    # Not a hidden process, not -NonInteractive, not input from a pipe or a
    # file, and never the watcher. $script:ChatqAskSeam (tests): $false for
    # no, a scriptblock that answers for yes.
    if ($null -ne $script:ChatqAskSeam) { return ($script:ChatqAskSeam -is [scriptblock]) }
    try {
        if ($env:CHATQ_WATCHER -eq '1' -or -not [Environment]::UserInteractive -or $Host.Name -ne 'ConsoleHost') { return $false }
        if ([Console]::IsInputRedirected) { return $false }
        if (@([Environment]::GetCommandLineArgs() | Where-Object { $_ -match '^(--?|/)noni' }).Count) { return $false }
        return $true
    }
    catch { return $false }
}

# Pairing has two engines: chatqd.exe (`pair`, native/SPEC.md "The pair verb")
# and the functions of src/phone.ps1, for what the exe cannot do and for all of
# it where the exe is not used. CHATQ_ENGINE_PAIR=ps leaves pairing to
# PowerShell. The five below Invoke-ChatqPairExe take the originals' parameters
# and answer with their objects; the originals stay, for the fallback, the
# setup window's helper and the vectors.
# paircli.rs' FORMAT: goes up with any change to the request or the answer
$script:ChatqPairFormat = 1
# how long the exe may take: a pairing alert retried on a slow network is in it
$script:ChatqPairExeSeconds = 300
# an exe that refused these arguments, not started again by this session
$script:ChatqPairExeRefused = $null

function Get-ChatqPairExe {
    # the exe of the version that is running, or '' for PowerShell to do it
    if (-not $script:ChatqIsWindows -or ([string]$env:CHATQ_ENGINE_PAIR).Trim() -eq 'ps') { return '' }
    # the exe reads and writes the root's own data/config.json, whatever this says
    if ($script:ChatqConfigPath -ne (Join-Path (Join-Path $script:ChatRoot 'data') 'config.json')) { return '' }
    $exe = Get-ChatqNativePath
    if (-not $exe -or $exe -eq $script:ChatqPairExeRefused -or -not [System.IO.File]::Exists($exe)) { return '' }
    return $exe
}

function Invoke-ChatqPairExe {
    # `chatqd pair <Verb>`. State: done (Answer is its line: done, or refused
    # with a code), powershell (nothing was written: PowerShell does it), doubt
    # (it may have acted: never again by itself). Ended is false only where the
    # process is still there, and may write yet. $Id and $Code stay untyped:
    # [string] would make '' of none
    param([string]$Verb, $Id = $null, $Code = $null)
    Set-StrictMode -Off
    $was = @{ Process = $null }
    $is = {
        param($s, $a)
        $ended = -not $was.Process -or $(try { $was.Process.HasExited } catch { $false })
        [pscustomobject]@{ State = $s; Answer = $a; Ended = [bool]$ended }
    }
    $exe = Get-ChatqPairExe
    if (-not $exe) { return & $is 'powershell' }
    try {
        $root = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($script:ChatRoot)
        $request = [ordered]@{ ps = $(if ($PSVersionTable.PSEdition -eq 'Core') { 'core' } else { 'desktop' }); from = 'shell'; id = $Id; code = $Code }
        $said = [System.Collections.Generic.List[string]]::new()
        $r = Invoke-ChatqProcess -Exe $exe -ArgList @('pair', $Verb, '--format', [string]$script:ChatqPairFormat, '--root', $root, '--culture', (Get-ChatqCultureArg)) `
            -StdIn (ConvertTo-Json -InputObject $request -Compress) -TimeoutSec $script:ChatqPairExeSeconds -TimedStdIn `
            -OnSpawn { param($proc) $was.Process = $proc } -OnLine { param($line) $said.Add($line) }
        if ($r.Stopped) { return & $is 'doubt' }
        if ($r.ExitCode -in 3, 64) { $script:ChatqPairExeRefused = $exe; return & $is 'powershell' }
        if ($r.ExitCode -eq 2) { return & $is 'powershell' }
        $a = ($said -join "`n") | ConvertFrom-Json
        $ok = Get-ChatField $a 'ok'
        if (($r.ExitCode -eq 0 -and $ok -eq $true) -or ($r.ExitCode -eq 1 -and $ok -eq $false -and (Get-ChatField $a 'code'))) { return & $is 'done' $a }
        return & $is 'doubt'
    }
    catch {
        if (-not $was.Process) { return & $is 'powershell' }
        return & $is 'doubt'
    }
}

function Start-ChatqPairing {
    # Start-ChatqReplyPairing by either engine. Its Link is $null through the
    # exe, which never hands it out. A doubt is never made again here: a start
    # cuts off the phone paired before and sends a push
    param([switch]$Qr)
    Set-StrictMode -Off
    $fail = { param($e, $c) [pscustomobject]@{ Error = $e; Code = $c; Sent = $false; Shown = $false; Until = $null; Trusted = $false } }
    $x = Invoke-ChatqPairExe $(if ($Qr) { 'qr' } else { 'start' })
    if ($x.State -eq 'powershell') { return Start-ChatqReplyPairing -Qr:$Qr }
    $script:ChatqAlertReport = [System.Collections.Generic.List[string]]::new()
    if ($x.State -eq 'doubt') {
        return (& $fail 'chatq''s program ended without an answer - a phone paired before may be cut off. Pair again (chatnotify -Pair)' 'doubt')
    }
    $a = $x.Answer
    foreach ($l in @($a.lines)) { $script:ChatqAlertReport.Add([string]$l) }
    if ($a.watcher) { Write-Host "  cannot start the watcher: $($a.watcher)" -ForegroundColor Yellow }
    if (-not $a.ok) { return (& $fail ([string]$a.error) ([string]$a.code)) }
    $made = $null
    if ($a.qr) {
        $size = [int]$a.qr.size
        $modules = New-Object 'byte[]' ($size * $size)
        $i = 0
        foreach ($row in @($a.qr.rows)) { foreach ($m in ([string]$row).ToCharArray()) { if ($m -eq [char]'1') { $modules[$i] = 1 }; $i++ } }
        $made = @{ Version = [int]$a.qr.version; Size = $size; Modules = $modules }
    }
    return [pscustomobject]@{ Error = $null; Code = $null; Sent = [bool]$a.sent; Shown = [bool]$Qr; Until = (ConvertTo-ChatqDate $a.until); Trusted = [bool]$a.trusted; Link = $null; Qr = $made }
}

function Get-ChatqPairingMark {
    # what a doubt is judged by, out of config.json: the open pairing's id
    # ('' for none), the phone's key and when it was paired
    Set-StrictMode -Off
    $cfg = Get-ChatqConfig
    $rp = if ($cfg.PSObject.Properties['reply']) { $cfg.reply } else { $null }
    $pairing = if ($rp) { $rp.pairing } else { $null }
    $x = if ($pairing) { ConvertTo-ChatqDate $pairing.expires } else { $null }
    return [pscustomobject]@{
        Id = $(if ($pairing) { [string]$pairing.id } else { '' })
        Open = [bool]($pairing -and $pairing.id -and $x -and $x -gt (Get-Date))
        Key = $(if ($rp -and $rp.key) { [string]$rp.key.value } else { '' })
        At = $(if ($rp) { [string]$rp.pairedAt } else { '' })
        Phone = $(if ($rp) { [string]$rp.phone } else { '' })
    }
}

function Confirm-ChatqPairing {
    # Confirm-ChatqPairCandidate by either engine. After a doubt the phone was
    # paired only where that pairing was open before, is gone now, and left a
    # key or a pairedAt that is new: a PC paired long ago looks paired too
    param([string]$Code, [string]$Id)
    Set-StrictMode -Off
    $fail = { param($e, $c) [pscustomobject]@{ Error = $e; Code = $c; Label = $null; Sent = $false } }
    $before = Get-ChatqPairingMark
    $x = if ($Id) { Invoke-ChatqPairExe 'confirm' -Id $Id } else { Invoke-ChatqPairExe 'confirm' -Code $Code }
    if ($x.State -eq 'done') {
        $a = $x.Answer
        if (-not $a.ok) { return (& $fail ([string]$a.error) ([string]$a.code)) }
        return [pscustomobject]@{ Error = $null; Code = $null; Label = [string]$a.label; Sent = [bool]$a.sent }
    }
    if ($x.State -eq 'doubt') {
        $now = Get-ChatqPairingMark
        if ($before.Open -and $now.Id -cne $before.Id -and $now.Key -and ($now.Key -cne $before.Key -or $now.At -cne $before.At)) {
            # what follows the save may not have run: both again, so the alert
            # may arrive twice
            $null = Start-ChatqReplyStanding
            $sent = Send-ChatqAlert 'reply' "paired - $($now.Phone). Tap an alert to answer it." 1 -Loud
            return [pscustomobject]@{ Error = $null; Code = $null; Label = $now.Phone; Sent = [bool]$sent }
        }
        if (-not $x.Ended) { return (& $fail 'chatq''s program ended without an answer - try the code again' 'doubt') }
    }
    return Confirm-ChatqPairCandidate -Code $Code -Id $Id
}

function Stop-ChatqPairing { return (Stop-ChatqPairingBy 'cancel') }
function Remove-ChatqPhone { return (Stop-ChatqPairingBy 'forget') }

function Stop-ChatqPairingBy {
    # Stop-ChatqReplyPairing or Remove-ChatqReplyPhone by either engine. Doing
    # either again does no harm, so after a doubt PowerShell does it, and Was
    # is what config.json showed before
    param([string]$Verb)
    Set-StrictMode -Off
    $before = Get-ChatqPairingMark
    $x = Invoke-ChatqPairExe $Verb
    if ($x.State -eq 'done') {
        $a = $x.Answer
        return [pscustomobject]@{ Error = $(if ($a.ok) { $null } else { [string]$a.error }); Code = $(if ($a.ok) { $null } else { [string]$a.code }); Was = [bool]$a.was }
    }
    if ($x.State -eq 'doubt' -and -not $x.Ended) {
        return [pscustomobject]@{ Error = 'chatq''s program ended without an answer - run it again'; Code = 'doubt'; Was = $false }
    }
    $r = if ($Verb -eq 'forget') { Remove-ChatqReplyPhone } else { Stop-ChatqReplyPairing }
    if ($x.State -eq 'doubt') { $r.Was = [bool]($r.Was -or $(if ($Verb -eq 'forget') { $before.Key } else { $before.Open })) }
    return $r
}

function Confirm-ChatqTrustedPhone {
    # Confirm-ChatqTrustedPairing by either engine. After a doubt nothing: the
    # wait loop looks again
    Set-StrictMode -Off
    $x = Invoke-ChatqPairExe 'trusted'
    if ($x.State -eq 'powershell') { return Confirm-ChatqTrustedPairing }
    if ($x.State -eq 'doubt') { return $null }
    $a = $x.Answer
    if ($a.ok -and -not $a.label) { return $null }
    return [pscustomobject]@{ Error = $(if ($a.ok) { $null } else { [string]$a.error }); Code = $(if ($a.ok) { $null } else { [string]$a.code }); Label = $a.label; Sent = [bool]$a.sent }
}

function Wait-ChatqPairCandidates {
    <#
    chatnotify -Pair, after the pairing push went out: wait for the
    phone's answer - until the pairing runs out - and put each one that
    comes in to you, with its code, to confirm or not. The watcher is the
    one reading the reply topic; this reads data/replies.json once a second.
    Ctrl+C ends the wait and leaves the pairing open: chatnotify shows the
    answers, chatnotify -Confirm takes one. Returns when a phone is paired
    - here, or in the setup window meanwhile - or the pairing is over.
    #>
    param([datetime]$Until)
    $asked = @{}
    $trustedSeen = $null
    Write-Host '  waiting for the phone (Ctrl+C stops waiting; the pairing stays open)' -ForegroundColor DarkGray
    while ((Get-Date) -lt $Until) {
        $cfg = Get-ChatqConfig
        $rc = Get-ChatqReplyConfig $cfg
        if (-not $rc.PairId) {
            if ($rc.Paired) { Write-Host "  paired - $($rc.Phone)" -ForegroundColor Green }
            else { Write-Host '  the pairing is over - chatnotify -Pair starts another' -ForegroundColor Yellow }
            return
        }
        # a trusted pairing (reply.trustJoin) is paired by the watcher: no y/n
        # here - if it is demoted to the code flow, the question comes back
        if ($rc.PairTrusted) {
            # an answer the watcher saved but never paired (it died between
            # the two) would wait here unseen: after 10 s this pairs it
            if (@(Get-ChatqPairCandidates $cfg).Count) {
                if (-not $trustedSeen) { $trustedSeen = Get-Date }
                elseif (((Get-Date) - $trustedSeen).TotalSeconds -ge 10) { $null = Confirm-ChatqTrustedPhone; $trustedSeen = $null }
            }
            if ($script:ChatqPairWaitSeam) { & $script:ChatqPairWaitSeam } else { Start-Sleep -Seconds 1 }   # tests
            continue
        }
        foreach ($pc in @(Get-ChatqPairCandidates $cfg)) {
            if ($asked.ContainsKey($pc.Id)) { continue }
            $asked[$pc.Id] = $true
            Write-Host "  $($pc.Label) answered - code $($pc.Code)" -ForegroundColor Cyan
            $q = 'same code on the phone? (y/n)'
            # a Read-Host that fails (no console, -NonInteractive) ends only its
            # own statement: with no empty answer first the if below was skipped
            # and the phone paired unasked
            $a = ''
            try { $a = if ($script:ChatqAskSeam -is [scriptblock]) { [string](& $script:ChatqAskSeam $q) } else { Read-Host "  $q" } } catch {}
            if ("$a".Trim() -notmatch '^(y|yes)$') {
                Write-Host '  not that one - still waiting (an answer you do not recognise is someone else''s)' -ForegroundColor DarkGray
                continue
            }
            $cr = Confirm-ChatqPairing -Id $pc.Id
            if ($cr.Error) { Write-Host "  $($cr.Error)" -ForegroundColor Yellow; return }
            Write-Host "  paired - $($cr.Label)$(if ($cr.Sent) { ' - a push says so on the phone' })" -ForegroundColor Green
            return
        }
        if ($script:ChatqPairWaitSeam) { & $script:ChatqPairWaitSeam } else { Start-Sleep -Seconds 1 }   # tests
    }
    Write-Host '  the pairing ran out - chatnotify -Pair starts another' -ForegroundColor Yellow
}

function chatnotify {
    <#
    .SYNOPSIS
    Phone alerts through Join (joaomgcd): started, needs input, done, failed.
    .DESCRIPTION
    Get the API key and device id from https://joinjoaomgcd.appspot.com (the
    "Join API" button). -Device takes a device id, a group (group.phone,
    group.android, group.all) or a device name - or up to 5 ids and names,
    -Device id1, id2. The key is DPAPI-protected on
    Windows. Alerts always go to data/logs/alerts.log as well.

    The key itself or the whole push URL that page shows: the URL has its
    key and device read out of it. Pasted bare, PowerShell stops at its
    first & - chatq's Enter key quotes it first, but a shell without that
    key ($ChatNoKeyBindings, no PSReadLine) needs the quotes typed.

    Tasker: a title is the chat's name after the event's mark, the text
    leading with the event - or "<mark> Mk.5 <dot> <event>" when the text
    names no chat - so a profile on the Join plugin's event can match only
    "needs input" and "failed"; Join's group is "chatq".

    ntfy instead of, or as well as, Join: -Ntfy <topic>. Anyone who knows the
    topic can read the alerts, so treat it as a password - a long random one on
    ntfy.sh, or your own server with -NtfyServer and -NtfyToken.

    Web Push sends alerts to the phone's browser, with no app between: it is
    turned on from the reply page on a paired phone, shows here with the
    phone's name, and -Push off forgets it. It needs the native program.

    -Command runs your own PowerShell on every alert, with the alert in
    $env:CHATQ_EVENT, CHATQ_TITLE, CHATQ_TEXT, CHATQ_PRIORITY, CHATQ_JOB and
    CHATQ_PRESENT (1 while you are at the PC). A desktop toast is on unless
    -Toast off. The phone stays quiet while you are at the PC - keyboard or
    mouse used in the last -QuietMinutes (5; 0 turns that off). -Events keeps
    all but the named events off the phone (done, failed, 'needs input',
    started, limited, overloaded, waiting; all for every one).

    -CommandLinks on gives your command the reply link as well, in
    $env:CHATQ_LINK - for a Pushover or Telegram command when you have
    neither Join nor ntfy over https. The command is then a phone channel:
    it runs where the phone alerts go, quiet while you are at the PC (with
    no link when an alert stops short of the phone), and the pairing push
    can go through it. Off by default: chatq cannot tell where your command
    sends the link.

    -Buttons off takes the buttons off ntfy's notification. On by default: a
    needs input alert shows Continue, Allow edits and Skip, a failed one Retry
    and Skip, a permission request Allow once and Deny. A button opens the
    reply page with that answer ready, and you tap it there - only the page
    holds the phone's key, so no button answers by itself. Join's
    notification has none.

    Chats you run yourself - in VS Code or a terminal, not through chatq -
    alert too, from the overlay (Windows): 'needs input' when one has waited
    on you for 20 s, 'done' when one finished a turn, and only while you are
    away from the PC for -QuietMinutes (never with 0) - whichever window is
    in front, since away means nobody is looking at it. -LiveAlerts off
    keeps the phone to what chatq runs.

    Usage heads-ups: 'usage' alerts when a 5-hour or weekly window reaches
    -UsageAt (90; up to three, 75, 90), from the overlay; and, from the
    watcher, 10 minutes before a limit resets with prompts queued - the
    phone's page offers Send now - and when it has. -UsageAlerts off,
    -UsageReset off.

    VS Code tasks: an alert when a task ends - 'done', or 'failed' with
    its exit code - from the overlay; not for one you stop, a background
    one, or one that ran under -TaskMinSeconds (30). -TaskAlerts off.

    Quiet hours: -QuietHours 00:00-07:00 (this PC's clock) holds the
    phone's alerts, except -Urgent (failed, unless named otherwise; none
    for nothing), and sends them as one summary when the window ends. The
    toast and your command still run; the command gets CHATQ_QUIET=1.
    -QuietHours off sends what was held at once.

    -Reping <minutes>|off (15 to 720; off by default): a chat chatq ran that
    stopped on 'needs input' and that nobody answered is said again after
    that long - "still waiting on you" - and once more that long after, no
    more. Answering it (at the PC or the phone), skipping, removing or
    running it again ends the reminders. They go as any alert does: not to
    the phone while you are at the PC, held in quiet hours. The watcher
    stays up for them, though no job is queued. A reminder that falls due while
    another job runs is said when that job ends. One that fell due long
    (over 3 hours: a job that has sat for days) is not said.

    -Say 'needs input', failed: Join reads a short line aloud on the phone
    for those events - through its speaker too, when no headphones are
    in. -SayLanguage auto (Korean for a Hangul title), en, ko or another
    code; none for nothing.

    -Reply on: each phone alert carries a link to a page where you type the
    next prompt for that chat - or allow edits, retry, skip, stop, ask for
    the status - and the watcher picks it up. The phone is paired once first
    (-Pair; -Reply on does it when none is): a push you tap on it, and the
    page there makes a key that only that phone and this PC hold, and shows
    a six-digit code. The same code comes up here - -Pair waits for it and
    asks - and you confirm it (or later: -Confirm 123456); an answer whose
    code you did not see on your phone is someone else's. -TrustJoin on skips
    the code when the pairing alert goes through Join alone (no ntfy, no
    command carrying it): the first answer pairs - you trust Join's servers
    with control of this PC. -ApiKey, -Ntfy
    and -CommandLinks on offer to pair the phone when none is paired (y/n
    in a console; a line saying how otherwise). Replies go
    sealed with the key (AES and an HMAC) through a random ntfy.sh topic,
    and no alert after the pairing push carries anything secret. A job a
    reply queues or requeues runs in the chat's own mode, as at the PC;
    -ReplyMaxMode <mode> caps it (and a Codex one at workspace-write),
    -ReplyMaxMode keep lifts the cap again. -Pair again - or -Reply renew - pairs afresh: the phone's pairing
    with this PC stops working at once; its pairings with other PCs stay -
    one phone can answer several PCs. -Forget makes this PC forget the phone:
    it stops taking replies from it until it pairs again (its pairings with
    other PCs stay), and alerts already out stop opening a reply. -CancelPair
    ends a pairing that waits - its alert or QR code stops working now - and
    leaves a phone that is paired alone. -ReplyPage <https URL> serves the page
    from a copy of your own: the page keeps the phone's key under its site,
    and every <user>.github.io project page shares one. -Setup opens all of
    this in a window (Windows); -Devices lists the devices on your Join
    account.

    -Pair -Qr (or -Qr alone) pairs by the phone's camera: no push, the same
    link drawn as a QR code in this console (Windows Terminal, or a console
    whose font draws a block character one column wide; the window about
    90 columns wide, more for a long -ReplyPage, and as tall as the code -
    zoom out with Ctrl+minus if it is not). Scan it and the page that opens is
    ready to pair; the six-digit code is still confirmed here, as with the
    push. The code holds no secret - whoever sees it can only ask to pair,
    and an answer pairs only when you confirm its code - and it stops
    working after 15 minutes or once paired. -TrustJoin does not apply to it.
    The camera opens the phone's default browser: open the page in the one
    that holds the phone's key, or alert taps there say "unpaired".

    -Permit on: a queued Claude run that meets a permission prompt asks the
    phone - a push that names the chat and the kind of call, and a page
    that shows the call itself, sealed for the phone - and waits
    -PermitWait minutes (10) for Allow once or Deny. Off by default: it lets
    the phone make a command run on this PC. -PermitTools names what the
    phone may approve (default: Bash, PowerShell, Edit, Write, MultiEdit,
    NotebookEdit, WebFetch; mcp__server__* for an MCP server's tools).

    -PermitChats off: a permission prompt in a chat you run yourself, in the
    VS Code panel or a terminal, is answered at the PC alone. On by default
    once a phone is paired: the phone can answer it too, the PC's prompt
    stays and the first answer counts. It needs chatqd. chatq adds a hook to
    the plugin chatq-ask; a chat already open picks it up after the VS Code
    window reloads or the terminal chat restarts.

    -PermitIn codex, copilotcli: while -PermitChats is on, the same in Codex and
    GitHub Copilot CLI chats, by a hook chatq adds to each one's own file.
    Those CLIs show their prompt only once the hook returns, so it holds one
    only while you are away, and lets go at your first key or click. Copilot
    CLI's hook runs before its own rules: read docs/guide-alerts.md first.

    A chat you run yourself that asks a question (AskUserQuestion) shows it
    on the board and its needs input alert's page, every option with its
    description. -Ask on lets the phone answer it too: chatq adds a small
    Claude Code hook, as the plugin chatq-ask, that holds the question for
    the phone -AskWait minutes (240) while the PC's dialog stays open - the
    first answer counts. -Manual prints the hook for your settings instead.

    The page shows Claude's whole answer with done, needs input, failed and limited
    (-FullText off leaves the alert's excerpt only), and opened from a
    bookmark it is the overlay on the phone - usage, every chat, the queue -
    where you can queue to any chat, act on the queue, or start a chat in a
    folder chatq knows (-Compose off turns that off; -NewMode sets the mode
    a new one runs in, capped as replies are). The PC reads the phone while
    an alert is out; -Listen always keeps a hidden PowerShell listening
    while a phone is paired, asking ntfy.sh every 20 s. -Tunnel <name> puts
    an Open in VS Code link on the board, to https://vscode.dev/tunnel/<name>
    - this PC's VS Code Remote Tunnel, which you start yourself (code
    tunnel); -Tunnel off takes it away. -Relay <https address> has the phone
    talk to a relay in front of ntfy.sh instead, where the PC also keeps what
    it sends the phone, with ntfy.sh for what the relay will not take; the phone
    gets it at its next pairing; -Relay off takes it away.

    chatqnotify is the old name, from when this only served chatq's queue,
    and still works.
    .EXAMPLE
    chatnotify -Setup
    .EXAMPLE
    chatnotify -ApiKey 0123abcd... -Device group.phone
    .EXAMPLE
    chatnotify -Reply on
    .EXAMPLE
    chatnotify -Pair
    .EXAMPLE
    chatnotify -Pair -Qr
    .EXAMPLE
    chatnotify -Confirm 123456
    .EXAMPLE
    chatnotify -Forget
    .EXAMPLE
    chatnotify -CancelPair
    .EXAMPLE
    chatnotify -Events done, failed, 'needs input'
    .EXAMPLE
    chatnotify -Ntfy chatq-7f3a9c1e2b
    .EXAMPLE
    chatnotify -Command 'Invoke-RestMethod https://example.com/hook -Method Post -Body $env:CHATQ_TEXT'
    .EXAMPLE
    chatnotify -CommandLinks on
    .EXAMPLE
    chatnotify -Push off
    .EXAMPLE
    chatnotify -Buttons off
    .EXAMPLE
    chatnotify -Test
    .EXAMPLE
    chatnotify -LiveAlerts off
    .EXAMPLE
    chatnotify -UsageAt 75, 90
    .EXAMPLE
    chatnotify -TaskMinSeconds 60
    .EXAMPLE
    chatnotify -QuietHours 00:00-07:00 -Urgent failed, 'needs input'
    .EXAMPLE
    chatnotify -Say 'needs input', failed
    .EXAMPLE
    chatnotify -Permit on -PermitWait 15
.EXAMPLE
    chatnotify -PermitChats off
    .EXAMPLE
    chatnotify -Reping 30
    .EXAMPLE
    chatnotify -Ask on
    #>
    param(
        [string]$ApiKey, [string[]]$Device, [switch]$Test, [switch]$Off,
        [string]$Ntfy, [string]$NtfyServer, [string]$NtfyToken,
        [string]$Command, [ValidateSet('on', 'off')][string]$CommandLinks, [ValidateSet('off')][string]$Push, [ValidateSet('on', 'off')][string]$Buttons, [ValidateSet('on', 'off')][string]$Toast, [int]$QuietMinutes = -1,
        [switch]$Setup, [ValidateSet('on', 'off', 'renew')][string]$Reply, [string[]]$Events, [switch]$Devices, [switch]$Pair,
        [string]$Confirm, [string]$ReplyPage, [ValidateSet('on', 'off')][string]$LiveAlerts,
        [ValidateSet('on', 'off')][string]$WhilePresent, [ValidateSet('on', 'off')][string]$TrustJoin,
        [ValidateSet('on', 'off')][string]$UsageAlerts, [string[]]$UsageAt, [ValidateSet('on', 'off')][string]$UsageReset,
        [ValidateSet('on', 'off')][string]$TaskAlerts, [string]$TaskMinSeconds,
        [string]$QuietHours, [string[]]$Urgent, [string[]]$Say, [string]$SayLanguage,
        [ValidateSet('on', 'off')][string]$Permit, [string]$PermitWait, [string[]]$PermitTools, [ValidateSet('on', 'off')][string]$PermitChats, [string[]]$PermitIn,
        [ValidateSet('on', 'off')][string]$Ask, [string]$AskWait, [switch]$Manual,
        [ValidateSet('on', 'off')][string]$FullText, [ValidateSet('on', 'off')][string]$Compose, [ValidateSet('alerts', 'always')][string]$Listen, [string]$NewMode,
        [string]$ReplyMaxMode, [string]$Reping, [switch]$Qr, [string]$Tunnel, [string]$Relay, [switch]$Forget, [switch]$CancelPair
    )
    Set-StrictMode -Off
    if ($PSBoundParameters.ContainsKey('Confirm')) {
        $cr = Confirm-ChatqPairing -Code $Confirm
        if ($cr.Error) { Write-Host "  $($cr.Error)" -ForegroundColor Yellow; return }
        Write-Host "  paired - $($cr.Label)$(if ($cr.Sent) { ' - a push says so on the phone' })" -ForegroundColor Green
        return
    }
    if ($Forget -or $CancelPair) {
        # Forget first when both are given: it removes any pairing too
        $fr = if ($Forget) { Remove-ChatqPhone } else { Stop-ChatqPairing }
        if ($fr.Error) { Write-Host "  $($fr.Error)" -ForegroundColor Yellow; return }
        if ($Forget) { Write-Host $(if ($fr.Was) { '  phone forgotten - chatnotify -Pair pairs one again' } else { '  no phone was paired' }) -ForegroundColor $(if ($fr.Was) { 'Green' } else { 'DarkGray' }) }
        else { Write-Host $(if ($fr.Was) { '  pairing cancelled' } else { '  no pairing was waiting' }) -ForegroundColor $(if ($fr.Was) { 'Green' } else { 'DarkGray' }) }
        return
    }
    if ($Setup) {
        if ($script:ChatqIsWindows) { [void](Start-ChatqPhoneSetup); return }
        Write-Host '  the setup window is Windows-only - the same from here:' -ForegroundColor Yellow
        Write-Host '      chatnotify -ApiKey <key> -Device <device id | group.phone>   Join' -ForegroundColor Cyan
        Write-Host '      chatnotify -Devices                                          the devices on that key' -ForegroundColor Cyan
        Write-Host '      chatnotify -Reply on                                         answer alerts from the phone' -ForegroundColor Cyan
        Write-Host '      chatnotify -Pair                                             pair the phone (again)' -ForegroundColor Cyan
        Write-Host '      chatnotify -Pair -Qr                                         pair by the phone''s camera: a QR code here' -ForegroundColor Cyan
        Write-Host '      chatnotify -Confirm 123456                                   confirm the code the phone shows' -ForegroundColor Cyan
        Write-Host '      chatnotify -Forget / -CancelPair                             forget the paired phone / end a pairing that waits' -ForegroundColor Cyan
        Write-Host "      chatnotify -Events done, failed, 'needs input'               what reaches the phone" -ForegroundColor Cyan
        Write-Host '      chatnotify -QuietMinutes 5 / -Toast on / -Test' -ForegroundColor Cyan
        Write-Host '      chatnotify -Reping 15..720|off                               say an unanswered needs input again, twice at most' -ForegroundColor Cyan
        Write-Host '      chatnotify -Ntfy <topic> [-NtfyServer <url>] / -Command <ps>   other channels' -ForegroundColor Cyan
        Write-Host '      chatnotify -CommandLinks on|off                              the command carries the reply link' -ForegroundColor Cyan
        Write-Host '      chatnotify -Buttons on|off                                   answers as buttons on the ntfy notification' -ForegroundColor Cyan
        Write-Host '      chatnotify -Push off                                         stop Web Push to the phone''s browser' -ForegroundColor Cyan
        Write-Host '      chatnotify -LiveAlerts on|off / -WhilePresent on|off / -ReplyPage <https URL>' -ForegroundColor Cyan
        Write-Host '      chatnotify -TrustJoin on|off                                 pair at once when Join alone carries the pairing alert' -ForegroundColor Cyan
        Write-Host '      chatnotify -UsageAt 90 / -UsageReset on|off / -TaskAlerts on|off / -QuietHours 00:00-07:00 / -Say ''needs input''' -ForegroundColor Cyan
        Write-Host '      chatnotify -Permit on|off [-PermitWait <min>]                 approve tool calls from the phone' -ForegroundColor Cyan
        Write-Host '      chatnotify -PermitChats on|off                               the same in chats you run yourself (needs chatqd)' -ForegroundColor Cyan
        Write-Host '      chatnotify -PermitIn codex,copilotcli|none                   and in Codex and Copilot CLI chats, while you are away' -ForegroundColor Cyan
        Write-Host '      chatnotify -Ask on|off [-AskWait <min>] [-Manual]              answer Claude''s questions from the phone' -ForegroundColor Cyan
        Write-Host '      chatnotify -FullText on|off / -Compose on|off / -Listen alerts|always / -NewMode <mode>' -ForegroundColor Cyan
        Write-Host '      chatnotify -ReplyMaxMode keep|<mode>                           the mode a phone reply runs in at most' -ForegroundColor Cyan
        Write-Host '      chatnotify -Tunnel <name>|off                                  the board links to this PC''s VS Code tunnel' -ForegroundColor Cyan
        Write-Host '      chatnotify -Relay <https address>|off                          the phone talks to a relay, not ntfy.sh' -ForegroundColor Cyan
        return
    }
    if ($Devices) {
        # the key given (a pasted push URL too), else the one saved
        $key = if ($ApiKey) { (ConvertFrom-ChatqJoinPaste $ApiKey).Key } else {
            $c = Get-ChatqConfig
            if ($c.PSObject.Properties['join'] -and $c.join) { Unprotect-ChatqSecret $c.join.apiKey }
        }
        if (-not $key) { Write-Host '  no Join key - chatnotify -Devices -ApiKey <key>, or save one first' -ForegroundColor Yellow; return }
        $r = Get-ChatqJoinDevices $key
        if ($r.Error) { Write-Host "  $($r.Error)" -ForegroundColor Yellow }
        foreach ($dv in @($r.Devices)) {
            $what = if ($dv.Model) { "$($dv.Name) ($($dv.Model))" } else { $dv.Name }
            Write-Host ('  {0,-34} {1}' -f $dv.Id, $what) -ForegroundColor $(if ($dv.Type -eq 'group') { 'DarkGray' } else { 'Cyan' })
        }
        Write-Host '  chatnotify -Device <id> sends to that one' -ForegroundColor DarkGray
        return
    }
    # the saving is shared with the setup window: Set-ChatqNotifyConfig
    $ch = @{}
    if ($Off) { $ch['Off'] = $true }
    if ($QuietMinutes -ge 0) { $ch['QuietMinutes'] = $QuietMinutes }
    # given at all, empty too: an empty -Command or -ReplyPage takes it away
    foreach ($xn in 'Command', 'Events', 'ReplyPage', 'UsageAlerts', 'UsageAt', 'UsageReset', 'TaskAlerts', 'TaskMinSeconds', 'QuietHours', 'Urgent', 'Say', 'SayLanguage', 'PermitWait', 'PermitTools', 'PermitIn', 'AskWait', 'Reping') {
        if ($PSBoundParameters.ContainsKey($xn)) { $ch[$xn] = $PSBoundParameters[$xn] }
    }
    # given and not empty. Ask: answering Claude's questions from the phone
    # (src/ask.ps1). FullText, Compose, Listen, NewMode: the whole answer, the
    # board and new chats, listening all the time. ReplyMaxMode: the phone's
    # mode cap - keep (the chat's own) or a mode on the ladder. Tunnel: the
    # VS Code Remote Tunnel the board links to, or off
    foreach ($xn in 'ApiKey', 'Device', 'Ntfy', 'NtfyServer', 'NtfyToken', 'CommandLinks', 'Push', 'Buttons', 'Toast', 'LiveAlerts', 'WhilePresent', 'TrustJoin', 'Permit', 'PermitChats', 'Ask', 'FullText', 'Compose', 'Listen', 'NewMode', 'ReplyMaxMode', 'Tunnel', 'Relay') {
        if ($PSBoundParameters[$xn]) { $ch[$xn] = $PSBoundParameters[$xn] }
    }
    if ($Ask) { $ch['AskManual'] = [bool]$Manual }
    # renew is what pairing afresh used to be called, and does the same
    if ($Reply -eq 'renew') { $Pair = $true }
    elseif ($Reply) { $ch['Reply'] = $Reply }
    # -Qr alone pairs, as -Pair does, by a code on the screen instead of a
    # push. With -Reply (on) it only picks how: an already paired phone stays
    if ($Qr -and -not $Reply) { $Pair = $true }
    $res = Set-ChatqNotifyConfig $ch
    foreach ($m in @($res.Messages)) { Write-Host "  $($m.Text)" -ForegroundColor $m.Color }
    if ($res.Error -or $Off) { return }
    $changed = $res.Changed
    # a first way to the phone with nothing paired sends linkless alerts, so
    # pairing is offered at setup. Only a typed y pairs; a shell that cannot
    # ask, or an n, gets the line saying how
    $hinted = $false
    if (-not $Pair -and -not $res.NeedsPairing -and ($ApiKey -or $Ntfy -or $CommandLinks -eq 'on')) {
        $ph = Get-ChatqPairHint (Get-ChatqConfig)
        if ($ph) {
            $yes = $false
            if (Test-ChatqCanAsk) {
                $q = 'pair the phone now, so a tap on an alert can answer it? (y/n)'
                $a = if ($script:ChatqAskSeam -is [scriptblock]) { [string](& $script:ChatqAskSeam $q) } else { Read-Host "  $q" }
                $yes = ($a.Trim() -match '^(y|yes)$')
            }
            if ($yes) { $Pair = $true }
            else { Write-Host "  $ph" -ForegroundColor Yellow; $hinted = $true }
        }
    }
    if (($Pair -or $res.NeedsPairing) -and $Qr) {
        # the link as a code on the screen. Every refusal is before the
        # pairing starts, so the phone paired before keeps working
        $qrStill = { if ((Get-ChatqReplyConfig (Get-ChatqConfig)).Paired) { Write-Host '  nothing changed: the phone paired before still works' -ForegroundColor DarkGray } }
        $qp = Get-ChatqPairQrPlan (Get-ChatqConfig)
        if (-not $qp.Version) {
            Write-Host "  pairing: the pairing link is $($qp.Length) characters, more than a QR code here holds ($($script:ChatqQrMaxBytes)) - a shorter -ReplyPage, or chatnotify -Pair for the pairing alert" -ForegroundColor Yellow
            & $qrStill; return
        }
        $qc = Test-ChatqQrConsole $qp.Cols $qp.Rows
        if (-not $qc.Ok) { Write-Host "  pairing: $($qc.Why)" -ForegroundColor Yellow; & $qrStill; return }
        $pr = Start-ChatqPairing -Qr
        if ($pr.Error) { Write-Host "  pairing: $($pr.Error)" -ForegroundColor Yellow; & $qrStill; return }
        $hm = $pr.Until.ToString('HH:mm')
        Write-Host "  scan this with the phone's camera by $hm, then Pair on the page that opens" -ForegroundColor Green
        Write-ChatqQrCode (Format-ChatqQrLines $pr.Qr)
        Write-Host "  whoever scans it can only ask to pair - confirm only the code your own phone shows; it stops working at $hm or once paired" -ForegroundColor DarkGray
        Write-Host '  the phone''s pairing with this PC no longer works; its pairings with other PCs stay' -ForegroundColor DarkGray
        if ((Get-ChatqReplyConfig (Get-ChatqConfig)).Relay) { Write-Host "  the phone talks to the relay $((Get-ChatqReplyConfig (Get-ChatqConfig)).Relay) (reply.relay), not ntfy.sh" -ForegroundColor DarkGray }
        if ((Get-ChatqReplyConfig (Get-ChatqConfig)).TrustJoin) { Write-Host '  the QR code always asks for the code (-TrustJoin covers the pairing alert alone)' -ForegroundColor DarkGray }
        if ($qc.Short) { Write-Host "  the code is $($qp.Rows) rows and the window shows $($qc.Height) - zoom out (Ctrl+minus) until all of it shows" -ForegroundColor Yellow }
        if (Test-ChatqCanAsk) { Wait-ChatqPairCandidates $pr.Until }
        else { Write-Host '  the phone then shows a code: chatnotify -Confirm <that code> pairs it' -ForegroundColor DarkGray }
        if (-not $Test) { return }
    }
    elseif ($Pair -or $res.NeedsPairing) {
        $pr = Start-ChatqPairing
        foreach ($r in @($script:ChatqAlertReport)) { Write-Host "  $r" -ForegroundColor $(if ($r -match ': (sent|shown|ran)$') { 'Green' } else { 'Yellow' }) }
        if ($pr.Error) { Write-Host "  pairing: $($pr.Error)" -ForegroundColor Yellow; return }
        Write-Host "  pairing alert sent - tap it on the phone by $($pr.Until.ToString('HH:mm')), then Pair on the page that opens" -ForegroundColor Green
        Write-Host '  the phone''s pairing with this PC no longer works; its pairings with other PCs stay' -ForegroundColor DarkGray
        if ((Get-ChatqReplyConfig (Get-ChatqConfig)).Relay) { Write-Host "  the phone talks to the relay $((Get-ChatqReplyConfig (Get-ChatqConfig)).Relay) (reply.relay), not ntfy.sh" -ForegroundColor DarkGray }
        if ($pr.Trusted) { Write-Host '  sent through Join alone: the first phone to answer is paired, no code (-TrustJoin off asks for one)' -ForegroundColor Green }
        if (Test-ChatqCanAsk) { Wait-ChatqPairCandidates $pr.Until }
        elseif ($pr.Trusted) {}
        else { Write-Host '  the phone then shows a code: chatnotify -Confirm <that code> pairs it' -ForegroundColor DarkGray }
        if (-not $Test) { return }
    }
    if ($Test -or $ApiKey -or $Ntfy) {
        # -Loud: typed at the PC by definition, and meant for the phone anyway
        $ok = Send-ChatqAlert 'test' "chatq reaches this device $($script:ChatqDot) $([Environment]::MachineName)" 1 -Loud
        foreach ($r in @($script:ChatqAlertReport)) { Write-Host "  $r" -ForegroundColor $(if ($r -match ': (sent|shown|ran)$') { 'Green' } else { 'Yellow' }) }
        if (Test-ChatqQuietIn (Get-ChatqConfig)) { Write-Host '  quiet hours now - only urgent alerts and tests go' -ForegroundColor DarkGray }
        if ($ok) {
            Write-Host '  check your phone' -ForegroundColor Green
            if ((Get-ChatqReplyConfig).Links) { Write-Host '  tap it for the reply page - "Send a test reply" comes back here as a push' -ForegroundColor DarkGray }
        }
        if (-not $hinted) {
            $ph = Get-ChatqPairHint (Get-ChatqConfig)
            if ($ph) { Write-Host "  $ph" -ForegroundColor Yellow }
        }
        return
    }
    if (-not $changed) {
        $cfg = Get-ChatqConfig
        $any = $false
        if ($cfg.PSObject.Properties['join'] -and $cfg.join -and $cfg.join.apiKey) { $any = $true; Write-Host "  Join on $($script:ChatqDot) device $($cfg.join.device)" -ForegroundColor DarkGray }
        if ($cfg.PSObject.Properties['ntfy'] -and $cfg.ntfy -and $cfg.ntfy.topic) { $any = $true; Write-Host "  ntfy on $($script:ChatqDot) $(if ($cfg.ntfy.server) { $cfg.ntfy.server } else { 'https://ntfy.sh' })" -ForegroundColor DarkGray }
        if ($cfg.PSObject.Properties['command'] -and $cfg.command) { Write-Host "  command on$(if (Test-ChatqCommandLinks $cfg) { " $($script:ChatqDot) carries the reply link, as a phone channel" })" -ForegroundColor DarkGray }
        if (Test-ChatqPushReady $cfg) {
            $any = $true
            $who = @(Get-ChatqPushSubs $cfg | ForEach-Object { if ($_.name) { [string]$_.name } else { 'a phone' } }) -join ', '
            Write-Host "  push on $($script:ChatqDot) $who (-Push off)" -ForegroundColor DarkGray
        }
        else { Write-Host '  push off - turned on from the reply page on the phone' -ForegroundColor DarkGray }
        $toastOn = -not ($cfg.PSObject.Properties['toast'] -and $cfg.toast -eq $false)
        $qm = if ($cfg.PSObject.Properties['quietMinutes']) { [int]$cfg.quietMinutes } else { 5 }
        Write-Host "  toast $(if ($toastOn) { 'on' } else { 'off' }) $($script:ChatqDot) phone quiet while at the PC: $(if ($qm) { "$qm min" } else { 'off' })" -ForegroundColor DarkGray
        if ($cfg.PSObject.Properties['phoneEvents'] -and $null -ne $cfg.phoneEvents) {
            Write-Host "  the phone gets: $(@($cfg.phoneEvents) -join ', ') (and tests and replies)" -ForegroundColor DarkGray
        }
        $rpm = Get-ChatqRepingMinutes $cfg
        Write-Host "  a needs input nobody answers: $(if ($rpm) { "said again after $rpm min, and once more $rpm min later" } else { 'said once (-Reping 15..720 says it again)' })" -ForegroundColor DarkGray
        Write-Host "  chats you run yourself: $(Get-ChatqLiveAlertStatusText $cfg)" -ForegroundColor DarkGray
        Write-ChatqNotifyExtrasStatus $cfg
        $rst = Get-ChatqPhoneStatusText $cfg
        Write-Host "  replies from the phone: $rst" -ForegroundColor DarkGray
        $ph = Get-ChatqPairHint $cfg
        if ($ph) { Write-Host "    $ph" -ForegroundColor Yellow }
        # the answers to the pairing waiting: confirm the one whose code
        # the phone shows
        foreach ($pc in @(Get-ChatqPairCandidates $cfg)) {
            Write-Host "    $($pc.Label) answered$(if ($pc.At) { " at $($pc.At.ToString('HH:mm'))" }) - code $($pc.Code)   chatnotify -Confirm $($pc.Digits)" -ForegroundColor Cyan
        }
        $rcs = Get-ChatqReplyConfig $cfg
        if ($rcs.Wanted -and $rcs.MaxMode -ne $script:ChatqKeepMode) { Write-Host "    a reply runs a job in $($rcs.MaxMode) at most" -ForegroundColor DarkGray }
        $btnOn = Test-ChatqPhoneButtons $cfg
        $btnShown = [bool]$rcs.Links -and $cfg.PSObject.Properties['ntfy'] -and $cfg.ntfy -and ([string]$cfg.ntfy.server -eq '' -or ([string]$cfg.ntfy.server) -match '^https://')
        $btnText = if (-not $btnOn) { 'off (-Buttons on)' } elseif ($btnShown) { 'on (-Buttons off)' } else { 'on, but none show - they need ntfy over https and a paired phone' }
        Write-Host "  buttons on the ntfy notification: $btnText" -ForegroundColor DarkGray
        Write-Host "  permissions from the phone: $(Get-ChatqPermitStatusText $cfg)" -ForegroundColor DarkGray
        Write-Host "  approvals in your own chats: $(Get-ChatqPermitChatsStatusText $cfg)" -ForegroundColor DarkGray
        if (@(Get-ChatqPermitChatsIn $cfg).Count) { Write-Host "  in Codex and Copilot CLI chats: $(Get-ChatqPermitCliStatusText $cfg)" -ForegroundColor DarkGray }
        Write-Host "  questions from the phone: $(Get-ChatqAskStatusText $cfg)" -ForegroundColor DarkGray
        Write-ChatqBoardNotifyStatus $cfg
        if ($any) { Write-Host '  chatnotify -Test sends one' -ForegroundColor DarkGray }
        else {
            Write-Host '  no phone alerts yet - Join or ntfy:' -ForegroundColor DarkGray
            if ($script:ChatqIsWindows) { Write-Host '      chatnotify -Setup                                           all of it in a window' -ForegroundColor Cyan }
            Write-Host '      chatnotify -ApiKey <key> -Device <device id | group.phone>   (https://joinjoaomgcd.appspot.com, Join API)' -ForegroundColor Cyan
            Write-Host '        the key, or the push URL in quotes - PowerShell stops at the & in a bare one' -ForegroundColor DarkGray
            Write-Host '      chatnotify -Ntfy <long random topic>                        (https://ntfy.sh, free)' -ForegroundColor Cyan
        }
    }
}

function Write-ChatqCheatSheet {
    Write-Host ''
    Write-Host '  chatq <title> [-Prompt s]   queue a prompt for that chat (no -Prompt: editor)' -ForegroundColor Cyan
    Write-Host '  chatq <title> -Prompt s -Every 2h|daily 09:00|weekdays 09:00|mon,thu 09:00  repeat it on a schedule' -ForegroundColor Cyan
    Write-Host '  chatq <title> -Prompt s -WhenSpare [30]  run it only in the last 30 min (5-120) of the 5h window, if quota is left' -ForegroundColor Cyan
    Write-Host '  chatq <title> -Continue     queue "continue" for a chat the limit cut off' -ForegroundColor Cyan
    Write-Host '  chatq -New <folder> [<name>] [-Prompt s]  queue a prompt for a new chat there (. = this folder)' -ForegroundColor Cyan
    Write-Host '  chatq -New <folder> -Worktree [-Prompt s]  a new chat on a branch of its own, in a worktree beside the repo' -ForegroundColor Cyan
    Write-Host '  chatq [<title>] -AutoContinue ask|on|off|never  what the limit cuts off: ask, continue by itself, or leave' -ForegroundColor Cyan
    Write-Host '  chatq -Reserve 5h=20,week=15|off  keep that % of the usage windows free for you: queued jobs wait' -ForegroundColor Cyan
    Write-Host '  chatq -Checkpoint 90|off    near the usage limit, chats at work write a handoff note the continue quotes' -ForegroundColor Cyan
    Write-Host '  chatq <n>                   open queued prompt n' -ForegroundColor Cyan
    Write-Host '  chatqlist [-Board]          the queue; -Board = live board in VS Code' -ForegroundColor Cyan
    Write-Host '  chatqrm <n> [-Force]        drop a job; -Force cancels a running one' -ForegroundColor Cyan
    Write-Host '  chatqrm -Worktrees          remove the clean worktrees of finished jobs' -ForegroundColor Cyan
    Write-Host '  chatqrun [<n>] [-Now]       requeue n / stop waiting and try now' -ForegroundColor Cyan
    Write-Host '  chatqlog <n>                what a run did' -ForegroundColor Cyan
    Write-Host '  chatnotify                  alerts: toast here, Join or ntfy on the phone' -ForegroundColor Cyan
    Write-Host '  cyberdeck                       every open chat, the queue and usage, always on top' -ForegroundColor Cyan
    Write-Host '  chatconsole                 all of the above in a window: write, drop files, new chats' -ForegroundColor Cyan
    Write-Host ''
    Write-Host '  -WhatIf shows the pick only   -Mode auto|acceptEdits|...   -At 13:00 / -In 2h' -ForegroundColor DarkGray
    Write-Host '  -Sandbox read-only|workspace-write|danger-full-access   a Codex chat''s, in place of -Mode' -ForegroundColor DarkGray
    Write-Host '  -Attach a.png, spec.pdf / -Paste   send files, a screenshot or the clipboard with it' -ForegroundColor DarkGray
    Write-Host '  Tab fills in a title from any part of it, like chatrm: chatq card red<Tab>' -ForegroundColor DarkGray
    Write-Host '  chat = every command, find and delete included' -ForegroundColor DarkGray
    $stamp = Get-ChatBuildStamp
    Write-Host "  Cyberdeck Mk.5 $script:ChatVersion$(if ($stamp) { " ($stamp)" }) $($script:ChatqDot) $script:ChatqScriptPath" -ForegroundColor DarkGray
}

#endregion
