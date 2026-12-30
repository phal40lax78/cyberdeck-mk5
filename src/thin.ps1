# Cyberdeck Mk.5, src/thin.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

# Commands whose work is chatq-cli's (native/overlay/cli). Each is its help,
# its param block - so binding, Tab and Get-Help stay PowerShell's - and one
# line. The param blocks and the exe's own table are held to each other by
# tests/sections/thin.ps1.

function ConvertTo-ChatCliRequest {
    # The request as JSON: what was typed, and where from. A switch goes as
    # true or false, a list as a list; PowerShell's common parameters stay
    # here.
    param([string]$Command, [System.Collections.IDictionary]$Bound)
    $a = [ordered]@{}
    if ($Bound) {
        foreach ($k in @($Bound.Keys)) {
            if ([System.Management.Automation.PSCmdlet]::CommonParameters -contains $k) { continue }
            $v = $Bound[$k]
            if ($v -is [System.Management.Automation.SwitchParameter]) { $a[$k] = [bool]$v.IsPresent }
            elseif ($v -is [array]) { $a[$k] = [string[]]$v }
            elseif ($v -is [bool]) { $a[$k] = $v }
            elseif ($v -is [int]) { $a[$k] = [int]$v }
            elseif ($v -is [double]) { $a[$k] = [double]$v }
            else { $a[$k] = [string]$v }
        }
    }
    return ([ordered]@{
            v = 1; cmd = $Command; args = $a
            cwd = $ExecutionContext.SessionState.Path.CurrentFileSystemLocation.ProviderPath
            loader = [string]$script:ChatVersion; root = [string]$script:ChatRoot
            claude = [string]$script:ChatClaudeHome
            ps = $(if ($PSVersionTable.PSVersion.Major -ge 6) { 'core' } else { 'desktop' })
        } | ConvertTo-Json -Compress -Depth 4)
}

function Test-ChatCliSecret {
    # A key, topic, token or command in a request, or chatq's prompt: never
    # on a command line, where any program of this user reads it
    param([string]$Json)
    $o = $Json | ConvertFrom-Json
    if ($o.cmd -ceq 'chatq') { return [bool]$o.args.PSObject.Properties['Prompt'] }
    if ($o.cmd -cne 'chatnotify') { return $false }
    return [bool](@($o.args.PSObject.Properties.Name) | Where-Object { $_ -in 'ApiKey', 'Ntfy', 'NtfyServer', 'NtfyToken', 'Command', 'Relay' })
}

function Get-ChatCliArgs {
    # The request as arguments: base64url, so no quoting of PowerShell's can
    # change it, and in a file past what a command line holds.
    param([string]$Json)
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($Json)
    $text = [Convert]::ToBase64String($bytes).TrimEnd('=').Replace('+', '-').Replace('/', '_')
    if ($text.Length -le 24000 -and -not (Test-ChatCliSecret $Json)) { return '--req', $text }
    $dir = [System.IO.Path]::Combine([string]$script:ChatRoot, 'data', 'native', 'req')
    [void][System.IO.Directory]::CreateDirectory($dir)
    $file = [System.IO.Path]::Combine($dir, [guid]::NewGuid().ToString('N') + '.json')
    # new, never over a file that is there; on a Mac closed to other users
    # before the text is in it
    $out = [System.IO.File]::Open($file, [System.IO.FileMode]::CreateNew)
    try {
        if (-not $script:ChatqIsWindows) { & chmod 600 $file }
        $out.Write($bytes, 0, $bytes.Length)
    }
    finally { $out.Dispose() }
    return '--req-file', $file
}

function Write-ChatCliMissing {
    param([string]$Exe, [string]$Why)
    $global:LASTEXITCODE = 1
    # a Mac is told of its own ways, never of Windows: no file, no exec bit,
    # or a download's quarantine
    $said = if (-not $script:ChatIsMac) {
        $leaf = if ($script:ChatqIsWindows) { 'chatq-cli.exe' } else { 'chatq-cli' }
        "$leaf is missing or Windows blocked it (it is not signed). Nothing was done. See 'Windows blocks the program' in the guide, or run chatdoctor."
    }
    elseif ($Why -eq 'no such file') { 'chatq-cli is missing. Nothing was done. Reinstall the extension, or run install.ps1 again.' }
    elseif ($Why -match 'Permission denied') { "$Exe is not executable. Nothing was done. Run: chmod 755 $Exe" }
    else { "macOS did not run $Exe. Nothing was done. If it was downloaded in a browser, run: xattr -d com.apple.quarantine $Exe" }
    Write-Host "  $said" -ForegroundColor Yellow
    Write-Host "  ${Exe}: $Why" -ForegroundColor DarkGray
}

function Invoke-ChatCli {
    # One command run by the exe, which prints; $LASTEXITCODE is its own.
    # Nothing is redirected, so a console stays a console for it: colour, and
    # keys. Captured, its output is UTF-8, which is read as that.
    param([string]$Command, [System.Collections.IDictionary]$Bound)
    Set-StrictMode -Off
    # Windows PowerShell 5.1, under a caller's 'Stop' with errors sent away,
    # throws on a line the exe writes to stderr, and the catch below would
    # call an exe that ran missing
    $ErrorActionPreference = 'Continue'
    # pwsh 7.4+: a caller's $true would add an error of its own to an exit of 1
    $PSNativeCommandUseErrorActionPreference = $false
    if (-not $script:ChatqIsWindows -and -not $script:ChatIsMac) {
        $global:LASTEXITCODE = 1
        Write-Host "  $Command runs on Windows and Mac only for now - not on Linux." -ForegroundColor Yellow
        return
    }
    $exe = Get-ChatCliPath
    if (-not [System.IO.File]::Exists($exe)) { Write-ChatCliMissing $exe 'no such file'; return }
    try { $how = @(Get-ChatCliArgs (ConvertTo-ChatCliRequest $Command $Bound)) }
    catch {
        $global:LASTEXITCODE = 1
        Write-Host "  the request could not be written under $([System.IO.Path]::Combine([string]$script:ChatRoot, 'data', 'native', 'req')) - $($_.Exception.Message). Nothing was done." -ForegroundColor Yellow
        return
    }
    $was = $null
    try {
        try { $was = [Console]::OutputEncoding; [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false) } catch {}
        & $exe @how
    }
    catch { Write-ChatCliMissing $exe $_.Exception.Message }
    finally {
        if ($was) { try { [Console]::OutputEncoding = $was } catch {} }
        # the exe removes a request file as it reads it; one it never read
        # holds the command's text. File.Delete says nothing of one that is
        # gone, where Remove-Item would file it in $Error
        if ($how[0] -ceq '--req-file') { try { [System.IO.File]::Delete($how[1]) } catch {} }
    }
}

