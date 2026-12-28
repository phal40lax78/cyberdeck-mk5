# Cyberdeck Mk.5, src/discoverability.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region discoverability -------------------------------------------------------

function Compare-ChatVersion {
    # -1 A older, 0 same, 1 A newer, $null if either side will not parse.
    # $null is not "equal" - a stamp written by hand, or by some future format,
    # has to read as a change rather than silently as "unchanged".
    param([string]$A, [string]$B)
    $pa = $null
    $pb = $null
    if (-not [version]::TryParse($A, [ref]$pa)) { return $null }
    if (-not [version]::TryParse($B, [ref]$pb)) { return $null }
    return $pa.CompareTo($pb)
}

function Get-ChatBuildStamp {
    <#
    Where this copy was built from, for chatinstall's version line and the
    chat header: data/build.json, which tools/install-local.ps1 copies there
    from the payload it deployed (extension/build.js writes it). Dirty:
    "working tree <7-char sha> + <n> changed, <built, local 'd MMM HH:mm'>";
    clean: "commit <7-char sha>". '' - never an error - for none, one
    unreadable or not the shape, or one at another version than -Version
    (this loader's): a Marketplace install has no stamp, and a stamp left by
    the version before says nothing of these scripts. -Path and -Version
    are for tests.
    #>
    param([string]$Path, [string]$Version = $script:ChatVersion)
    try {
        if (-not $Path) { $Path = Join-Path (Join-Path $script:ChatRoot 'data') 'build.json' }
        if (-not [System.IO.File]::Exists($Path)) { return '' }
        $b = [System.IO.File]::ReadAllText($Path) | ConvertFrom-Json
        if ([string]$b.version -cne [string]$Version) { return '' }
        $sha = [string]$b.commit
        if ($sha -notmatch '^[0-9a-fA-F]{7,}$') { return '' }
        $sha = $sha.Substring(0, 7)
        if ($b.dirty -eq $false) { return "commit $sha" }
        if ($b.dirty -ne $true) { return '' }
        $out = "working tree $sha"
        if ($b.changed -is [int] -or $b.changed -is [long]) { $out += " + $($b.changed) changed" }
        # Windows PowerShell 5.1 leaves the ISO text a string, 7 makes it a
        # DateTime already in local time
        $at = $null
        if ($b.built -is [datetime]) { $at = $b.built.ToLocalTime() }
        else {
            $o = [datetimeoffset]::MinValue
            if ([datetimeoffset]::TryParse([string]$b.built, [cultureinfo]::InvariantCulture, [System.Globalization.DateTimeStyles]::AssumeUniversal, [ref]$o)) { $at = $o.LocalDateTime }
        }
        if ($at) { $out += ", $($at.ToString('d MMM HH:mm', [cultureinfo]::InvariantCulture))" }
        return $out
    }
    catch { return '' }
}

# Any profile line that loads this file under a name it has had, or loads one
# of the two tools it replaced - chatrm and chatq define the same commands.
$script:ChatProfilePattern = '(chatrm|deleteLocalChat|chatq|VS-code-chat-manager|claude-codex-chat-manager|Charlie-and-the-chat-factory|Chat-Session-Agent-Mk5)\.ps1'
# This file's name and its folder's before 0.11.11. An update leaves a
# stand-in under the old name beside it (extension/setup.js, install.ps1),
# so a line naming it still loads this copy, and the folder keeps being the
# default while it holds the tool.
# Deferred: DEFERRED.md "The old name's alias and loader"
$script:ChatLoaderBefore = 'Charlie-and-the-chat-factory.ps1'
$script:ChatFolderBefore = 'Charlie-and-the-chat-factory'

# Deferred: DEFERRED.md "Start at boot"
function chatinstall {
    <#
    .SYNOPSIS
    Add this script to your PowerShell profile, so the chat commands are there in
    every new shell. Dot-source the file once, then run chatinstall.
    .DESCRIPTION
    Writes the dot-source line into $PROFILE, creating the profile if there is
    none, and backing it up to $PROFILE.bak first. The script knows where it is,
    so no path has to be typed twice. A line left behind by an older copy is
    replaced rather than left to load nothing - run this again after moving the
    file.
    .PARAMETER Force
    Rewrite the line even when it is already there.
    .PARAMETER NoRestart
    Leave a running watcher and overlay on the copy they run. The VS Code
    extension installs into each PowerShell's profile in turn, and restarts
    them once, after the last.
    .EXAMPLE
    . C:\tools\Chat-Session-Agent-Mk5\Chat-Session-Agent-Mk5.ps1
    chatinstall
    #>
    [CmdletBinding()]
    param([switch]$Force, [switch]$NoRestart)
    Set-StrictMode -Off

    $me = $script:ChatScriptPath
    if (-not $me) {
        Write-Host '  cannot tell where this file is' -ForegroundColor Yellow
        Write-Host '  dot-source it by path first:  . C:\path\to\Chat-Session-Agent-Mk5.ps1' -ForegroundColor DarkGray
        return
    }
    # only Windows marks downloads; elsewhere the cmdlet does not exist at all.
    # The parts in src/ too: a zip Explorer unpacked marks every file in it.
    if (Get-Command Unblock-File -EA SilentlyContinue) {
        Unblock-File -LiteralPath $me -EA SilentlyContinue
        Get-ChildItem -LiteralPath (Join-Path $script:ChatRoot 'src') -Filter *.ps1 -EA SilentlyContinue | Unblock-File -EA SilentlyContinue
    }

    # read before anything is written: data/ outlives the .ps1 an update
    # overwrites, so this is the only trace of which copy was here before
    $was = $null
    if (Test-Path -LiteralPath $script:ChatVersionPath) {
        $was = Get-Content -LiteralPath $script:ChatVersionPath -TotalCount 1 -EA SilentlyContinue
        if ($was) { $was = $was.Trim() }
    }

    $dir = Split-Path $PROFILE -Parent
    if ($dir -and -not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    $lines = if (Test-Path -LiteralPath $PROFILE) { @(Get-Content -LiteralPath $PROFILE) } else { @() }

    # every name this file has had: deleteLocalChat.ps1, then chatrm.ps1, and
    # chatq.ps1 for the queue half. A profile still holding one of those lines
    # has to be repaired, not added to - and both chatrm and chatq loaded next
    # to this one would redefine the same commands
    $mine = @($lines | Where-Object { $_ -match $script:ChatProfilePattern })
    # IndexOf, not -like: a path is not a wildcard pattern, and one containing
    # [ or ] would never match itself - appending a second line every run
    $here = @($mine | Where-Object { $_.IndexOf($me, [StringComparison]::OrdinalIgnoreCase) -ge 0 })
    if ($here -and -not $Force) {
        # Deliberately not a return: a reinstall still has to reach the index
        # check below. Bailing out here meant that deleting data/ and re-running
        # the installer left Tab with nothing to complete from, which is the
        # exact failure this was added to prevent.
        Write-Host '  already installed' -ForegroundColor DarkGray
        Write-Host "    $PROFILE" -ForegroundColor DarkGray
        Write-Host '    the script itself was just overwritten with this copy' -ForegroundColor DarkGray
    }
    else {
        # the whole file is rewritten to drop a stale line, so keep a copy: this
        # is the user's profile and may hold plenty unrelated to us
        if (Test-Path -LiteralPath $PROFILE) { Copy-Item -LiteralPath $PROFILE -Destination "$PROFILE.bak" -Force }
        $kept = @($lines | Where-Object { $_ -notmatch $script:ChatProfilePattern })
        $kept += ". `"$me`""
        Set-Content -LiteralPath $PROFILE -Value $kept -Encoding UTF8

        Write-Host '  installed' -ForegroundColor Green
        Write-Host "    $PROFILE"
        # only the lines that pointed somewhere else were really replaced - counting
        # the current one too claimed "from an older location" on a plain -Force rerun
        $stale = $mine.Count - $here.Count
        if ($stale -gt 0) {
            Write-Host "    replaced $stale line$(if ($stale -ne 1) { 's' }) from an older location" -ForegroundColor DarkGray
        }
        # Reaching this line means the file was dot-sourced - its path is
        # empty otherwise and it returns above - so the commands are already
        # defined right here. Saying "open a new terminal" sent people off to
        # reopen a shell that was already working.
        Write-Host '    ready in this shell - type chat' -ForegroundColor Green
        Write-Host '    every new shell picks it up from now on' -ForegroundColor DarkGray
    }

    # Both branches print this. "installed" on its own cannot tell a real upgrade
    # from the CDN handing back the copy you already had, which it does for
    # minutes after a push - so say which of the two just happened.
    # the build it came from, when data/build.json says (Get-ChatBuildStamp)
    $stamp = Get-ChatBuildStamp
    $tag = if ($stamp) { " ($stamp)" } else { '' }
    if (-not $was) {
        Write-Host "    version $script:ChatVersion$tag" -ForegroundColor DarkGray
    }
    elseif ($was -eq $script:ChatVersion) {
        Write-Host "    version $script:ChatVersion - unchanged$tag" -ForegroundColor DarkGray
    }
    elseif ((Compare-ChatVersion $was $script:ChatVersion) -eq 1) {
        Write-Host "    DOWNGRADED $was -> $script:ChatVersion$tag" -ForegroundColor Yellow
        Write-Host '    an older copy just overwrote a newer one' -ForegroundColor Yellow
    }
    else {
        Write-Host "    updated $was -> $script:ChatVersion$tag" -ForegroundColor Green
    }

    # Either path, first install or reinstall. Tab reads the index and never
    # builds it - a keypress cannot afford 30s - so anything that removed data/
    # left nothing to complete from until some search happened to run.
    if (-not (Test-Path -LiteralPath $script:ChatIndexPath)) {
        Write-Host '    building the index for Tab completion (~30s)...' -ForegroundColor DarkGray
        # never let this fail the install - the index rebuilds on any search
        try {
            $n = @(Sync-ChatIndex).Count
            Write-Host "    indexed $n chat$(if ($n -ne 1) { 's' })" -ForegroundColor DarkGray
        }
        catch {
            Write-Host '    could not build it - run chatindex when convenient' -ForegroundColor Yellow
        }
    }

    Write-ChatCliReport
    if (-not $NoRestart) { Restart-ChatBackground }

    # The overlay on Windows is the Rust exe alone. The VSIX and install.ps1
    # put it there before this runs; where neither did, or the download
    # failed, say so now rather than leave an overlay that never appears
    try {
        if ($script:ChatqIsWindows -and -not (Get-ChatOverlayPanelExe)) {
            Write-Host "    no overlay on this PC for $script:ChatVersion - there is no chatq-overlay.exe for it" -ForegroundColor Yellow
            Write-Host "      $((Get-ChatOverlayPanelMissing $script:ChatVersion).Fix)" -ForegroundColor DarkGray
        }
    }
    catch {}

    # The extension defaults to ~/Tools/Chat-Session-Agent-Mk5, or to the
    # folder from before 0.11.11 while that one holds the tool and the new one
    # does not exist (extension.js defaultFolder). Anywhere else needs the
    # setting, and without it its prompts simply never appear - a silence
    # that looks like the extension being broken.
    $defaultRoot = Get-ChatDefaultRoot $HOME
    if ($script:ChatRoot -ne $defaultRoot) {
        Write-Host '    using the VS Code extension? set chatManager.folder to' -ForegroundColor DarkGray
        Write-Host "      $($script:ChatRoot)" -ForegroundColor DarkGray
    }

    # last, so a run that died earlier leaves the old stamp alone and the next
    # one still reports the real delta rather than comparing against a version
    # that never finished installing
    try {
        New-ChatqDir (Split-Path $script:ChatVersionPath -Parent)
        Set-Content -LiteralPath $script:ChatVersionPath -Value $script:ChatVersion -Encoding UTF8
    }
    catch {}
}

function chatdoctor {
    <#
    .SYNOPSIS
    Check the install and say what is wrong and how to fix it.
    .DESCRIPTION
    One line per check - ok, warn or fail - and under each warn or fail the
    command that mends it. It only looks: no network, nothing started, and
    no CLI run (the versions chatinstall prints are not asked here). Phone
    topics, keys and the Claude login are never printed, only whether they
    are there.
    .EXAMPLE
    chatdoctor
    #>
    Set-StrictMode -Off
    $checks = @(Get-ChatDoctorChecks)
    Write-Host ''
    foreach ($c in $checks) {
        $col = switch ($c.Tag) { 'ok' { 'Green' } 'warn' { 'Yellow' } default { 'Red' } }
        Write-Host "  $($c.Tag.PadRight(4)) " -NoNewline -ForegroundColor $col
        Write-Host $c.Text
        if ($c.Hint) { Write-Host "    -> $($c.Hint)" -ForegroundColor DarkGray }
    }
    $n = { param($t) @($checks | Where-Object { $_.Tag -eq $t }).Count }
    Write-Host ''
    Write-Host "  $(& $n 'ok') ok, $(& $n 'warn') warn, $(& $n 'fail') fail"
    Write-Host ''
}

function Get-ChatDoctorChecks {
    # chatdoctor's findings, each { Tag ok|warn|fail; Text; Hint }, built
    # from the functions that decide each thing for real (the profile line,
    # the watcher, the overlay, the CLIs ...) rather than a second opinion.
    # A check that throws is a warn of its own, never the end of the rest.
    Set-StrictMode -Off
    $out = New-Object System.Collections.Generic.List[object]
    $add = { param($Tag, $Text, $Hint) $out.Add([pscustomobject]@{ Tag = $Tag; Text = $Text; Hint = $Hint }) }
    $try = {
        param($Name, $Block)
        try { & $Block } catch { & $add 'warn' "could not check $Name - $($_.Exception.Message)" $null }
    }
    $cfg = try { Get-ChatqConfig } catch { [pscustomobject]@{} }
    $jobs = @(try { Get-ChatqJobs } catch { })
    $queued = @($jobs | Where-Object { $_.state -eq 'queued' })

    & $try 'the profile line' {
        $files = @(Get-ChatUninstallProfiles | Where-Object { $_ -and (Test-Path -LiteralPath $_) })
        $with = @($files | Where-Object { @(Get-Content -LiteralPath $_ -EA SilentlyContinue | Where-Object { $_ -match $script:ChatProfilePattern }).Count })
        if (Test-ChatProfileLine) { & $add 'ok' "profile line loads this copy ($($with.Count) of $($files.Count) profile files have one)" $null }
        else { & $add 'warn' 'no line in your profile loads this copy, so new shells do not have the chat commands' 'chatinstall' }
    }

    & $try 'the watcher' {
        if (Test-ChatqWatcherAlive) {
            $p = try { Get-Process -Id ([int](Get-Content -LiteralPath $script:ChatqPidPath -TotalCount 1)) -EA Stop } catch { $null }
            $what = if (-not $p) { 'a watcher' } elseif ($p.ProcessName -eq 'chatqd') { 'chatqd, the native watcher' } else { 'the PowerShell watcher' }
            & $add 'ok' "$what is running" $null
        }
        elseif ($queued.Count) { & $add 'warn' "no watcher is running, and $($queued.Count) queued job$(if ($queued.Count -ne 1) { 's' }) wait for one" 'chatqrun' }
        else { & $add 'ok' 'no watcher running (it starts when something is queued)' $null }
    }

    & $try 'the native watcher' {
        if (-not $script:ChatqNativeTarget) { return }
        # the loader's version on disk, as Get-ChatqWatcherEngine reads it, and
        # bin/<that>/ only: the stable copy in bin/current/ may be an older
        # release's, and telling which means running it
        $ver = Get-ChatqLoaderVersion $script:ChatqScriptPath
        if (-not $ver) { $ver = $script:ChatVersion }
        $bin = Get-ChatqNativePath $ver
        if (-not (Test-ChatqNativeWanted)) { & $add 'ok' 'the engine is set to ps: the PowerShell watcher runs' $null }
        elseif (Test-ChatqNativeFuseBlown $ver) {
            & $add 'warn' "chatqd failed 3 times for $ver, so the PowerShell watcher runs instead" 'delete data/native/fuse.json to let chatqd try again'
        }
        elseif (Test-ChatqNativeRunnable $bin) { & $add 'ok' "chatqd for $ver is there" $null }
        else { & $add 'ok' "no chatqd for $ver here: the PowerShell watcher runs" $null }
    }

    & $try 'the overlay' {
        $exe = if ($script:ChatqIsWindows) { Get-ChatOverlayPanelExe } else { $null }
        # none where only the files were copied, or install.ps1's download
        # failed: a warn while auto-start wants one, else nothing wrong
        if ($script:ChatqIsWindows -and -not $exe) {
            $pv = Get-ChatOverlayPanelVersion
            if (Test-ChatOverlayAutoStart) { & $add 'warn' "no chatq-overlay.exe for $pv, so there is no overlay" (Get-ChatOverlayPanelMissing $pv).Fix }
            else { & $add 'ok' "no chatq-overlay.exe for $pv (auto-start is off)" $null }
        }
        elseif (Test-ChatOverlayAlive) { & $add 'ok' 'the overlay is running' $null }
        elseif (Test-ChatOverlayAutoStart) { & $add 'warn' 'the overlay is not running' 'cyberdeck' }
        else { & $add 'ok' 'the overlay is not running (auto-start is off)' $null }
    }

    # a live chat whose status word this version does not know
    & $try 'what the chats say they do' {
        $odd = @(Read-ChatqSessionRegistry (Join-Path $script:ChatClaudeHome 'sessions') |
                Where-Object { (Get-ChatField $_ 'StatusWord') -and (Test-ChatqSessionAlive $_) } |
                ForEach-Object { [pscustomobject]@{ word = $_.StatusWord; version = $_.Version } })
        if ($odd.Count) {
            $head, $rest = Get-ChatqUnknownStatusText $odd
            & $add 'warn' $head $rest
        }
    }

    # What the overlay last wrote of the providers' status pages
    # (Get-ChatqServiceStatus): its data/overlay.json is read, nothing asked.
    & $try 'service status' {
        $sv = Get-ChatqServiceStatus
        $at = if ($sv.CheckedAt) { ", checked $($sv.CheckedAt.ToString('HH:mm'))" } else { '' }
        switch ($sv.State) {
            'notwatched' { & $add 'ok' 'service status: not watched here (no overlay runs, or this one does not check)' $null }
            'off' { & $add 'ok' 'service status: off (cyberdeck -ServiceStatus on turns it on)' $null }
            'unread' { & $add 'ok' 'service status: not read yet (the overlay asks about every 2 minutes)' $null }
            'unreadable' { & $add 'warn' "service status: could not be read - $($sv.Why)" 'data/logs/overlay.log says why; cyberdeck -ServiceStatus off stops the asking' }
            'ok' {
                # a fresh reading of one page and a failed other: not "all"
                if ($sv.Why) { & $add 'warn' "service status: all operational for what was read, but $($sv.Why)" 'data/logs/overlay.log says why; cyberdeck -ServiceStatus off stops the asking' }
                else { & $add 'ok' "service status: all operational$at" $null }
            }
            default {
                foreach ($it in $sv.Items) {
                    if ($it.Tone -eq 'dim') { & $add 'ok' "service status: $($it.Line)" $null }
                    else { & $add 'warn' "service status: $($it.Line)" $(if ($it.Link) { $it.Link } else { 'cyberdeck -ServiceStatus off stops the asking' }) }
                }
            }
        }
    }

    # Only found, not run: Get-ChatqCliReport asks each one its version, and
    # a CLI that hangs there would hang this; chatinstall prints those
    & $try 'claude' {
        $p = Get-ChatqExePick 'claude'
        if (-not $p) { & $add 'fail' 'no claude CLI found' 'install Claude Code, or set CHATQ_CLAUDE to its path' }
        elseif (-not (Test-Path -LiteralPath $p.Path)) { & $add 'fail' "$($p.From) points at a claude that is not there: $($p.Path)" 'fix CHATQ_CLAUDE, or remove it to use the one on PATH' }
        else { & $add 'ok' "claude found ($($p.From)): $($p.Path)" $null }
    }
    & $try 'codex' {
        $p = Get-ChatqExePick 'codex'
        if (-not $p) { & $add 'ok' 'no codex CLI (only needed for Codex chats)' $null }
        elseif (-not (Test-Path -LiteralPath $p.Path)) { & $add 'fail' "$($p.From) points at a codex that is not there: $($p.Path)" 'fix CHATQ_CODEX, or remove it to use the one on PATH' }
        else { & $add 'ok' "codex found ($($p.From)): $($p.Path)" $null }
    }
    & $try 'agy' {
        $p = Get-ChatqExePick 'antigravity'
        if (-not $p) { & $add 'ok' 'no agy CLI (only needed for Antigravity chats)' $null }
        elseif (-not (Test-Path -LiteralPath $p.Path)) { & $add 'fail' "$($p.From) points at an agy that is not there: $($p.Path)" 'fix CHATQ_ANTIGRAVITY, or remove it to use the one agy installed' }
        else { & $add 'ok' "agy found ($($p.From)): $($p.Path)" $null }
    }
    & $try 'copilot' {
        $p = Get-ChatqExePick 'copilotcli'
        if (-not $p) { & $add 'ok' 'no copilot CLI (only needed for Copilot CLI chats)' $null }
        elseif (-not (Test-Path -LiteralPath $p.Path)) { & $add 'fail' "$($p.From) points at a copilot that is not there: $($p.Path)" 'fix CHATQ_COPILOTCLI, or remove it to use the one on PATH' }
        else { & $add 'ok' "copilot found ($($p.From)): $($p.Path)" $null }
    }

    # the file's presence only: Get-ChatqClaudeToken would open the token
    & $try 'the Claude login' {
        if (Test-Path -LiteralPath (Join-Path $script:ChatClaudeHome '.credentials.json')) { & $add 'ok' 'a Claude login is saved' $null }
        elseif ($script:ChatIsMac) { & $add 'ok' 'the Claude login is in the keychain (not checked)' $null }
        else { & $add 'warn' 'no saved Claude login, so live usage and queued runs cannot sign in' 'run claude once and log in' }
    }

    & $try 'the phone channel' {
        $set = Test-ChatqPhoneChannel $cfg
        $rc = Get-ChatqReplyConfig $cfg
        $paired = [bool]$rc.Paired
        $yn = { param($b) if ($b) { 'yes' } else { 'no' } }
        $say = "phone: a channel is set $(& $yn $set), paired $(& $yn $paired)"
        # replies switched off (reply.on false, or never chosen) is alerts
        # only, a choice: unpaired is a fault only when replies are wanted
        if ($set -and $rc.Wanted -and -not $paired) { & $add 'warn' "$say - a tap on an alert opens nothing" 'chatnotify -Pair' }
        else { & $add 'ok' "$say$(if (-not $set) { ' (optional: chatnotify -Setup)' } elseif (-not $rc.Wanted) { ' (replies off)' })" $null }
    }

    & $try 'data/' {
        $probe = Join-Path $script:ChatqData "doctor-$PID.tmp"
        try {
            New-ChatqDir $script:ChatqData
            [System.IO.File]::WriteAllText($probe, 'x')
            & $add 'ok' "data/ is writable ($script:ChatqData)" $null
        }
        catch { & $add 'fail' "cannot write to $script:ChatqData" 'give your user write access to that folder' }
        finally { try { [System.IO.File]::Delete($probe) } catch {} }
    }

    & $try 'the chat index' {
        if (-not (Test-Path -LiteralPath $script:ChatIndexPath)) {
            & $add 'warn' 'no chat index, so Tab has nothing to complete from' 'chatindex'
            return
        }
        $n = @(Get-ChatIndex).Count
        $hours = [int]((Get-Date) - (Get-Item -LiteralPath $script:ChatIndexPath).LastWriteTime).TotalHours
        $age = if ($hours -lt 48) { "$hours h" } else { "$([int]($hours / 24)) days" }
        if ($n) { & $add 'ok' "chat index has $n chat$(if ($n -ne 1) { 's' }), built $age ago" $null }
        else { & $add 'warn' 'the chat index is empty' 'chatindex' }
    }

    & $try 'the queue' {
        $failed = @($jobs | Where-Object { $_.state -eq 'failed' })
        $say = "queue: $($queued.Count) queued, $(@($jobs | Where-Object { $_.state -eq 'running' }).Count) running, $($failed.Count) failed"
        if ($failed.Count) { & $add 'warn' $say 'chatqlist, then chatqlog <n> for why, chatqrun <n> to try again' }
        else { & $add 'ok' $say $null }
    }

    # skipped where no extension folder is installed
    & $try 'the VS Code extension' {
        $vers = @(Get-ChatExtensionInstalled | ForEach-Object { if ((Split-Path $_ -Leaf) -match '-(\d+\.\d+\.\d+)(?:-|$)') { $Matches[1] } })
        if (-not $vers) { return }
        $newest = $vers[0]
        foreach ($v in $vers) { if ((Compare-ChatVersion $v $newest) -eq 1) { $newest = $v } }
        if ($newest -eq $script:ChatVersion) { & $add 'ok' "the VS Code extension is $newest, the same as these scripts" $null }
        else { & $add 'warn' "the VS Code extension is $newest but these scripts are $script:ChatVersion" 'reload VS Code, or run chatinstall from the newer copy' }
    }

    return $out.ToArray()
}

function Write-ChatCliReport {
    # chatinstall's lines for the CLIs chatq runs: each one found, its version
    # and where it came from - PATH, the VS Code extension's copy, or an
    # override - since which of two codex installs runs the jobs is otherwise
    # invisible. A PATH one older than the extension's gets a warning
    # (Get-ChatqCliReport). The queue half needs a CLI to resume chats with;
    # finding and deleting do not, so none at all is a warning, not a stop.
    $found = @(foreach ($p in 'claude', 'codex', 'antigravity', 'copilotcli') { Get-ChatqCliReport $p }) | Where-Object { $_.Path }
    if (-not $found) {
        Write-Host '    no claude, codex, agy or copilot CLI found - chatq needs one, or CHATQ_CLAUDE / CHATQ_CODEX / CHATQ_ANTIGRAVITY / CHATQ_COPILOTCLI' -ForegroundColor Yellow
        return
    }
    foreach ($r in $found) {
        Write-Host "    $($r.Say)" -ForegroundColor DarkGray
        Write-Host "      $($r.Path)" -ForegroundColor DarkGray
        if ($r.Warn) { Write-Host "    $($r.Warn)" -ForegroundColor Yellow }
    }
}

function Restart-ChatBackground {
    # A watcher already running is still the old code. It hands over to one
    # running this copy after its current job - never in the middle of one;
    # with N jobs side by side (state.json's slots), after the jobs it is
    # running.
    if (Test-ChatqWatcherAlive) {
        Save-ChatqText $script:ChatqRestartPath 'restart'
        Write-Host "    the running watcher switches to this copy after $(if ((Get-ChatqSlots) -gt 1) { 'the jobs it is running' } else { 'its current job' })" -ForegroundColor DarkGray
    }
    # the overlay has no job to finish: it starts again on this copy now
    if (Test-ChatOverlayAlive) {
        Send-ChatOverlayCommand 'restart'
        Write-Host '    the overlay restarts on this copy' -ForegroundColor DarkGray
    }
}

function Get-ChatDefaultRoot {
    # The tool folder the extension and install.ps1 take when none is set:
    # ~/Tools/Chat-Session-Agent-Mk5, unless it does not exist and the one
    # from before 0.11.11 holds the tool - its data/ or a loader - so an
    # update never leaves the queue and settings behind. extension.js
    # defaultFolder and install.ps1 decide the same.
    param([string]$UserHome)
    $tools = Join-Path $UserHome 'Tools'
    $now = Join-Path $tools 'Chat-Session-Agent-Mk5'
    $was = Join-Path $tools $script:ChatFolderBefore
    if ([System.IO.Directory]::Exists($now)) { return $now }
    foreach ($in in 'data', $script:ChatLoaderBefore, 'Chat-Session-Agent-Mk5.ps1') {
        if ([System.IO.Directory]::Exists((Join-Path $was $in)) -or [System.IO.File]::Exists((Join-Path $was $in))) { return $was }
    }
    return $now
}

# Deferred: DEFERRED.md "A profile line in its own words"
function Test-ChatProfileLine {
    # $true when $PROFILE already loads this copy, the way chatinstall finds
    # its own line. The VS Code extension asks before it adds one, and needs
    # to ask nothing where the line is there already.
    # a host with no $PROFILE at all has no line, and Test-Path would throw
    $me = $script:ChatScriptPath
    if (-not $me -or -not $PROFILE -or -not (Test-Path -LiteralPath $PROFILE)) { return $false }
    # A line naming the old loader beside this one loads this copy too,
    # through its stand-in: the extension then runs chatinstall, as on any
    # update where the line is there, which rewrites it to this name
    $was = Join-Path $script:ChatRoot $script:ChatLoaderBefore
    return [bool](@(Get-Content -LiteralPath $PROFILE) | Where-Object {
            $_ -match $script:ChatProfilePattern -and ($_.IndexOf($me, [StringComparison]::OrdinalIgnoreCase) -ge 0 -or
                $_.IndexOf($was, [StringComparison]::OrdinalIgnoreCase) -ge 0) })
}

function Get-ChatExtensionInstalled {
    # The VS Code extension's folders still installed, as full paths: this
    # ID's and the one before 0.11.20 (extension/setup.js RENAMED_FROM),
    # each <id>-<version>[-<platform>], in every editor's extensions folder
    # Find-ChatqBundledExe looks in. Either one's next window puts the
    # scripts back in the tool folder and starts the overlay. A folder VS
    # Code has uninstalled stays until its next start, named in .obsolete
    # meanwhile, and one it is deleting ends .vsctmp: neither counts.
    $homeDir = if ($script:ChatqExtHomeSeam) { $script:ChatqExtHomeSeam } else { $HOME }
    foreach ($root in '.vscode', '.vscode-insiders', '.cursor', '.windsurf') {
        $ext = Join-Path (Join-Path $homeDir $root) 'extensions'
        if (-not (Test-Path -LiteralPath $ext)) { continue }
        $gone = @{}
        try {
            $o = [System.IO.File]::ReadAllText((Join-Path $ext '.obsolete')) | ConvertFrom-Json
            foreach ($p in $o.PSObject.Properties) { if ($p.Value -eq $true) { $gone[$p.Name] = $true } }
        }
        catch {}
        foreach ($d in @(Get-ChildItem -LiteralPath $ext -Directory -EA SilentlyContinue)) {
            if ($d.Name -match '^redaechan\.(chat-session-agent-mk5|charlie-and-the-chat-factory)-\d' -and $d.Name -notlike '*.vsctmp' -and -not $gone[$d.Name]) { $d.FullName }
        }
    }
}

function Get-ChatUninstallProfiles {
    # The profiles chatuninstall takes the line out of: this shell's $PROFILE,
    # and on Windows the console profile of both Windows PowerShell and
    # PowerShell 7, since setup writes the line into each one it finds
    # (extension/setup.js hosts) and a terminal's chatuninstall would
    # otherwise leave the other edition loading the tool. Both are found
    # beside $PROFILE's own folder, so a $PROFILE elsewhere (the tests' own)
    # names no other.
    if (-not $PROFILE) { return }
    $PROFILE
    if (-not $script:ChatqIsWindows) { return }
    $dir = Split-Path $PROFILE -Parent
    if ((Split-Path $dir -Leaf) -notin 'WindowsPowerShell', 'PowerShell') { return }
    $docs = Split-Path $dir -Parent
    foreach ($ed in 'WindowsPowerShell', 'PowerShell') {
        $p = Join-Path (Join-Path $docs $ed) 'Microsoft.PowerShell_profile.ps1'
        if ($p -ne $PROFILE) { $p }
    }
}

function Remove-ChatStartMenu {
    <#
    The Start menu's Cyberdeck Mk.5, which the overlay made
    (native/overlay/src/startmenu.rs): deleted where it opens this copy, and
    left where it opens another folder's. What remembers it goes too, so a
    chatinstall after this has one again.
    #>
    $made = Get-ChatqNativeFile 'start-menu.json'
    if (-not (Test-Path -LiteralPath $made)) { return }
    $link = Join-Path "$env:APPDATA" 'Microsoft\Windows\Start Menu\Programs\Cyberdeck Mk.5.lnk'
    if (Test-Path -LiteralPath $link) {
        # its words are UTF-16, at an odd offset or an even one
        $raw = [System.IO.File]::ReadAllBytes($link)
        $want = '--start "' + (Join-Path $script:ChatRoot 'data') + '"'
        $mine = @(0, 1 | Where-Object {
                [System.Text.Encoding]::Unicode.GetString($raw, $_, $raw.Length - $_).IndexOf($want, [StringComparison]::OrdinalIgnoreCase) -ge 0
            })
        if ($mine) {
            Remove-Item -LiteralPath $link -Force -EA Stop
            Write-Host '  removed Cyberdeck Mk.5 from the Start menu' -ForegroundColor DarkGray
        }
    }
    Remove-Item -LiteralPath $made -Force -EA SilentlyContinue
}

function chatuninstall {
    <#
    .SYNOPSIS
    Take the chat commands back out of your PowerShell profile.
    .DESCRIPTION
    Drops the dot-source line from $PROFILE, backing it up to $PROFILE.bak first,
    and leaves everything else in that file alone. Matches the old filename too,
    so a profile still carrying a deleteLocalChat line is cleaned as well. On
    Windows it does the same in both Windows PowerShell's and PowerShell 7's
    profile, whichever one you run it from.

    The commands stay defined in the shell you run this from - they are already
    in memory, and nothing can unload them. Close it and they are gone.

    The folder is left on disk by default, data/ and all, since it holds the
    index, the tombstones and any queued prompts. -All deletes it too.

    While the VS Code extension is installed, its next window puts the
    scripts back and starts the overlay again, and this says so: uninstall
    the extension first, or run Chat Manager: Uninstall everything... in
    VS Code, which runs chatuninstall -All and then uninstalls the
    extension. Uninstalling the extension runs a plain chatuninstall by
    itself at VS Code's next start.
    .PARAMETER All
    Also delete the script's own folder, including data/ and every queued
    prompt in it. Refused while data/archive/ holds archived chats, since
    those are the only copy - chatrestore them first, or add -Force. Also
    refused while data/backups/ holds an import-* folder (what Undo import
    needs): move it out, or add -Force.
    .PARAMETER Force
    With -All: delete the archive and the import backups too.
    .EXAMPLE
    chatuninstall
    .EXAMPLE
    chatuninstall -All
    #>
    [CmdletBinding()]
    # -ByExtension: run by the VS Code extension itself (Chat Manager:
    # Uninstall everything..., and its uninstall hook, extension/uninstall.js),
    # which needs no word that it is still installed. Hidden: not for typing.
    # -Preflight: only the refusals below, then 'preflight ok', changing
    # nothing - the extension asks before it takes any other PowerShell's
    # profile line out.
    param([switch]$All, [switch]$Force, [Parameter(DontShow)][switch]$ByExtension, [Parameter(DontShow)][switch]$Preflight)
    Set-StrictMode -Off
    $kept = @(Get-ChatArchive | Where-Object { $_.Dir })
    if ($All -and $kept -and -not $Force) {
        Write-Host "  $($kept.Count) archived chat$(if ($kept.Count -ne 1) { 's are' } else { ' is' }) in data/archive/ - the only copy there is" -ForegroundColor Yellow
        Write-Host '  chatrestore brings them back; chatuninstall -All -Force deletes them with the rest' -ForegroundColor DarkGray
        return
    }
    # what Undo import needs (Maintenance, data/backups/import-<stamp>/) is
    # only a copy, but the only one: counted as the archive is, -Force too.
    # So is the chat history mirror (data/backups/history/, Maintenance's Back
    # up now), the only copy of a chat Claude has since deleted: any file in
    # it holds the refusal (memory and leftovers are copies too), but not its
    # manifest or its lock; its transcripts are what is counted. A mirror the
    # user sent to another folder is not in here and is not touched.
    $backupsDir = Join-Path (Join-Path $script:ChatRoot 'data') 'backups'
    $imports = @(Get-ChildItem -LiteralPath $backupsDir -Directory -Filter 'import-*' -EA SilentlyContinue)
    $mirrorFiles = @(Get-ChildItem -LiteralPath (Join-Path $backupsDir 'history') -Recurse -File -Force -EA SilentlyContinue | Where-Object { $_.Name -notin 'backup.json', 'backup.json.bad', '.backup.lock' })
    $mirror = @($mirrorFiles | Where-Object { $_.Extension -eq '.jsonl' })
    $mirrorN = if ($mirror) { $mirror.Count } elseif ($mirrorFiles) { 1 } else { 0 }
    if ($All -and ($imports -or $mirrorFiles) -and -not $Force) {
        $what = @()
        if ($mirror) { $what += "$($mirror.Count) chat backup$(if ($mirror.Count -ne 1) { 's' })" }
        elseif ($mirrorFiles) { $what += '1 chat history backup with no transcript in it' }
        if ($imports) { $what += "$($imports.Count) import backup$(if ($imports.Count -ne 1) { 's' })" }
        $why = if (-not $imports) { 'the copy of chats Claude may have deleted' } elseif (-not $mirrorN) { 'what Undo import needs' } else { 'chat copies and what Undo import needs' }
        Write-Host "  $($what -join ' and ') $(if ($mirrorN + $imports.Count -ne 1) { 'are' } else { 'is' }) in data/backups/ - $why" -ForegroundColor Yellow
        Write-Host '  move them out, or chatuninstall -All -Force deletes them with the rest' -ForegroundColor DarkGray
        return
    }
    # the question hook (src/ask.ps1) runs a file in this folder from every
    # Claude Code chat: removed before the folder can go, and -All stops
    # when it cannot be - never a launcher deleted from under a live plugin
    $ask = Get-ChatqAskConfig
    # the plugin's folder stays until the plugin is gone, whatever ask.on says:
    # an -Ask off whose uninstall failed leaves it, and the plugin with it
    $plugged = Test-Path -LiteralPath (Get-ChatqAskPluginDir)
    # the token saver's hook is in the same plugin (docs/maintenance-spec.md 8.4,
    # D23): when it is on, the words name the plugin, not the question hook
    $plugWant = Get-ChatqPluginWant
    $saverOn = [bool]$plugWant.Saver
    # approvals in the user's own chats are in it too (native/SPEC.md 5.5.9)
    $permitsOn = [bool]$plugWant.Permits
    $hookName = if ($saverOn -or $permitsOn) { 'the Claude Code plugin chatq-ask' } else { 'the question hook' }
    $offs = @('chatnotify -Ask off'; if ($permitsOn) { 'chatnotify -PermitChats off' })
    $hookOff = $offs -join ' and '
    if ($saverOn) { $hookOff = "$($offs -join ', ') and Token saver Off in Settings > Setup view" }
    if (($ask.On -or $plugged) -and $All) {
        if ($ask.Manual -and $ask.On) {
            Write-Host '  take the PermissionRequest hook naming ask-hook.ps1 out of your Claude settings first - it runs a file in this folder' -ForegroundColor Yellow
            return
        }
        # -Preflight removes nothing: the extension's -All after it does. It
        # refuses only where that removal cannot run at all - no claude to
        # run it with (Invoke-ChatqAskCli) - so a -All refused for it has
        # not already cost another PowerShell its profile line
        if ($Preflight) {
            if (-not $script:ChatqAskCliSeam -and -not (Find-ChatqExe 'claude')) {
                Write-Host "  $hookName could not be removed (claude is not on PATH) - nothing deleted; $hookOff, then chatuninstall -All again" -ForegroundColor Yellow
                return
            }
        }
        else {
            $un = Uninstall-ChatqAskHook
            if (-not $un.Ok) {
                Write-Host "  $hookName could not be removed ($($un.Say)) - nothing deleted; $hookOff, then chatuninstall -All again" -ForegroundColor Yellow
                return
            }
            $with = @(if ($saverOn) { 'the token saver hook' }; if ($permitsOn) { 'the approval hook' }) -join ' and '
            Write-Host $(if ($with) { "  removed the Claude Code plugin chatq-ask, $with with it" } else { '  removed the question hook (the Claude Code plugin chatq-ask)' }) -ForegroundColor DarkGray
        }
    }
    elseif ($ask.On) { Write-Host '  the question hook stays - chatnotify -Ask off removes it' -ForegroundColor DarkGray }
    if ($permitsOn -and -not $All) { Write-Host '  approvals in your own chats stay - chatnotify -PermitChats off removes them' -ForegroundColor DarkGray }
    if ($saverOn -and -not $All) { Write-Host '  the token saver stays - turn it Off in Settings > Setup view to remove it' -ForegroundColor DarkGray }
    # approvals in Codex's and Copilot CLI's chats: a hook in their own files
    if (-not $Preflight) {
        foreach ($cli in 'codex', 'copilotcli') {
            $name = Get-ChatqPermitCliName $cli
            if ($All) {
                $un = Set-ChatqPermitCliHook $cli
                if (-not $un.Ok) { Write-Host "  chatq's hook for $name may remain, doing nothing - $($un.Why)" -ForegroundColor Yellow }
                elseif ($un.Changed) { Write-Host "  removed chatq's hook from $($un.Path)" -ForegroundColor DarkGray }
            }
            elseif (@(Get-ChatqPermitChatsIn) -contains $cli) { Write-Host "  approvals in $name chats stay - chatnotify -PermitIn none removes them" -ForegroundColor DarkGray }
        }
    }
    if ($Preflight) { Write-Output 'preflight ok'; return }

    # a live watcher outlasts the file it was started for, so stop it first -
    # the ghost watch in this shell, and chatq's background one
    Stop-ChatGhostWatch
    $pending = @(Get-ChatqJobs | Where-Object { $_.state -in 'queued', 'running' })
    if ($pending) {
        Write-Host "  $($pending.Count) job$(if ($pending.Count -ne 1) { 's' }) still queued - they will not be sent" -ForegroundColor Yellow
    }
    if (Test-ChatqWatcherAlive) {
        Save-ChatqText $script:ChatqStopPath 'stop'
        # chatqd lets go of data/watcher.lock as it exits, after every run it holds has ended and
        # finished (up to 25 s of exit waits for each run), so the
        # lock is what is waited on, not a fixed 10 s: -All would delete data/ under post-runs still
        # writing to it. A watcher still there after 10 minutes is hung, and nothing is deleted.
        $until = (Get-Date).AddMinutes(10)
        while ((Test-ChatqWatcherAlive) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 250 }
        if (Test-ChatqWatcherAlive) {
            Write-Host "  the watcher is still running 10 minutes after the stop$(if ($All) { ' - nothing deleted' })" -ForegroundColor Yellow
            if ($All) { return }
        }
        else { Write-Host '  stopped the watcher' -ForegroundColor DarkGray }
    }
    # and the overlay, whose open lock file would keep -All from deleting data/
    if ((Test-ChatOverlayAlive) -and (Stop-ChatOverlay)) { Write-Host '  stopped the overlay' -ForegroundColor DarkGray }
    # The overlay keeps every stop as a close by hand, held until the next
    # sign-in (the Rust host does, as the WPF panel did). An uninstall is no such close: a
    # chatinstall after it, in this same sign-in, would leave every new
    # shell and VS Code window saying off with nothing to say why.
    try { Clear-ChatOverlayClosed } catch {}
    try { Remove-ChatStartMenu } catch { Write-Host "  Cyberdeck Mk.5 stays in the Start menu - $($_.Exception.Message)" -ForegroundColor Yellow }

    $removed = 0
    foreach ($prof in @(Get-ChatUninstallProfiles)) {
        $lines = if (Test-Path -LiteralPath $prof) { @(Get-Content -LiteralPath $prof) } else { @() }
        $mine = @($lines | Where-Object { $_ -match $script:ChatProfilePattern })
        if (-not $mine.Count) { continue }
        Copy-Item -LiteralPath $prof -Destination "$prof.bak" -Force
        Set-Content -LiteralPath $prof -Encoding UTF8 -Value `
        @($lines | Where-Object { $_ -notmatch $script:ChatProfilePattern })
        Write-Host "  removed $($mine.Count) line$(if ($mine.Count -ne 1) { 's' }) from the profile" -ForegroundColor Green
        Write-Host "    $prof" -ForegroundColor DarkGray
        Write-Host "    backup: $prof.bak" -ForegroundColor DarkGray
        $removed++
    }
    if (-not $removed) {
        Write-Host '  nothing in the profile to remove' -ForegroundColor DarkGray
    }

    $here = if ($script:ChatScriptPath) { $script:ChatRoot } else { $null }
    if ($All) {
        if (-not $here) {
            Write-Host '  cannot tell where this file is - delete the folder by hand' -ForegroundColor Yellow
        }
        else {
            # the .ps1 is not held open once dot-sourced, so it can delete itself
            Remove-Item -LiteralPath $here -Recurse -Force -EA SilentlyContinue
            $gone = -not (Test-Path -LiteralPath $here)
            Write-Host "  $(if ($gone) { 'deleted' } else { 'COULD NOT DELETE' })  $here" -ForegroundColor $(if ($gone) { 'Green' } else { 'Yellow' })
            if (-not $gone) { Write-Host '    something in it is open elsewhere' -ForegroundColor DarkGray }
        }
    }
    elseif ($here) {
        Write-Host "  the folder is still there - delete it when you want to:" -ForegroundColor DarkGray
        Write-Host "      Remove-Item -LiteralPath `"$here`" -Recurse -Force" -ForegroundColor Cyan
    }

    # the extension's next window would undo this (Get-ChatExtensionInstalled)
    if (-not $ByExtension) {
        $vs = @(Get-ChatExtensionInstalled)
        if ($vs) {
            $what = if ($All) { 'puts the scripts back and starts the overlay again' } else { 'starts the overlay again' }
            Write-Host "  the VS Code extension is still installed - its next window $what" -ForegroundColor Yellow
            Write-Host '  in VS Code, run Chat Manager: Uninstall everything... instead, or uninstall the extension first' -ForegroundColor Yellow
            foreach ($d in $vs) { Write-Host "    $d" -ForegroundColor DarkGray }
        }
    }

    Write-Host '  these commands stay in this shell until you close it' -ForegroundColor DarkGray
}

function chat {
    <#
    .SYNOPSIS
    Cheat sheet for the chat commands. Type chat<Tab> to cycle through them.
    #>
    Set-StrictMode -Off
    Write-Host ''
    Write-Host '  find and delete' -ForegroundColor DarkGray
    Write-Host '  chatfind "text"        find chats by title or message' -ForegroundColor Cyan
    Write-Host '  chatdigest [-Since 12h]  what each chat did since then, in one screen' -ForegroundColor Cyan
    Write-Host '  chatchanges ["title"] [-Turns 5]  the files each turn of a chat changed' -ForegroundColor Cyan
    Write-Host '  chatusage [-Days 7] [-ByProject]  tokens and turns per day, from the transcripts' -ForegroundColor Cyan
    Write-Host '  chatcache [-AllProjects]  which chats'' prompt cache is still warm, and for how long' -ForegroundColor Cyan
    Write-Host '  chatrm <id> | "title"  delete a chat' -ForegroundColor Cyan
    Write-Host '  chatarchive ...        put it away instead; chatrestore brings it back' -ForegroundColor Cyan
    Write-Host '  chatarchive -OlderThan 25   archive chats before Claude Code''s 30-day cleanup' -ForegroundColor Cyan
    Write-Host '  chatclean              delete ghost chats, list hidden ones again' -ForegroundColor Cyan
    Write-Host '  chatproviders          which tools were found, and where' -ForegroundColor Cyan
    Write-Host '  chatindex              rebuild the tab-completion index' -ForegroundColor Cyan
    Write-Host ''
    Write-Host '  queue prompts for when the usage limit resets' -ForegroundColor DarkGray
    Write-Host '  chatq "title" [-Prompt s]  queue a prompt for that chat' -ForegroundColor Cyan
    Write-Host '  chatq "title" -Prompt s -Every 2h|daily 09:00|weekdays 09:00  repeat it on a schedule' -ForegroundColor Cyan
    Write-Host '  chatq "title" -Prompt s -WhenSpare [30]  run it only in the 5h window''s last minutes, if quota is left' -ForegroundColor Cyan
    Write-Host '  chatq -Checkpoint 90|off  near the usage limit, chats at work write a handoff note the continue quotes' -ForegroundColor Cyan
    Write-Host '  chatprompts [-Save n t]  saved prompts; chatq "title" -Use n sends one' -ForegroundColor Cyan
    Write-Host '  chatqlist [-Board]     what is queued, when it sends, what ran' -ForegroundColor Cyan
    Write-Host '  chatq -New "folder" -Worktree [-Prompt s]  a new chat on a branch of its own, in a worktree beside the repo' -ForegroundColor Cyan
    Write-Host '  chatqrm / chatqrun     drop a job / requeue one, or -Now' -ForegroundColor Cyan
    Write-Host '  chatqrm -Worktrees     remove the clean worktrees of finished jobs' -ForegroundColor Cyan
    Write-Host '  chatqlog / chatnotify  what a run did / phone alerts' -ForegroundColor Cyan
    Write-Host '  chatnotify -Setup      phone alerts and replies from the phone, in a window' -ForegroundColor Cyan
    Write-Host '  chatnotify -Pair -Qr   pair the phone by its camera: a QR code in this console' -ForegroundColor Cyan
    Write-Host ''
    Write-Host '  see what is running' -ForegroundColor DarkGray
    Write-Host '  chatrun "cmd" [-Name n]  a long command that outlives the chat; chatruns lists, -Wait n / -Stop n (not chatqrun, which starts the queue)' -ForegroundColor Cyan
    Write-Host '  cyberdeck                  every open chat and live usage, always on top' -ForegroundColor Cyan
    Write-Host '  cyberdeck -Print           the same, once, in this console' -ForegroundColor Cyan
    Write-Host '  cyberdeck -Theme           dark, light, system or vscode; -Opacity 85' -ForegroundColor Cyan
    Write-Host '  cyberdeck -Rows            1 to 30 chats shown' -ForegroundColor Cyan
    Write-Host '  cyberdeck -UsageView       lines, or bars with reset countdowns (macOS, -Print)' -ForegroundColor Cyan
    Write-Host '  cyberdeck -Compact         on: no prompt lines (macOS, -Print); -ChipDelay 400 ms' -ForegroundColor Cyan
    Write-Host '  cyberdeck -Recent          0 to 20 chats not open listed under them' -ForegroundColor Cyan
    Write-Host '  cyberdeck -ServiceStatus on|off  a badge when Claude Code or Codex is down on its status page' -ForegroundColor Cyan
    Write-Host '  chatconsole            write, queue and continue chats in a window' -ForegroundColor Cyan
    Write-Host ''
    Write-Host '  chatinstall            load these in every new shell (once)' -ForegroundColor DarkGray
    Write-Host '  chatuninstall [-All]   undo that; -All removes the folder too' -ForegroundColor DarkGray
    Write-Host '  chatdoctor             check the install: what is wrong and how to fix it' -ForegroundColor DarkGray
    Write-Host ''
    Write-Host '  Tab fills in the argument: type any part of a title, no quotes needed'
    Write-Host '  -Provider claude|copilot|codex|gemini|antigravity|copilotcli   -Deep   -All   -AllProjects   -Force'
    Write-Host '  Get-Help chatfind -Full           full help, examples and notes'
    Write-Host ''
    $stamp = Get-ChatBuildStamp
    Write-Host "  Cyberdeck Mk.5 $script:ChatVersion$(if ($stamp) { " ($stamp)" })" -ForegroundColor DarkGray
    Write-Host "  $script:ChatScriptPath" -ForegroundColor DarkGray
    Write-Host ''
}

# the aliases, in shell.ps1: a lazy shell sets them before the tool loads
Set-ChatShellAliases

Register-ArgumentCompleter -CommandName chatfind, chatdigest, chatrm, chatarchive, chatindex -ParameterName Provider -ScriptBlock {
    param($cmd, $param, $word)
    @('claude', 'copilot', 'codex', 'gemini', 'antigravity', 'copilotcli') | Where-Object { $_ -like "$word*" } | ForEach-Object {
        [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_)
    }
}

function Get-ChatCells {
    # width in console cells, not characters: Hangul and CJK draw two cells
    # each, so String.Length leaves a column of Korean titles ragged
    param([string]$Text)
    $n = 0
    foreach ($c in $Text.ToCharArray()) {
        $u = [int]$c
        if (($u -ge 0x1100 -and $u -le 0x115F) -or ($u -ge 0x2E80 -and $u -le 0x303E) -or
            ($u -ge 0x3041 -and $u -le 0x33FF) -or ($u -ge 0x3400 -and $u -le 0x4DBF) -or
            ($u -ge 0x4E00 -and $u -le 0x9FFF) -or ($u -ge 0xA000 -and $u -le 0xA4CF) -or
            ($u -ge 0xAC00 -and $u -le 0xD7A3) -or ($u -ge 0xF900 -and $u -le 0xFAFF) -or
            ($u -ge 0xFE30 -and $u -le 0xFE6F) -or ($u -ge 0xFF00 -and $u -le 0xFF60) -or
            ($u -ge 0xFFE0 -and $u -le 0xFFE6)) { $n += 2 } else { $n++ }
    }
    return $n
}

function Format-ChatCell {
    # clip to exactly $Cells console cells, padding short text out to the same
    # unless -NoPad, which callers use when they are joining pieces themselves
    param([string]$Text, [int]$Cells, [switch]$NoPad)
    # a narrow terminal can hand in zero or less, and ' ' * -1 throws
    if ($Cells -le 0) { return '' }
    $w = Get-ChatCells $Text
    if ($w -le $Cells) {
        if ($NoPad) { return $Text }
        return $Text + (' ' * ($Cells - $w))
    }
    # three ASCII dots, not U+2026: the ellipsis and the middle dot draw two
    # cells wide in a CP949 console, which throws off every in-place redraw
    if ($Cells -le 3) { return '.' * $Cells }
    # one character at a time rather than re-measuring a growing prefix
    $len = 0
    $used = 0
    while ($len -lt $Text.Length) {
        $cw = Get-ChatCells $Text.Substring($len, 1)
        if ($used + $cw -gt $Cells - 3) { break }
        $used += $cw
        $len++
    }
    $out = $Text.Substring(0, $len) + '...'
    if ($NoPad) { return $out }
    return $out + (' ' * [Math]::Max(0, $Cells - $used - 3))
}

function Get-ChatSyntaxColor {
    # PSReadLine's own colours, read from the live options rather than guessed,
    # so the walked line is painted exactly like the line Tab writes into the
    # buffer - and follows the user's theme if they changed it
    if ($script:ChatColors) { return $script:ChatColors }
    $esc = [char]27
    $c = @{
        Command = "$esc[93m"; String = "$esc[36m"
        Param   = "$esc[90m"; Comment = "$esc[32m"; Reset = "$esc[0m"
    }
    $o = try { Get-PSReadLineOption -EA Stop } catch { $null }
    if ($o) {
        if ($o.CommandColor) { $c.Command = $o.CommandColor }
        if ($o.StringColor) { $c.String = $o.StringColor }
        if ($o.ParameterColor) { $c.Param = $o.ParameterColor }
        if ($o.CommentColor) { $c.Comment = $o.CommentColor }
    }
    $script:ChatColors = $c
    return $c
}

function Format-ChatMenuRow {
    # One menu row: title, owner, age, opening prompt. PSReadLine 2.0 draws no
    # tooltip, so this line is the whole preview. Fixed columns rather than
    # free text - run together, the rows read as one paragraph.
    param($Row, [int]$Extra = 0)
    $when = try {
        Get-ChatAge ([datetime]::Parse($Row.When, [System.Globalization.CultureInfo]::InvariantCulture,
                [System.Globalization.DateTimeStyles]::RoundtripKind))
    }
    catch { '?' }
    $tag = if ($Extra) { "[$Extra chats $when]" } else { "[$($Row.Provider) $when]" }

    $total = [Math]::Max(24, $Host.UI.RawUI.WindowSize.Width - 4)
    $tagCells = 15
    $titleCells = [Math]::Max(12, [Math]::Min(44, [int]($total * 0.42)))
    $rest = $total - $titleCells - $tagCells - 2
    if ($rest -lt 12) {
        # too narrow for an excerpt - give the space back to the title
        $titleCells = [Math]::Max(8, $total - $tagCells - 1)
        $rest = 0
    }

    $text = (Format-ChatCell $Row.Title $titleCells) + ' ' + (Format-ChatCell $tag $tagCells)
    $first = @($Row.First)[0]
    if ($rest -and $first) {
        $text += ' ' + (Format-ChatCell ('> ' + ($first -replace '\s+', ' ')) $rest)
    }
    return $text
}

function Get-ChatCompletionPreview {
    # the multi-line tooltip - shown by Ctrl+Space and PSReadLine 2.2+
    param($Row, [int]$Extra = 0)
    $when = try {
        Get-ChatAge ([datetime]::Parse($Row.When, [System.Globalization.CultureInfo]::InvariantCulture,
                [System.Globalization.DateTimeStyles]::RoundtripKind))
    }
    catch { '?' }
    $lines = @("$($Row.Title)", "$($Row.Provider) / $($Row.Group) / $when")
    if ($Extra) { $lines += "$Extra chats share this title - you pick from a list" }
    $clip = { param($t) if ($t.Length -gt 76) { $t.Substring(0, 76) + '...' } else { $t } }
    foreach ($m in @($Row.First) | Select-Object -First 2) { $lines += '  > ' + (& $clip $m) }
    $tail = @($Row.Last)
    if ($tail -and (@($Row.First) -join "`n") -ne ($tail -join "`n")) {
        $lines += '  ...'
        $lines += '  > ' + (& $clip $tail[-1])
    }
    return ($lines -join "`n")
}

$script:ChatTitleCompleter = {
    # One completer for chatrm, chatarchive, chatfind and chatq. All five parameters, because
    # the last one - the switches already typed - is how -All and -AllProjects
    # reach it; with three, Tab offered what the command then refused to match.
    param($cmd, $param, $word, $ast, $bound)
    Set-StrictMode -Off
    $w = ([string]$word).Trim('"', "'")
    $queue = $cmd -eq 'chatq'
    # chatq 3 means job 3 - a number is not the start of a title
    if ($queue -and $w -match '^\d{1,4}$') { return }
    # chatq -New <folder> <name>: a name for a chat not made yet, not a title
    if ($queue -and $bound -and $bound.ContainsKey('New')) { return }
    $all = $bound -and [bool]$bound['All']
    $wide = $bound -and [bool]$bound['AllProjects']
    # (empty) are abandoned sessions; Hidden ones are subagents, which the
    # search skips without -All, so Tab must not offer them either
    $rows = @(Get-ChatIndex | Where-Object { $_.Title -ne '(empty)' -and ($all -or -not $_.Hidden) })
    # a queued prompt needs a CLI to resume the chat, and VS Code's Copilot
    # Chat has none
    if ($queue) { $rows = @($rows | Where-Object { $_.Provider -in 'claude', 'codex', 'antigravity', 'copilotcli' }) }
    if (-not $rows) {
        # Hand back what was typed, never ''. CompletionText REPLACES the word,
        # so returning '' wiped the argument and left a bare pair of quotes on
        # the line - it read as a broken completer rather than an empty index.
        # Echoing the word leaves the line alone; the hint rides in the tooltip.
        return [System.Management.Automation.CompletionResult]::new(
            $word, 'no index yet - run chatindex', 'ParameterValue',
            'No index yet - run chatindex once (~30s), or any chatfind')
    }

    # hex looks like an id - and ids are never scoped: a whole one is one chat. A
    # title can start with hex letters too ('add', 'cafe'), so no id match
    # falls through to titles rather than completing nothing.
    if ($w -match '^[0-9a-fA-F]{2,}$') {
        $ids = @($rows | Where-Object { $_.Id -like "$w*" })
        if ($ids) {
            return $ids | Sort-Object When -Descending | Select-Object -First 25 | ForEach-Object {
                [System.Management.Automation.CompletionResult]::new(
                    $_.Id, (Format-ChatMenuRow $_), 'ParameterValue',
                    (Get-ChatCompletionPreview $_))
            }
        }
    }

    # titles are scoped like the search is
    $rows = @(Select-ChatInProject $rows -AllProjects:$wide)
    $starts = @($rows | Where-Object { -not $w -or $_.Title.StartsWith($w, [StringComparison]::OrdinalIgnoreCase) })
    if (-not $starts -and $w) {
        $starts = @($rows | Where-Object { $_.Title.IndexOf($w, [StringComparison]::OrdinalIgnoreCase) -ge 0 })
    }
    $starts |
        Group-Object Title | ForEach-Object {
            $newest = ($_.Group | Sort-Object When -Descending)[0]
            $extra = if ($_.Count -gt 1) { $_.Count } else { 0 }
            [pscustomobject]@{
                Title = $_.Name; When = $newest.When
                Label = Format-ChatMenuRow $newest $extra
                Tip   = Get-ChatCompletionPreview $newest $extra
            }
        } |
        Sort-Object When -Descending | Select-Object -First 25 | ForEach-Object {
            # single quotes: titles carry apostrophes, $ and braces that would
            # otherwise be interpreted when the line is run - and every quote
            # PowerShell treats as one is doubled, typographic ones included
            $quoted = "'" + [System.Management.Automation.Language.CodeGeneration]::EscapeSingleQuotedStringContent($_.Title) + "'"
            [System.Management.Automation.CompletionResult]::new($quoted, $_.Label, 'ParameterValue', $_.Tip)
        }
}

# the same titles for all four, under their own parameter names
Register-ArgumentCompleter -CommandName chatrm, chatarchive -ParameterName Target -ScriptBlock $script:ChatTitleCompleter
Register-ArgumentCompleter -CommandName chatfind -ParameterName Text -ScriptBlock $script:ChatTitleCompleter
Register-ArgumentCompleter -CommandName chatq, chatchanges -ParameterName Target -ScriptBlock $script:ChatTitleCompleter

# the saved prompts' names (chatprompts), for chatq -Use and chatprompts -Remove
Register-ArgumentCompleter -CommandName chatq -ParameterName Use -ScriptBlock {
    param($cmd, $param, $word)
    @(Get-ChatqSavedPrompts) | Where-Object { $_.Name -like "$word*" } | Sort-Object Name | ForEach-Object {
        [System.Management.Automation.CompletionResult]::new($_.Name, $_.Name, 'ParameterValue', $_.Name)
    }
}
Register-ArgumentCompleter -CommandName chatprompts -ParameterName Remove -ScriptBlock {
    param($cmd, $param, $word)
    @(Get-ChatqSavedPrompts) | Where-Object { $_.Name -like "$word*" } | Sort-Object Name | ForEach-Object {
        [System.Management.Automation.CompletionResult]::new($_.Name, $_.Name, 'ParameterValue', $_.Name)
    }
}

# ---------------------------- the one-line cycler ----------------------------
# Tab does not open a list, and does not complete the word under the cursor. It
# replaces the whole argument with one chat and describes it on the same line,
# in a trailing comment PowerShell ignores; arrows walk to the next one.
# It has to work this way: a preview pane of our own would have to read the
# arrow keys itself, and inside a key handler PSReadLine's key reader is
# already blocked on the console waiting for them - the two race and the pane
# never gets a keystroke. Rewriting the buffer needs no keyboard at all.

$script:ChatCycle = $null

function Get-ChatCycleRows {
    # candidates for the cycler: ids if it looks like one, else titles,
    # prefix first and only then widening to a contains-match
    param([string]$Filter, [ref]$ById, [switch]$Queue)
    # scoped like the search is: offering a chat from another project that
    # chatrm would then refuse to match is worse than offering nothing. Hidden
    # rows (subagents) too, which the search skips without -All.
    $all = @(Get-ChatIndex | Where-Object { $_.Title -ne '(empty)' -and -not $_.Hidden })
    # chatq can only resume what a CLI can: no Copilot
    if ($Queue) { $all = @($all | Where-Object { $_.Provider -in 'claude', 'codex', 'antigravity', 'copilotcli' }) }
    $all = @(Select-ChatInProject $all)
    if ($Filter -match '^[0-9a-fA-F]{2,}$') {
        $hit = @($all | Where-Object { $_.Id -like "$Filter*" })
        if ($hit) {
            $ById.Value = $true
            return @($hit | Sort-Object When -Descending | Select-Object -First 40)
        }
    }
    $ById.Value = $false
    $rows = @($all | Where-Object { -not $Filter -or $_.Title.StartsWith($Filter, [StringComparison]::OrdinalIgnoreCase) })
    if (-not $rows -and $Filter) {
        $rows = @($all | Where-Object { $_.Title.IndexOf($Filter, [StringComparison]::OrdinalIgnoreCase) -ge 0 })
    }
    # one entry per title - chatrm sorts out duplicates itself, with its own list
    $uniq = $rows | Group-Object Title | ForEach-Object { ($_.Group | Sort-Object When -Descending)[0] }
    return @($uniq | Sort-Object When -Descending | Select-Object -First 40)
}

function Get-ChatRowAge {
    # The cycler runs off the cached index, which is only as fresh as the last
    # chatfind or chatrm - it read 2h for a chat the panel called 32m, because
    # the chat had grown 1.1 MB since the index was written. Only one row is
    # ever on screen, so re-read that one when its file has moved. The walk
    # after Enter needs none of this: Find-ChatSessions syncs first.
    param($Row)
    $when = try {
        [datetime]::Parse($Row.When, [System.Globalization.CultureInfo]::InvariantCulture,
            [System.Globalization.DateTimeStyles]::RoundtripKind)
    }
    catch { $null }
    $f = Get-Item -LiteralPath $Row.Path -EA SilentlyContinue
    if ($f -and ($f.Length -ne $Row.Size -or $f.LastWriteTimeUtc.Ticks -ne $Row.Mtime)) {
        $name = Get-ChatProviderForPath $Row.Path
        $rec = if ($name) { & $script:ChatProviders[$name].Describe $f } else { $null }
        if ($rec) { $when = $rec.When }
    }
    if ($when) { return Get-ChatAge $when }
    return ''
}

function Set-ChatCycleLine {
    # move by $Step through the run and rewrite the whole buffer
    param([int]$Step)
    $c = $script:ChatCycle
    $c.Index = ($c.Index + $Step) % $c.Items.Count
    if ($c.Index -lt 0) { $c.Index += $c.Items.Count }
    $row = $c.Items[$c.Index]

    $pick = if ($c.ById) { $row.Id } else { "'" + $row.Title.Replace("'", "''") + "'" }
    $head = $c.Head + $pick
    # once per chat per run: re-reading a growing transcript costs ~300ms, and
    # arrowing back and forth would pay it again every time
    if (-not $c.Ages.ContainsKey($row.Path)) { $c.Ages[$row.Path] = Get-ChatRowAge $row }
    # the same tail the walk shows, so both look like one another
    $line = $head + (Format-ChatPickTail $c.Ages[$row.Path] ($c.Index + 1) $c.Items.Count)

    $cur = $null; $pos = 0
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$cur, [ref]$pos)
    [Microsoft.PowerShell.PSConsoleReadLine]::Replace(0, $cur.Length, $line)
    # leave the cursor on the chat, not out in the comment
    [Microsoft.PowerShell.PSConsoleReadLine]::SetCursorPosition($head.Length)
    $c.Line = $line
}

function Test-ChatCycling {
    # still on the line we wrote last time?
    param([string]$Line)
    $script:ChatCycle -and $script:ChatCycle.Line -eq $Line
}

function Test-ChatPartialTarget {
    # Is what was typed part of a title rather than all of it? Enter fills the
    # match in instead of running when it is, so the whole title is on screen
    # before anything acts on it. Every uncertain answer is $false: Enter then
    # keeps its ordinary meaning, and chatrm's own confirm still stands behind.
    # chatarchive's line the same: it picks its chats as chatrm does.
    param([string]$Line)
    try {
        $m = [regex]::Match($Line, '^\s*chat(rm|archive)\s+')
        if (-not $m.Success) { return $false }
        $arg = ($Line.Substring($m.Length) -replace $script:ChatTailPattern, '').Trim()
        if (-not $arg) { return $false }
        # a switch means this is not a bare title, and -Force is a decision
        # already made - neither should have Enter quietly do something else
        if ($arg -match '(^|\s)-\w') { return $false }
        $arg = $arg.Trim("'", '"').Trim()
        if (-not $arg) { return $false }
        # an id runs as typed - chatrm asks itself where part of one names
        # several - and is never scoped to a project
        if ($arg -match '^[0-9a-fA-F]{6,}(-[0-9a-fA-F-]*)?$') { return $false }
        if (-not (Test-Path -LiteralPath $script:ChatIndexPath)) { return $false }

        $rows = @(Select-ChatInProject @(Get-ChatIndex | Where-Object { $_.Title -ne '(empty)' -and -not $_.Hidden }))
        if (-not $rows) { return $false }
        # a title typed in full is a decision, however many others contain it
        foreach ($r in $rows) {
            if ($r.Title.Equals($arg, [StringComparison]::OrdinalIgnoreCase)) { return $false }
        }
        foreach ($r in $rows) {
            if ($r.Title.IndexOf($arg, [StringComparison]::OrdinalIgnoreCase) -ge 0) { return $true }
        }
        return $false
    }
    catch { return $false }
}

function Start-ChatCycle {
    # begin a run from whatever has been typed after the command
    param([string]$Line)
    $m = [regex]::Match($Line, '^\s*chat(rm|archive|find|q)\s+')
    if (-not $m.Success) { return $false }
    $queue = $m.Groups[1].Value -eq 'q'
    $arg = $Line.Substring($m.Length)
    # everything after the command is the filter, spaces and quotes included - a
    # quote the user opened is dropped here and Set-ChatCycleLine puts single
    # ones back, so typing one neither helps the match nor breaks it
    $arg = ($arg -replace $script:ChatTailPattern, '').Trim().Trim("'", '"').Trim()
    if ($arg.StartsWith('-')) { return $false }        # a parameter, not a title
    # chatq 3 is job 3, and chatq 'title' -Prompt ... is past the title already
    if ($queue -and ($arg -match '^\d{1,4}$' -or $arg -match '\s-\w')) { return $false }
    $byId = $false
    # an absent index is not the same as no match, and silence made the two look
    # identical - the caller says so rather than leaving Tab looking broken
    if (-not (Test-Path -LiteralPath $script:ChatIndexPath)) {
        $script:ChatNoIndex = $true
        return $false
    }
    $script:ChatNoIndex = $false
    $rows = @(Get-ChatCycleRows $arg ([ref]$byId) -Queue:$queue)
    if (-not $rows) { return $false }
    $script:ChatCycle = @{
        Head  = $Line.Substring(0, $m.Length)
        Items = $rows
        Index = -1
        ById  = $byId
        Line  = ''
        Ages  = @{}
    }
    Set-ChatCycleLine 1
    return $true
}

# Each key's handler: bound in shell.ps1 (Register-ChatKeyHandlers), which
# hands every key to the function for it here once the tool has loaded.
# Functions, not the bodies of the bindings, so a shell that bound its keys
# before the tool was here reaches them all the same.

function Invoke-ChatTabKey {
    Set-StrictMode -Off
    $line = $null; $pos = 0
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$pos)
    if (Test-ChatCycling $line) { Set-ChatCycleLine 1; return }
    $script:ChatCycle = $null
    if (-not (Start-ChatCycle $line)) {
        # No index at all is worth saying out loud. Falling through to
        # TabCompleteNext here is what put a bare '' on the line and made
        # an empty index look like a broken completer.
        if ($script:ChatNoIndex) {
            try {
                [Microsoft.PowerShell.PSConsoleReadLine]::AddToHistory($null)
            }
            catch {}
            Write-Host ''
            Write-Host '  no index yet - run chatindex once (~30s)' -ForegroundColor Yellow
            # redraw, or the line is left sitting under what was printed
            try { [Microsoft.PowerShell.PSConsoleReadLine]::InvokePrompt() } catch {}
            return
        }
        [Microsoft.PowerShell.PSConsoleReadLine]::TabCompleteNext()
    }
}

function Invoke-ChatShiftTabKey {
    Set-StrictMode -Off
    $line = $null; $pos = 0
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$pos)
    if (Test-ChatCycling $line) { Set-ChatCycleLine -1; return }
    [Microsoft.PowerShell.PSConsoleReadLine]::TabCompletePrevious()
}