function Get-ChatCliCompletion {
    # Tab's rows from `chatq-cli complete <What>`; nothing, and silently,
    # where the exe is not there. Its JSON is ASCII, so no encoding is set.
    param([string]$What, [string]$Word, [hashtable]$More)
    Set-StrictMode -Off
    # as in Invoke-ChatCli: the rows stand whatever a caller's preferences are
    $ErrorActionPreference = 'Continue'
    $PSNativeCommandUseErrorActionPreference = $false
    $exe = Get-ChatCliPath
    if (-not [System.IO.File]::Exists($exe)) { return }
    # a Tab is no command: the last one's exit code stays
    $code = $global:LASTEXITCODE
    try {
        $ask = @{ word = $Word }
        if ($More) { $ask += $More }
        $how = Get-ChatCliArgs (ConvertTo-ChatCliRequest 'complete' $ask)
        $rows = ((& $exe complete $What @how 2>$null) -join '') | ConvertFrom-Json
    }
    catch { return }
    finally { $global:LASTEXITCODE = $code }
    foreach ($r in $rows) {
        if ($r.value) { [System.Management.Automation.CompletionResult]::new([string]$r.value, [string]$r.text, 'ParameterValue', [string]$r.tip) }
    }
}

function Get-ChatqWidth {
    $w = 0
    try { $w = $Host.UI.RawUI.WindowSize.Width } catch {}
    if (-not $w -or $w -lt 40) { $w = 100 }
    return $w
}

function Get-ChatqCultureArg {
    # this shell's culture as chatqd's --culture takes it (native/SPEC.md 2.11)
    $ci = [System.Globalization.CultureInfo]::CurrentCulture
    $cj = [ordered]@{ name = $ci.Name; timeSep = $ci.DateTimeFormat.TimeSeparator; groupSep = $ci.NumberFormat.NumberGroupSeparator
        groupSizes = @($ci.NumberFormat.NumberGroupSizes) } | ConvertTo-Json -Compress
    return [Convert]::ToBase64String([System.Text.Encoding]::UTF8.GetBytes($cj)).TrimEnd('=').Replace('+', '-').Replace('/', '_')
}

function Get-ChatqLoaderVersion {
    # The version of the scripts a launch starts: the loader on disk, read
    # as extension/setup.js readVersion and launch.rs read_loader_version
    # read it (latin1, the first line that begins with it, after CR or LF).
    # Not this process's $script:ChatVersion, which a shell or a watcher
    # loaded before an update and keeps: its restart would pick the old
    # bin/ folder, or none, for the new scripts. $null when it cannot be read.
    param([string]$Path)
    if (-not $Path) { return $null }
    try { $t = [System.IO.File]::ReadAllText($Path, [System.Text.Encoding]::GetEncoding(28591)) }
    catch { return $null }
    $m = [regex]::Match($t, '(?<![^\r\n])\$script:ChatVersion = ''(\d+\.\d+\.\d+)''')
    if ($m.Success) { return $m.Groups[1].Value }
    return $null
}

function Resolve-ChatqWhenSpare {
    # chatq -WhenSpare [<minutes>]: the minutes, and -Target without them.
    # -WhenSpare is a switch - PowerShell has no option with an optional
    # value - so a number typed after it has been taken for a word of the
    # chat's title. -Line is the command as typed ($MyInvocation.Line) and
    # -Offset where it starts ($MyInvocation.OffsetInLine): the line is parsed,
    # the chatq command with a -WhenSpare in it found (the name or any
    # unambiguous start of it, as PowerShell binds it, so -WhenS too), and a
    # whole number right after the switch is the minutes - taken out of
    # -Target at the place it holds there, wherever in the title it stands.
    # -Parameters: chatq's parameter table (Get-Command chatq).Parameters,
    # which says which parameters take a value. A call that gives no minutes
    # is the default, 30; one whose line cannot be read (a splat, a wrapper)
    # has Note set and is the default too; a number that is there but cannot
    # be told from the title is Error - never a title with the minutes in it.
    # Returns @{ Minutes; Target; Error; Note }; Error also for minutes
    # outside 5 to 120. Pure.
    param([string[]]$Target, [string]$Line, [int]$Offset = 0, $Parameters)
    $words = @($Target | Where-Object { $_ -ne $null })
    $minutes = $script:ChatqSpareDefault
    $err = $null
    $note = $null
    if ($null -eq $Parameters) { $Parameters = (Get-Command chatq -CommandType Function).Parameters }
    $names = @($Parameters.Keys)
    # the parameter a typed name binds to: itself, else the one it starts
    $resolve = {
        param([string]$n)
        $hit = @($names | Where-Object { $_ -eq $n })
        if (-not $hit.Count) { $hit = @($names | Where-Object { $_.StartsWith($n, [System.StringComparison]::OrdinalIgnoreCase) }) }
        if ($hit.Count -eq 1) { return [string]$hit[0] }
        return $null
    }
    $cmds = @()
    if ($Line) {
        $tokens = $null; $perrs = $null
        $tree = [System.Management.Automation.Language.Parser]::ParseInput($Line, [ref]$tokens, [ref]$perrs)
        $cmds = @($tree.FindAll({ param($a) $a -is [System.Management.Automation.Language.CommandAst] }, $true) | Where-Object {
                @($_.CommandElements | Where-Object { $_ -is [System.Management.Automation.Language.CommandParameterAst] -and (& $resolve $_.ParameterName) -eq 'WhenSpare' }).Count })
        # more than one command on the line with the switch: the one that is
        # running starts where the shell says
        if ($cmds.Count -gt 1 -and $Offset -gt 0) { $cmds = @($cmds | Where-Object { $_.Extent.StartColumnNumber -eq $Offset }) }
    }
    if ($cmds.Count -ne 1) {
        if ($cmds.Count -gt 1) { $err = '-WhenSpare is on more than one command in this line - one chatq to a line, then' }
        else { $note = "-WhenSpare gave no minutes to read from this call - $($script:ChatqSpareDefault) used" }
        return @{ Minutes = $minutes; Target = $words; Error = $err; Note = $note }
    }
    $els = @($cmds[0].CommandElements)
    # the words of the title the line gives, counted ahead of the number and
    # after it; a word that is not a plain constant ($title, a call) counts
    # for sure only once the number is out of the way
    $ahead = 0; $aheadKnown = $true; $behind = 0; $behindKnown = $true
    $digits = $null
    for ($i = 1; $i -lt $els.Count; $i++) {
        $e = $els[$i]
        if ($e -is [System.Management.Automation.Language.CommandParameterAst]) {
            $p = & $resolve $e.ParameterName
            if (-not $p) { if ($digits) { $behindKnown = $false } else { $aheadKnown = $false }; continue }
            if ($p -eq 'WhenSpare' -and -not $digits) {
                $nx = if ($i + 1 -lt $els.Count) { $els[$i + 1] }
                if ($nx -is [System.Management.Automation.Language.ConstantExpressionAst]) {
                    $txt = if ($nx -is [System.Management.Automation.Language.StringConstantExpressionAst]) { $nx.Value } else { $nx.Extent.Text }
                    # [0-9], not \d: \d takes other scripts' digits, which [int] refuses
                    if ($txt -match '^[0-9]{1,6}$') { $digits = $txt; $i++; continue }
                }
                break
            }
            # a switch, or -Name:value, takes no word after it; any other does
            if ($null -eq $e.Argument -and -not $Parameters[$p].SwitchParameter) { $i++ }
            continue
        }
        $n = if ($e -is [System.Management.Automation.Language.ConstantExpressionAst]) { 1 }
        elseif ($e -is [System.Management.Automation.Language.ArrayLiteralAst] -and
            @($e.Elements | Where-Object { $_ -isnot [System.Management.Automation.Language.ConstantExpressionAst] }).Count -eq 0) { $e.Elements.Count }
        else { -1 }
        if ($digits) { if ($n -lt 0) { $behindKnown = $false } else { $behind += $n } }
        else { if ($n -lt 0) { $aheadKnown = $false } else { $ahead += $n } }
    }
    if ($digits) {
        $minutes = [int]$digits
        # its place is counted from the front, or - with nothing after it -
        # it is the last word; either way the word has to be the number
        $at = if ($aheadKnown -and $ahead -lt $words.Count -and $words[$ahead] -eq $digits) { $ahead }
        elseif ($behindKnown -and $behind -eq 0 -and $words.Count -and $words[-1] -eq $digits) { $words.Count - 1 }
        else { -1 }
        if ($at -ge 0) { $words = @(for ($i = 0; $i -lt $words.Count; $i++) { if ($i -ne $at) { $words[$i] } }) }
        else { $err = "-WhenSpare $digits - which word of the title it is cannot be told from this line; put -WhenSpare $digits after the title and the other options" }
    }
    if (-not $err -and ($minutes -lt 5 -or $minutes -gt 120)) { $err = "-WhenSpare takes 5 to 120 minutes ($($script:ChatqSpareDefault) when you give none)" }
    return @{ Minutes = $minutes; Target = $words; Error = $err; Note = $note }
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
    Write-Host '  chatq -LiveIn all|none|codex,...  which chats open in a terminal take a queued prompt' -ForegroundColor Cyan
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

function chatqlog {
    <#
    .SYNOPSIS
    What a run did: the reply, the tools it used, how it ended. -Raw for the stream.
    #>
    param([Parameter(Position = 0)][string]$Ref, [switch]$Raw)
    Invoke-ChatCli chatqlog $PSBoundParameters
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
    # only the shell knows how wide its console is
    $PSBoundParameters['Width'] = Get-ChatqWidth
    Invoke-ChatCli chatqlist $PSBoundParameters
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
    Invoke-ChatCli chatqrm $PSBoundParameters
}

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
    .PARAMETER LiveIn
    Which chats open in a terminal take a queued prompt without being
    closed: all (the default), none, or a list of antigravity, codex and
    copilotcli. Antigravity takes it at any time, codex in the middle of its
    turn, copilotcli in or after its turn and, on Windows, at rest. A hook of
    chatq's in that program's own hooks file does it where the program has no
    other way in; the watcher puts it there when it starts, and
    one left out of the list has its hook taken out, and a prompt for a chat
    open in it waits as before. Codex runs no hook you have not trusted:
    trust chatq's once, under /hooks in Codex. A chat open since before the
    hook was there has to be opened again. A Claude chat and one in the
    Antigravity sidebar need no hook. Run it on its own - it queues nothing.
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
    .EXAMPLE
    chatq -LiveIn antigravity,codex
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
        [string[]]$LiveIn,
        [string]$Every,
        [string]$Use,
        [switch]$WhenSpare,
        [switch]$Worktree
    )
    Set-StrictMode -Off
    # -WhenSpare [<minutes>]: a switch, so the number typed after it has
    # landed among the words of -Target; Resolve-ChatqWhenSpare takes it out
    # (read from the line as typed, so a splat or wrapper gets 30 and a note).
    # The exe says what is wrong with it, after what it refuses first.
    if ($WhenSpare) {
        $sp = Resolve-ChatqWhenSpare $Target $MyInvocation.Line $MyInvocation.OffsetInLine $MyInvocation.MyCommand.Parameters
        $PSBoundParameters['SpareError'] = [string]$sp.Error
        $PSBoundParameters['SpareNote'] = [string]$sp.Note
        if (-not $sp.Error) {
            $PSBoundParameters['SpareMinutes'] = [int]$sp.Minutes
            $Target = $sp.Target
            $PSBoundParameters['Target'] = [string[]]@($sp.Target)
        }
    }
    # relative to the shell's folder and drives, which only the shell knows
    $full = { param($p) try { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($p) } catch { $p } }
    if ($PSBoundParameters.ContainsKey('New') -and ([string]$New).Trim()) { $PSBoundParameters['New'] = [string](& $full $New) }
    if ($Attach) { $PSBoundParameters['Attach'] = [string[]]@($Attach | Where-Object { $_ } | ForEach-Object { & $full $_ }) }
    $alone = @('New', 'Reserve', 'Checkpoint', 'LiveIn', 'AutoContinue', 'Use', 'Every', 'Worktree' | Where-Object { $PSBoundParameters.ContainsKey($_) })
    if (-not $alone -and -not (@($Target) -join ' ').Trim()) { Write-ChatqCheatSheet }
    $PSBoundParameters['Ps'] = (Get-Process -Id $PID).Path
    $PSBoundParameters['Culture'] = Get-ChatqCultureArg
    $PSBoundParameters['Width'] = Get-ChatqWidth
    Invoke-ChatCli chatq $PSBoundParameters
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
    # what only the shell knows: its own exe for the watcher, its culture,
    # its console's width
    $PSBoundParameters['Ps'] = (Get-Process -Id $PID).Path
    $PSBoundParameters['Culture'] = Get-ChatqCultureArg
    $PSBoundParameters['Width'] = Get-ChatqWidth
    Invoke-ChatCli chatqrun $PSBoundParameters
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
    Invoke-ChatCli chatrun $PSBoundParameters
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
    Invoke-ChatCli chatruns $PSBoundParameters
}