function Invoke-ChatDownArrowKey {
    Set-StrictMode -Off
    $line = $null; $pos = 0
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$pos)
    if (Test-ChatCycling $line) { Set-ChatCycleLine 1; return }
    Invoke-ChatPSReadLine $script:ChatArrowWas['DownArrow'] 'NextHistory'
}

function Invoke-ChatUpArrowKey {
    Set-StrictMode -Off
    $line = $null; $pos = 0
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$pos)
    if (Test-ChatCycling $line) { Set-ChatCycleLine -1; return }
    Invoke-ChatPSReadLine $script:ChatArrowWas['UpArrow'] 'PreviousHistory'
}

function Get-ChatQuotedUrlLine {
    # chatnotify with Join's push URL pasted bare: PowerShell reads its
    # first & as "run in the background" before chatnotify is called, so
    # no parameter can take it. Enter quotes such a URL first. Only a token
    # standing alone - not one already in quotes - and only on chatnotify's
    # own lines.
    param([string]$Line)
    if ($Line -notmatch '^\s*chatq?notify\s') { return $Line }
    [regex]::Replace($Line, '(?<=\s)https?://[^\s''"]*&[^\s''"]*(?=\s|$)', { param($m) "'" + $m.Value + "'" })
}

function Invoke-ChatEnterKey {
    Set-StrictMode -Off
    $line = $null; $pos = 0
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$pos)
    try {
        $quoted = Get-ChatQuotedUrlLine $line
        if ($quoted -ne $line) {
            [Microsoft.PowerShell.PSConsoleReadLine]::Replace(0, $line.Length, $quoted)
            $line = $quoted
        }
    }
    catch {}
    # not only while cycling: the tail survives an edit, and left on the
    # line "(5d)" would be run as an expression rather than ignored
    if ($line -match '^\s*chat(rm|archive|find|q)\s') {
        $clean = $line -replace $script:ChatTailPattern, ''
        # chatq goes on past the title (-Prompt ...). The cursor is left
        # before the tail, but text typed after it would put -Prompt in
        # the comment and leave "(5d)" mid-line to be run
        if ($clean -match '^\s*chatq\s') { $clean = $clean -replace $script:ChatMidTailPattern, '' }
        if ($clean -ne $line) {
            [Microsoft.PowerShell.PSConsoleReadLine]::Replace(0, $line.Length, $clean)
            $line = $clean
        }
        $script:ChatCycle = $null

        # chatrm and chatarchive only, and only when the argument is part of a title
        # rather than all of it: fill the title in the way Tab would and
        # hold the line, so the whole thing is on screen before Enter
        # can act on it. chatfind is a search and deletes nothing, so it
        # runs as typed.
        # never let this break Enter: a throw inside a key handler makes
        # the key unusable, which would be far worse than the eager
        # delete it exists to prevent
        try {
            if ($line -match '^\s*chat(rm|archive)\s' -and (Test-ChatPartialTarget $line)) {
                if (Start-ChatCycle $line) { return }
            }
        }
        catch {}
    }
    [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
}

# A lazy shell bound them as it opened, and the load that brings these here
# leaves them bound. Asked of the session, not Get-Variable: that files a
# name it does not find in $Error, every load of every shell.
if (-not $ExecutionContext.SessionState.PSVariable.GetValue('global:ChatShellLazy')) { Register-ChatKeyHandlers }

#endregion