function chatconsole {
    <#
    .SYNOPSIS
    The queue beside the overlay's panel: what waits, runs and was cut off, and a prompt into a new chat.
    .DESCRIPTION
    The console is a column beside the overlay's panel, as tall as the panel,
    on the side with more room; the panel stays. It is the queue: a search box
    over one list under its projects - the jobs, VS Code's tasks and the chats
    cut off by the limit (Continue, or Continue all - ahead of the prompts
    waiting). A search looks in every chat too; a chat picked opens its card
    on the panel, to write to it there. A project's + queues a prompt into a
    new chat. A job's box has its outcome, a waiting job's When (Now, Next in
    line, In turn), Cancel and Requeue; a bin on its row removes it.
    It closes with what opened it: the queue button on the panel's bar, the
    tray menu, or Ctrl+Alt+Shift+Q with the column in front (behind another
    window the key brings it forward). Alt+F4 closes it too. Esc never does:
    it shuts the open box, else clears the search. Open or closed is
    remembered, and folding Panel view or hiding the panel takes the column
    with it.
    This starts the overlay if it is not running. Windows only.
    #>
    Invoke-ChatCli chatconsole
}

function chatusage {
    <#
    .SYNOPSIS
    Tokens and turns per day or per project, read from the transcripts.
    .DESCRIPTION
    Adds up what Claude Code's transcripts record for each reply - input and
    output tokens, the cache written and the cache read, and the turns (one
    per reply) - for each of the last days, with a total line. The way
    ccusage does, but from the transcripts this tool already reads. Subagent
    work is counted: it is real spend. A reply Claude Code wrote twice counts
    once. Days are your local days.
    There is no dollar cost: prices change, and a figure that was right when
    this was written is wrong a month on. Multiply by the price you pay.
    Claude only for now: Codex rollouts carry token counts too, but this
    does not read them yet.
    .PARAMETER Days
    How many days back, today included. 7 by default.
    .PARAMETER ByProject
    One line per project folder instead of per day - most useful with
    -AllProjects.
    .PARAMETER AllProjects
    Every project rather than the one this directory belongs to.
    .PARAMETER Provider
    claude (the default) or codex; codex has no figures yet and says so.
    .EXAMPLE
    chatusage
    .EXAMPLE
    chatusage -Days 30 -ByProject -AllProjects
    .LINK
    chatdigest
    #>
    param(
        [ValidateRange(1, 3650)][int]$Days = 7,
        [switch]$ByProject,
        [switch]$AllProjects,
        [ValidateSet('claude', 'codex')][string[]]$Provider
    )
    Invoke-ChatCli chatusage $PSBoundParameters
}

function chatrm {
    <#
    .SYNOPSIS
    Delete a local AI chat - into the Recycle Bin, on a Mac the Trash.
    .DESCRIPTION
    A whole id is unambiguous, so it deletes outright. A title, or part of an
    id, can match several chats, so those are walked one by one.

    Titles match on substring, so part of a title is a search, not a choice.
    A single match found that way is shown in full and asked about before
    anything goes - and at the prompt, Enter fills the title in the way Tab
    would instead of running, so the whole of it is on screen before a second
    Enter acts on it. A title typed in full deletes as it always did, and
    -Force skips the asking entirely.

    Tab fills in the whole argument - title or id, quoted or not - from the
    index that chatfind keeps warm; run chatindex to rebuild it.

    Every AI's chat goes to the Recycle Bin or the Trash and nowhere else,
    with what it leaves beside it. A chat the bin will not take is kept, and
    that is said; nothing is ever deleted for good. Its entries also come out
    of the history files its AI keeps for all chats (Claude's and Codex's
    history.jsonl, Codex's session_index.jsonl, Gemini CLI's logs.json), every
    other line left as it was.

    A chat in use is kept: a Claude chat working, open in a terminal or with
    background work; a Codex thread open in Codex, written in the last minute
    or still needed by a fork; an Antigravity chat open in agy. A Copilot CLI
    chat is deleted in Copilot CLI, with /session delete.
    .PARAMETER Target
    One or more ids (part of one is fine), or a chat title.
    .PARAMETER Provider
    Limit to claude, copilot, codex, gemini or antigravity. Defaults to all of
    them.
    .PARAMETER Force
    Skip the confirmation prompts. Part of an id then takes every chat it
    matches, as part of a title does.
    .PARAMETER AllProjects
    Match titles from every project rather than the one this directory belongs
    to. Ids always reach any project.
    .PARAMETER NoWait
    Say whether the window is safe to reload and return, instead of waiting.
    By default, while a VS Code window is up, chatrm waits after deleting until
    nothing in this project's chats has been written for a minute, then says
    the window is safe to reload. A reload restarts the extensions, so one
    taken mid-answer loses that answer. The wait blocks the shell; Ctrl+C
    stops it and deletes nothing back.
    .PARAMETER WaitForIdle
    The default now; still accepted, so scripts that pass it keep working.
    .PARAMETER DropJobs
    A chat with a prompt queued for it by chatq is kept, and the job named.
    -DropJobs drops those jobs first - cancelling one that is running and
    waiting for it to stop - and then deletes.
    .EXAMPLE
    chatrm 44e899d3
    .EXAMPLE
    chatrm "Review uncommitted changes"
    .LINK
    chatfind
    .LINK
    chatarchive
    #>
    param(
        [Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Target,
        [string[]]$Provider,
        [switch]$Force,
        [switch]$AllProjects,
        [switch]$NoWait,
        [switch]$WaitForIdle,
        [switch]$DropJobs
    )
    Invoke-ChatCli chatrm $PSBoundParameters
    # the window writes some of a deleted chat back: watched for
    if (Test-Path -LiteralPath $script:ChatTombPath) { Start-ChatGhostWatch }
}

function chatarchive {
    <#
    .SYNOPSIS
    Put a local AI chat out of the way without losing it; chatrestore brings
    it back.
    .DESCRIPTION
    A Claude chat and its leftovers move to data/archive/, with a manifest of
    where each came from; a Codex thread goes through codex archive. Copilot
    chats have an archive of their own in VS Code, Gemini CLI chats are not
    archived yet (chatrm deletes one) and Antigravity CLI chats are kept
    (chatrm deletes one, through agy). A chat at work is kept: a
    Claude chat working or open in a terminal, a Codex thread written in the
    last minute or with a turn that has not ended. An idle Claude chat open
    in a VS Code window is archived and its tab asked to close, as chatrm
    does; where no window names its tab it is kept.

    Picks its chats as chatrm does: a whole id outright, a title by substring,
    shown in full and asked about when only part of it was typed, and Tab
    fills in the whole argument from the index.
    .PARAMETER Target
    One or more ids (part of one is fine), or a chat title.
    .PARAMETER Provider
    Limit to claude, copilot, codex, gemini or antigravity. Defaults to all of
    them; a Copilot, Gemini CLI or Antigravity chat is named and kept.
    .PARAMETER Force
    Skip the confirmation prompts. Part of an id then takes every chat it
    matches, as part of a title does.
    .PARAMETER AllProjects
    Match titles from every project rather than the one this directory belongs
    to. Ids always reach any project.
    .PARAMETER NoWait
    Say whether the window is safe to reload and return, instead of waiting
    for this project's chats to go quiet, as chatrm does.
    .PARAMETER WaitForIdle
    The default; accepted, as chatrm accepts it.
    .PARAMETER DropJobs
    A chat with a prompt queued for it by chatq is kept, and the job named.
    -DropJobs drops those jobs first, then archives.
    .PARAMETER OlderThan
    Days, 1 to 3650. Archives the Claude chats whose transcript has not been
    written for more than that many days, before Claude Code's own cleanup
    (cleanupPeriodDays in its settings.json, 30 unless set) deletes them. The
    target is optional with it, and narrows the chats by title as usual. The
    chats are listed, oldest first, and one question covers them all; -Force
    skips it. Claude chats only: Codex and Copilot keep their own, and Gemini
    CLI and Antigravity chats are not archived.
    .PARAMETER WhatIf
    With -OlderThan, list the chats and change nothing.
    .EXAMPLE
    chatarchive 44e899d3
    .EXAMPLE
    chatarchive "Parser rewrite"
    .EXAMPLE
    chatarchive -OlderThan 25
    .LINK
    chatrestore
    .LINK
    chatrm
    #>
    param(
        [Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Target,
        [string[]]$Provider,
        [switch]$Force,
        [switch]$AllProjects,
        [switch]$NoWait,
        [switch]$WaitForIdle,
        [switch]$DropJobs,
        [ValidateRange(1, 3650)][int]$OlderThan,
        [switch]$WhatIf
    )
    Invoke-ChatCli chatarchive $PSBoundParameters
    if (Test-Path -LiteralPath $script:ChatTombPath) { Start-ChatGhostWatch }
}

function chatrestore {
    <#
    .SYNOPSIS
    Bring back a chat that chatarchive put away. With nothing typed, list
    the archive.
    .DESCRIPTION
    A Claude chat moves back to where it was, leftovers and all, and shows up in
    the panel after a window reload. A Codex thread goes through codex
    unarchive. Nothing with messages in it is written over. Tab completes the
    archived titles.
    .EXAMPLE
    chatrestore
    .EXAMPLE
    chatrestore 'Parser rewrite'
    .LINK
    chatarchive
    #>
    param([Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Target)
    Invoke-ChatCli chatrestore $PSBoundParameters
}

function chatclean {
    <#
    .SYNOPSIS
    Delete ghost chats - transcripts that hold no messages at all - and list
    again the Claude chats Claude Code left out of its lists.
    .DESCRIPTION
    Clicking a chat in the VS Code list after its transcript was deleted makes
    the extension write the session back as a stub: a title line, a mode line,
    nothing else. Those stubs then show up as ghost rows, and clicking them
    again makes more. This finds and removes them.

    A file counts as empty only if it is under 64 KB AND contains no user or
    assistant message at all, so a real chat can never match. What goes, goes
    to the Recycle Bin or the Trash, as chatrm's does.

    First, every Claude chat a claude -p run hid from Claude Code's lists by
    its tail is listed again, with the one line a run into it adds as it ends
    - for chats hidden before 0.8.1, or by a watcher that died mid-run. A chat
    in use is left, and said; run chatclean again once it is idle.
    .PARAMETER Force
    Delete every ghost found without asking.
    .EXAMPLE
    chatclean
    #>
    param([Parameter(Position = 0)][string[]]$Provider, [switch]$Force)
    Invoke-ChatCli chatclean $PSBoundParameters
    if (Test-Path -LiteralPath $script:ChatTombPath) { Start-ChatGhostWatch }
}

function Start-ChatCliGhostWatch {
    # the exe takes a rewritten chat back but watches nothing: the watch for
    # one not yet written back is the shell's (Start-ChatGhostWatch)
    if ([System.IO.File]::Exists($script:ChatTombPath)) { Start-ChatGhostWatch }
}

function ConvertTo-ChatFound {
    # one line of chatfind's JSON as its object. The casts are the types
    # scripts read: the editions' ConvertFrom-Json differ
    param([string]$Line)
    Set-StrictMode -Off
    $o = $Line | ConvertFrom-Json
    [pscustomobject][ordered]@{
        Title = [string]$o.Title; Titled = [string]$o.Titled; Provider = [string]$o.Provider; Id = [string]$o.Id; Group = [string]$o.Group
        Age = [string]$o.Age; LastAt = [string]$o.LastAt; Touched = [string]$o.Touched; MB = [double]$o.MB
        First = [string]$o.First; Recent = [string]$o.Recent
    }
}

function ConvertTo-ChatProviderRow {
    # one line of chatproviders' JSON as its object; a CLI field there is
    # none of stays $null
    param([string]$Line)
    Set-StrictMode -Off
    $o = $Line | ConvertFrom-Json
    [pscustomobject][ordered]@{
        Provider = [string]$o.Provider; Present = [bool]$o.Present; Chats = [int]$o.Chats; MB = [double]$o.MB; Root = [string]$o.Root
        Cli = $o.Cli; CliVersion = $o.CliVersion; CliFrom = $o.CliFrom; Warning = $o.Warning
    }
}

function chatfind {
    <#
    .SYNOPSIS
    Find local AI chat transcripts by title or message text.
    .DESCRIPTION
    Searches Claude Code, Copilot Chat, Codex, Gemini CLI and Antigravity CLI transcripts on this machine and
    returns one object per match, so results can be piped. Also refreshes the
    index that makes chatrm's tab completion instant.
    .PARAMETER Text
    Text to look for in the chat title and the first/last user messages.
    .PARAMETER Provider
    Limit the search: claude, copilot, codex, gemini, antigravity, copilotcli. Defaults to all of them.
    .PARAMETER Deep
    Match anywhere in the transcript rather than title and previews. Slower.
    .PARAMETER All
    Include subagent / workflow transcripts, which are hidden by default.
    .PARAMETER AllProjects
    Search every project rather than the one this directory belongs to.
    .EXAMPLE
    chatfind "brownout"
    .EXAMPLE
    chatfind gitignore -Provider copilot | Select-Object Title, Id, Age
    .LINK
    chatrm
    #>
    param(
        [Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Text,
        [string[]]$Provider,
        [switch]$Deep,
        [switch]$All,
        [switch]$AllProjects
    )
    Invoke-ChatCli chatfind $PSBoundParameters | ForEach-Object { ConvertTo-ChatFound $_ }
    Start-ChatCliGhostWatch
}

function chatproviders {
    <#
    .SYNOPSIS
    Show which chat tools were found on this machine, and where they store chats.
    .DESCRIPTION
    For Claude Code, Codex, Antigravity and Copilot CLI, also the CLI chatq
    runs their queued prompts with: its path, version, and where it was found -
    on PATH, the VS Code extension's copy, agy's own install, or CHATQ_CLAUDE /
    CHATQ_CODEX / CHATQ_ANTIGRAVITY / CHATQ_COPILOTCLI. Warning says when the
    one on PATH is older than the extension's, which chatq would then not use.
    #>
    Invoke-ChatCli chatproviders | ForEach-Object { ConvertTo-ChatProviderRow $_ }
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
    Invoke-ChatCli chatindex $PSBoundParameters
    Start-ChatCliGhostWatch
}

function chat {
    <#
    .SYNOPSIS
    Cheat sheet for the chat commands. Type chat<Tab> to cycle through them.
    #>
    Invoke-ChatCli chat
}

function chatdigest {
    <#
    .SYNOPSIS
    What each chat did since a time, in one screen.
    .DESCRIPTION
    Lists the chats that did anything since then, newest first: how long ago,
    the project, the title and whether it is working, waits on you or is
    idle; under it the last prompt typed, and - for a chat the queue sent
    to - what data/logs/jobs.log says its jobs did. Reads each transcript's
    tail only, through the index.
    .PARAMETER Since
    How far back: 12h, 1d (the default), 90m, or a time of day like 09:00 -
    today's, or yesterday's while it is still ahead.
    .PARAMETER Provider
    Limit it: claude, copilot, codex, gemini, antigravity, copilotcli. Defaults to all of them.
    .PARAMETER AllProjects
    Every project rather than the one this directory belongs to.
    .EXAMPLE
    chatdigest
    .EXAMPLE
    chatdigest -Since 12h -AllProjects
    .LINK
    chatfind
    #>
    param(
        [Parameter(Position = 0)][string]$Since = '1d',
        [string[]]$Provider,
        [switch]$AllProjects
    )
    Invoke-ChatCli chatdigest $PSBoundParameters
    Start-ChatCliGhostWatch
}

function chatcache {
    <#
    .SYNOPSIS
    Which chats' prompt cache is still warm, and for how long.
    .DESCRIPTION
    Claude keeps a chat's prompt cached for 5 minutes from the request that
    brought its last reply, or 1 hour when that chat writes the longer
    cache; each request that reads it starts the time again. Resume a chat while it is warm and the prompt
    comes back cheap; once it is cold the whole prompt is paid for again.
    Lists the chats of the last 24 hours whose cache is warm, soonest to
    expire first: the time left, which cache it is, and how many tokens sit
    in it - what a cold resume would send again - then how many are cold.
    A chat at work right now is shown as that, with no countdown: it keeps
    its cache warm itself. Read only. Claude only; Codex is not covered.
    .PARAMETER AllProjects
    Every project rather than the one this directory belongs to.
    .PARAMETER Provider
    claude (the default) or codex; codex is not covered and says so.
    .EXAMPLE
    chatcache
    .EXAMPLE
    chatcache -AllProjects
    .LINK
    chatusage
    #>
    param(
        [switch]$AllProjects,
        [ValidateSet('claude', 'codex')][string[]]$Provider
    )
    Invoke-ChatCli chatcache $PSBoundParameters
    Start-ChatCliGhostWatch
}

function chatchanges {
    <#
    .SYNOPSIS
    The files each turn of a chat changed.
    .DESCRIPTION
    For a chat, lists its last turns that changed files, newest last: the
    time and the first line of the prompt, then each file the turn edited,
    with how many edits it took and whether a Write created it. Paths are
    relative to the chat's project folder. Read-only; it reads the
    transcript's Edit, MultiEdit, Write and NotebookEdit calls, so a file
    changed by a command (a Bash sed, a formatter, git) is not on it.

    The chat is picked as chatq picks one: an id, a title or part of one;
    with none given, the newest Claude chat of this project. Tab fills in
    the title.

    Subagents' edits are counted, in the turn that was current when the
    subagent made them - a background agent that outlives its turn lands in
    a later one. Claude chats only: Codex chats are not read yet, and the
    command says so.
    .PARAMETER Target
    A chat id (a prefix is fine) or title. Left out: this project's newest
    Claude chat.
    .PARAMETER Turns
    How many turns, counting the ones that changed files: 5 by default. The
    turns that only talked are not listed.
    .PARAMETER Since
    Only edits made from then on: 12h, 1d, 90m, or a time of day like 09:00.
    A turn prompted earlier that was still editing then is listed, with just
    those edits. With it and no -Turns, every turn since then is listed.
    .PARAMETER AllProjects
    Look for the title in every project, not only this one's first.
    .EXAMPLE
    chatchanges
    .EXAMPLE
    chatchanges "Parser rewrite" -Turns 10
    .EXAMPLE
    chatchanges -Since 09:00
    .LINK
    chatdigest
    #>
    param(
        [Parameter(Position = 0, ValueFromRemainingArguments)][string[]]$Target,
        [ValidateRange(1, 1000)][int]$Turns = 5,
        [string]$Since,
        [switch]$AllProjects
    )
    Invoke-ChatCli chatchanges $PSBoundParameters
    Start-ChatCliGhostWatch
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
    Invoke-ChatCli chatprompts $PSBoundParameters
}

$script:ChatRunCompleter = {
    param($cmd, $param, $word)
    Get-ChatCliCompletion runs $word
}
# -ParameterName takes one name
foreach ($chatRunParam in 'Stop', 'Wait', 'Go', 'Refuse') { Register-ArgumentCompleter -CommandName chatrun -ParameterName $chatRunParam -ScriptBlock $script:ChatRunCompleter }
Remove-Variable chatRunParam -EA SilentlyContinue
Register-ArgumentCompleter -CommandName chatrestore -ParameterName Target -ScriptBlock {
    param($cmd, $param, $word)
    Get-ChatCliCompletion archived $word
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
    an alert is out; -Listen always keeps the watcher listening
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
    Invoke-ChatCli chatnotify $PSBoundParameters
}

function cyberdeck {
    <#
    .SYNOPSIS
    A small always-on-top panel: usage live at the top, every open Claude chat and the queue beneath. On Windows it starts with every shell and VS Code window unless -AutoStart off.
    .DESCRIPTION
    Each open chat is a row: project, title, and whether it is working
    (green), waiting on you (amber, at the top), or idle (grey). On Windows
    the row is a tile in that colour alone: a mark for where the chat is
    open, over a seven-segment clock - how long it has worked, waited or
    sat idle, or how long until it resets or sends; its project and title
    are on the card a rest on it brings up. A Mac's panel is the same one.
    With -Print a row's newest prompt is under it.
    Chats the limit cut off are red, with when it resets; once it is
    over, the panel says how many it cut off and continues them if you say
    so (chatq -AutoContinue off only marks them). Queued prompts
    are rows too (purple), or ride on their chat's row when it is open. On
    Windows, a chat that finished a turn while you were elsewhere, since
    you last opened it from the overlay, has a small dot, cyan in the dark
    look and blue in the light - not one whose window was in front as it
    finished; macOS has no such dot.
    Under them, on Windows, a faint Recent list: the newest chats not open,
    each openable as a tab like an open one. Usage sits at the top, a line
    for each of Claude, Codex and Copilot, each ending with when its figure
    is from - or as bars with a countdown to each reset. On Windows the
    panel is only as wide as a tile, and usage is a thin bar a window for
    those with a chat or job open now, its figures on the card a rest on
    it brings up. Claude's is asked
    live from its usage endpoint every five minutes while a chat works,
    every fifteen while all are idle, and on the refresh button; Copilot's
    through the GitHub CLI (gh) every fifteen; Codex's from
    codex app-server, which spends no turn on it, every five minutes while
    Codex works and fifteen while it is idle - or what Codex wrote on its
    last run, when that is newer.

    Clicks go through it and it never takes focus. On Windows a bar along
    its top strip is the exception: shown with the panel, it takes the
    mouse, so hold it anywhere off its buttons to drag the panel. Its
    buttons are collapse to the counts, refresh usage, settings (opacity,
    rows, theme, how many recent chats, and whether chats the limit cut
    off are asked about or only marked), then, as on any window, minimize
    (to the tray - the tray icon shows it again), the queue's button
    (chatconsole: opens and closes the column beside the panel) and
    close. Rest the pointer on the panel and its top and bottom edges come, to drag for rows and then recent chats. The hotkey (Ctrl+Alt+Shift+O) or
    the tray menu unlocks the whole panel to drag; it locks again by itself
    two minutes after the pointer leaves. Windows and macOS (untested by
    hand);
    elsewhere -Print shows the same in the console. charlie, its name from
    0.10.11 to 0.11.10, still works. On Windows it is chatq-overlay.exe, the
    Rust host and its panel in one process, which the VS Code extension puts
    under bin/<version>/x86_64-pc-windows-msvc/ beside the script; a git
    checkout builds and stages it with powershell -File native\stage.ps1.
    On a Mac it is chatq-overlay, under bin/<version>/universal-apple-darwin/
    (a git checkout: sh native/stage-mac.sh).
    With none there (a failed download; a checkout not staged since a bump)
    there is no overlay, and overlay.log says what to do. overlay.host and overlay.panel ps in config.json are ignored.
    .PARAMETER Stop
    Close it.
    .PARAMETER Unlock
    Take the mouse, to drag it somewhere else. -Lock lets clicks through again.
    .PARAMETER Reset
    Back to the main screen's top-right corner.
    .PARAMETER Collapse
    Fold to the counts: how many chats wait, work or idle, and usage, as marks with figures. In Character view only the quest list folds, to a title a project. -Expand undoes it.
    .PARAMETER Refresh
    Ask Claude's usage endpoint now - unless it said to wait, which the panel shows.
    .PARAMETER Print
    One pass, drawn in this console.
    .PARAMETER AutoStart
    on (the default on Windows): start it with every new shell and every VS Code window, the way the watcher comes back after a reboot. vscode: with every VS Code window, never with a shell. off: only when asked for by name. A shell started to run a command (powershell -Command, -File or -EncodedCommand, with no -NoExit) never starts it.
    .PARAMETER Hotkey
    The key that unlocks it or shows it: Ctrl+Alt+Shift+O by default, none for no key.
    .PARAMETER LiveUsage
    off: show only Claude Code's own cached usage figure, and never ask the endpoint.
    .PARAMETER Theme
    vscode (the default): VS Code's colour theme, as the extension writes it, the window last used deciding, and the dark look until it has. Or dark (blue-black, cyan and gold), light, or system - following the OS's own light or dark setting.
    .PARAMETER Opacity
    How opaque the panel is, 0.3 to 1 - or as a percent, 30 to 100.
    .PARAMETER Width
    260 to 800 (380 by default), kept in config.json. The panel does not use it: it is as wide as a tile.
    .PARAMETER Rows
    How many chat rows it shows at most, 1 to 30 (8 by default); the rest are counted on a line of their own.
    .PARAMETER Compact
    on: one line a chat, no newest prompt under it - with -Print. off (the default): the prompt line too. The panel's row is its tile alone either way.
    .PARAMETER ChipDelay
    How long the pointer rests on a chat's row before its open chip comes, in milliseconds: 100 to 3000, 400 by default.
    .PARAMETER Recent
    How many of the newest chats not open are listed under the open ones: 0 to 20, 5 by default; 0 is no Recent list.
    .PARAMETER Console
    Open the console: the queue, as a column beside the overlay's panel, which stays. Search it and every chat, change or send a job, start a new chat from a project's +; a chat picked opens its card on the panel, to write to it there. The queue button on the panel's bar closes it, as it opened it; Esc only shuts the open box or clears the search. Open or closed is remembered. Starts the overlay if it is not running. Windows only.
    .PARAMETER ConsoleHotkey
    The key that opens the console: Ctrl+Alt+Shift+Q by default, none for no key. With the console in front it closes it; behind another window it brings it forward.
    .PARAMETER NextHotkey
    The key that opens the next chat that needs you - waiting, then cut off, then finished and unread; press again for the one after: Ctrl+Alt+Shift+U by default, none for no key. Windows only.
    .PARAMETER UsageView
    With -Print - lines (the default): usage as one line a provider. bars: a bar and a reset countdown per window. The panel draws a thin bar per window, its figures on its card.
    .PARAMETER CopilotUsage
    off: no Copilot line, and gh is never run for it.
    .PARAMETER CodexUsage
    off: Codex's line only from what Codex wrote on its last run, and codex app-server is never started for it.
    .PARAMETER AntigravityUsage
    off: no Antigravity line, and agy is never run for usage.
    .PARAMETER ServiceStatus
    on (the default): on Windows, the overlay asks status.claude.com about every 2 minutes, and status.openai.com too when Codex is installed, and shows a STATUS note and a small box when Claude Code or Claude API, or Codex's CLI or API, is not operational. chatqlist and chatdoctor say it too. off: nothing is asked.
    .EXAMPLE
    cyberdeck
    .EXAMPLE
    cyberdeck -ServiceStatus off
    .EXAMPLE
    cyberdeck -AutoStart off
    .EXAMPLE
    cyberdeck -Theme system -Opacity 85
    .EXAMPLE
    cyberdeck -Theme vscode
    .EXAMPLE
    cyberdeck -Rows 12
    .EXAMPLE
    cyberdeck -Compact on -ChipDelay 250
    .EXAMPLE
    cyberdeck -Recent 10
    #>
    [CmdletBinding()]
    param(
        [switch]$Stop, [switch]$Unlock, [switch]$Lock, [switch]$Reset, [switch]$Print,
        [switch]$Collapse, [switch]$Expand, [switch]$Refresh, [switch]$Console,
        [ValidateSet('on', 'off', 'vscode')][string]$AutoStart,
        [string]$Hotkey,
        [string]$ConsoleHotkey,
        [string]$NextHotkey,
        [ValidateSet('on', 'off')][string]$LiveUsage,
        [ValidateSet('dark', 'light', 'system', 'vscode')][string]$Theme,
        [double]$Opacity,
        [int]$Width,
        [int]$Rows,
        [ValidateSet('on', 'off')][string]$Compact,
        [int]$ChipDelay,
        [int]$Recent,
        [ValidateSet('lines', 'bars')][string]$UsageView,
        [ValidateSet('on', 'off')][string]$CopilotUsage,
        [ValidateSet('on', 'off')][string]$CodexUsage,
        [ValidateSet('on', 'off')][string]$AntigravityUsage,
        [ValidateSet('on', 'off')][string]$ServiceStatus
    )
    # -Print draws in this console, whose width only the shell knows
    if ($Print) { Invoke-ChatCli 'cyberdeck' @{ Print = $Print; Width = (Get-ChatqWidth) }; return }
    Invoke-ChatCli 'cyberdeck' $PSBoundParameters
}
