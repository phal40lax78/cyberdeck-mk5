# Cyberdeck Mk.5, src/discoverability.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

# The tool's folders and system, set as this part loads: the two parts after
# shell.ps1 read them. This file stays pure ASCII: Windows PowerShell 5.1 reads
# a .ps1 without a BOM in the ANSI code page - 949 on a Korean machine - so a
# literal middle dot or Hangul in a string is mangled before a line of it runs.
$script:ChatClaudeHome = if ($env:CLAUDE_CONFIG_DIR) { $env:CLAUDE_CONFIG_DIR } else { Join-Path $HOME '.claude' }
$script:ChatCodexHome = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $HOME '.codex' }
# $IsMacOS exists only on pwsh 6+. On 5.1 it is undefined, and under StrictMode
# reading an undefined variable throws outright rather than yielding $false -
# this file is dot-sourced into whatever session the user already has, so it
# cannot assume strict mode is off. Get-Variable answers without touching it.
$script:ChatIsMac = [bool](Get-Variable -Name IsMacOS -ValueOnly -EA SilentlyContinue)
$script:ChatqIsWindows = [System.Environment]::OSVersion.Platform -eq 'Win32NT'
# the bin/ folder's name, not the compiled triple: both slices of the Mac's
# universal binary say universal-apple-darwin. None on Linux: no program of
# this tool runs there.
$script:ChatqNativeTarget = if ($script:ChatqIsWindows) { 'x86_64-pc-windows-msvc' } elseif ($script:ChatIsMac) { 'universal-apple-darwin' } else { $null }
$script:ChatIndexPath = Join-Path (Join-Path $script:ChatRoot 'data') 'chat-index.csv'
$script:ChatTombPath = Join-Path (Join-Path $script:ChatRoot 'data') 'rewritten.txt'
$script:ChatqScriptPath = $script:ChatScriptPath
$script:ChatqDot = [string][char]0x00B7
$script:ChatqSpareDefault = 30       # minutes, what -WhenSpare alone means
# tests: where the VS Code extensions are looked for in place of $HOME, which
# a test cannot move
$script:ChatqExtHomeSeam = $null
$script:ChatGhostWatcher = $null
$script:ChatNoIndex = $false
# kept across a second load: Get-ChatArrowWas needs what the first recorded
$script:ChatArrowWas = $ExecutionContext.SessionState.PSVariable.GetValue('ChatArrowWas')
if ($script:ChatArrowWas -isnot [hashtable]) { $script:ChatArrowWas = @{} }
# set by the tests: a FileSystemWatcher event firing between their statements
# would delete fixtures out from under them
$script:ChatNoGhostWatch = $false

#region discoverability -------------------------------------------------------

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
        Set-ChatProfileText $PROFILE ". `"$me`""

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

    # The rest is chatq-cli's (`install-finish`, cmd/install.rs): the version
    # line, the index for Tab, the CLIs found, and what runs moved onto this
    # copy. The line above is in whether or not the exe starts.
    $exe = Get-ChatCliPath
    $said = if ([System.IO.File]::Exists($exe)) { Test-ChatCliStart $exe } else { @{ Version = ''; Why = 'it is not there' } }
    if ($said.Version) { Invoke-ChatCli install-finish @{ NoRestart = [bool]$NoRestart } }
    else {
        Write-Host "    chatq-cli does not run, so there is no index for Tab and nothing was restarted - run chatdoctor" -ForegroundColor Yellow
        Write-Host "      ${exe}: $($said.Why)" -ForegroundColor DarkGray
    }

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
    $cli = $checks | Where-Object { $null -ne $_.Runs } | Select-Object -First 1
    if ($cli -and $cli.Runs) {
        # the rest is chatq-cli's (`chatdoctor`, cmd/doctor.rs), which prints
        # these two among its own
        $line = { param($c) [string[]]@($c.Tag, $c.Text, [string]$c.Hint) }
        Invoke-ChatCli chatdoctor @{
            ProfileLine = & $line $checks[0]
            CliLine     = & $line $cli
        }
        return
    }
    Write-Host ''
    foreach ($c in $checks) {
        $col = switch ($c.Tag) { 'ok' { 'Green' } 'warn' { 'Yellow' } default { 'Red' } }
        Write-Host "  $($c.Tag.PadRight(4)) " -NoNewline -ForegroundColor $col
        Write-Host $c.Text
        if ($c.Hint) { Write-Host "    -> $($c.Hint)" -ForegroundColor DarkGray }
    }
    $n = { param($t) @($checks | Where-Object { $_.Tag -eq $t }).Count }
    Write-Host ''
    Write-Host '  The other checks are chatq-cli''s, so they were not made.'
    Write-Host "  $(& $n 'ok') ok, $(& $n 'warn') warn, $(& $n 'fail') fail"
    Write-Host ''
}

function Test-ChatCliStart {
    # What -Path says to --version: @{ Version; Why }. Why is what Windows
    # says where it would not start it (Smart App Control, an antivirus), or
    # how it ended; '' with a version.
    param([string]$Path)
    try {
        $si = New-Object System.Diagnostics.ProcessStartInfo
        $si.FileName = $Path
        $si.Arguments = '--version'
        $si.UseShellExecute = $false
        $si.CreateNoWindow = $true
        $si.RedirectStandardOutput = $true
        $p = [System.Diagnostics.Process]::Start($si)
        $out = $p.StandardOutput.ReadToEndAsync()
        if (-not $p.WaitForExit(10000)) {
            $p.Kill()
            return @{ Version = ''; Why = 'it did not answer in 10 s' }
        }
        if ($out.Wait(1000) -and $out.Result -match '^chatq-cli (\d+\.\d+\.\d+)') { return @{ Version = $Matches[1]; Why = '' } }
        return @{ Version = ''; Why = "it ended with code $($p.ExitCode) and no version" }
    }
    catch { return @{ Version = ''; Why = [string]$_.Exception.GetBaseException().Message } }
}

function Get-ChatDoctorChecks {
    # chatdoctor's two findings that no exe can make, each { Tag ok|warn|fail;
    # Text; Hint }: the profile line, and whether chatq-cli is there and
    # starts (its Runs: the rest can be asked of it).
    Set-StrictMode -Off
    $out = New-Object System.Collections.Generic.List[object]
    $add = { param($Tag, $Text, $Hint, $Runs) $out.Add([pscustomobject]@{ Tag = $Tag; Text = $Text; Hint = $Hint; Runs = $Runs }) }
    $try = {
        param($Name, $Block)
        try { & $Block } catch { & $add 'warn' "could not check $Name - $($_.Exception.Message)" $null }
    }

    & $try 'the profile line' {
        $files = @(Get-ChatUninstallProfiles | Where-Object { $_ -and (Test-Path -LiteralPath $_) })
        $with = @($files | Where-Object { @(Get-Content -LiteralPath $_ -EA SilentlyContinue | Where-Object { $_ -match $script:ChatProfilePattern }).Count })
        if (Test-ChatProfileLine) { & $add 'ok' "profile line loads this copy ($($with.Count) of $($files.Count) profile files have one)" $null }
        else { & $add 'warn' 'no line in your profile loads this copy, so new shells do not have the chat commands' 'chatinstall' }
    }

    & $try 'chatq-cli' {
        if (-not $script:ChatqIsWindows -and -not $script:ChatIsMac) { return }
        # the loader on disk, as a launch reads it
        $ver = Get-ChatqLoaderVersion $script:ChatqScriptPath
        if (-not $ver) { $ver = $script:ChatVersion }
        $exe = Get-ChatCliPath
        $fix = "install or update the VS Code extension, or in a checkout run $(if ($script:ChatqIsWindows) { 'native\stage.ps1' } else { 'sh native/stage-mac.sh' })"
        if (-not [System.IO.File]::Exists($exe)) {
            & $add 'warn' "no chatq-cli for $ver, so the chat commands do not run" $fix $false
            return
        }
        $said = Test-ChatCliStart $exe
        if (-not $said.Version) {
            & $add 'fail' "chatq-cli does not start ($exe): $($said.Why)$(if ($script:ChatqIsWindows) { " - see 'Windows blocks the program' in the guide" })" $fix $false
        }
        elseif ($said.Version -cne $ver) { & $add 'warn' "chatq-cli is $($said.Version) and the scripts $ver" $fix $false }
        else { & $add 'ok' "chatq-cli for $ver is there" $null $true }
    }

    return $out.ToArray()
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

function Set-ChatProfileText {
    # -Path without the lines that load this tool, under any name it has had,
    # and with -Add after the rest. The file's encoding, BOM, line ends and
    # every other line stay byte for byte; a new one is written as
    # Set-Content -Encoding UTF8 would.
    param([string]$Path, [string]$Add)
    $bytes = [byte[]]@()
    if (Test-Path -LiteralPath $Path) { $bytes = [System.IO.File]::ReadAllBytes($Path) }
    # read: the text a line is matched as. same: every byte one char, so what
    # is not ours goes back untouched whatever it was written in
    $read = [System.Text.Encoding]::Default
    $same = [System.Text.Encoding]::GetEncoding(28591)
    $bom = 0
    if ($bytes.Length -ge 2 -and $bytes[0] -eq 0xFF -and $bytes[1] -eq 0xFE) { $bom = 2; $read = $same = [System.Text.Encoding]::Unicode }
    elseif ($bytes.Length -ge 2 -and $bytes[0] -eq 0xFE -and $bytes[1] -eq 0xFF) { $bom = 2; $read = $same = [System.Text.Encoding]::BigEndianUnicode }
    elseif ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF) { $bom = 3; $read = [System.Text.Encoding]::UTF8 }
    $head = [byte[]]@()
    if ($bom) { $head = [byte[]]$bytes[0..($bom - 1)] }
    elseif (-not $bytes.Length) {
        $read = [System.Text.UTF8Encoding]::new($false)
        if ($PSVersionTable.PSVersion.Major -lt 6) { $head = [byte[]](0xEF, 0xBB, 0xBF) }
    }
    $text = $same.GetString($bytes, $bom, $bytes.Length - $bom)
    $eol = if ($text.Contains("`r`n")) { "`r`n" } elseif ($text.Contains("`n")) { "`n" } else { [Environment]::NewLine }
    $out = New-Object System.Text.StringBuilder
    foreach ($m in [regex]::Matches($text, '[^\r\n]*(?:\r\n|\r|\n)|[^\r\n]+$')) {
        if ($read.GetString($same.GetBytes($m.Value.TrimEnd("`r", "`n"))) -notmatch $script:ChatProfilePattern) { [void]$out.Append($m.Value) }
    }
    if ($Add) {
        if ($out.Length -and $out[$out.Length - 1] -notin "`r"[0], "`n"[0]) { [void]$out.Append($eol) }
        [void]$out.Append($same.GetString($read.GetBytes($Add))).Append($eol)
    }
    [System.IO.File]::WriteAllBytes($Path, [byte[]]($head + $same.GetBytes($out.ToString())))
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
    # each <id>-<version>[-<platform>], in every editor's extensions folder.
    # Either one's next window puts the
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

function Test-ChatFileHeld {
    # a lock file some process holds open for itself alone
    param([string]$Path)
    if (-not [System.IO.File]::Exists($Path)) { return $false }
    try { [System.IO.File]::Open($Path, 'Open', 'ReadWrite', 'None').Dispose(); return $false }
    catch { return $true }
}

function Get-ChatHookLeftovers {
    # what uninstall-prepare would have taken out of the CLIs' files, named
    # for the user where no exe can
    $data = Join-Path $script:ChatRoot 'data'
    if (Test-Path -LiteralPath (Join-Path $data 'claude-plugin')) {
        'the Claude Code plugin chatq-ask - claude plugin uninstall chatq-ask@chatq-local, then claude plugin marketplace remove chatq-local'
    }
    $copilot = if ($env:COPILOT_HOME) { $env:COPILOT_HOME } else { Join-Path $HOME '.copilot' }
    foreach ($f in (Join-Path $script:ChatCodexHome 'hooks.json'), (Join-Path (Join-Path $copilot 'hooks') 'chatq-permit.json')) {
        if ((Test-Path -LiteralPath $f) -and (Select-String -LiteralPath $f -Pattern 'chatqd|chatq-permit' -Quiet)) { "chatq's hook in $f" }
    }
}

function Remove-ChatStartMenu {
    <#
    The Start menu's Cyberdeck Mk.5, which the overlay made
    (native/overlay/src/startmenu.rs): deleted where it opens this copy, and
    left where it opens another folder's. What remembers it goes too, so a
    chatinstall after this has one again.
    #>
    $made = Join-Path (Join-Path (Join-Path $script:ChatRoot 'data') 'native') 'start-menu.json'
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
    $kept = @(Get-ChildItem -LiteralPath (Join-Path (Join-Path $script:ChatRoot 'data') 'archive') -Recurse -File -Filter manifest.json -EA SilentlyContinue)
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
    # Hooks out of the CLIs' files, then the watcher and the overlay stopped:
    # chatq-cli's (`uninstall-prepare`, cmd/uninstall.rs). With no exe that
    # starts, the profile lines still go, and -All only where nothing runs.
    $exe = Get-ChatCliPath
    $said = if ([System.IO.File]::Exists($exe)) { Test-ChatCliStart $exe } else { @{ Version = ''; Why = 'it is not there' } }
    # the ghost watch in this shell first
    if (-not $Preflight) { Stop-ChatGhostWatch }
    if ($said.Version) {
        Invoke-ChatCli uninstall-prepare @{ All = [bool]$All; Preflight = [bool]$Preflight }
        if ($LASTEXITCODE -ne 0 -or $Preflight) { return }
    }
    else {
        Write-Host "  chatq-cli does not run, so nothing was stopped and no hook was taken out ($($said.Why))" -ForegroundColor Yellow
        $held = @(foreach ($n in 'watcher.lock', 'overlay.lock') {
                if (Test-ChatFileHeld (Join-Path (Join-Path $script:ChatRoot 'data') $n)) { $n }
            })
        foreach ($l in @(Get-ChatHookLeftovers)) { Write-Host "    still in place: $l" -ForegroundColor DarkGray }
        if ($All -and $held) {
            Write-Host "  data/$($held -join ' and data/') $(if ($held.Count -ne 1) { 'are' } else { 'is' }) held: something still runs - nothing deleted" -ForegroundColor Yellow
            Write-Host '  close the overlay from its menu, end the watcher (or sign out and in), then chatuninstall -All again' -ForegroundColor DarkGray
            return
        }
        if ($Preflight) { Write-Output 'preflight ok'; return }
    }
    try { Remove-ChatStartMenu } catch { Write-Host "  Cyberdeck Mk.5 stays in the Start menu - $($_.Exception.Message)" -ForegroundColor Yellow }

    $removed = 0
    foreach ($prof in @(Get-ChatUninstallProfiles)) {
        $lines = if (Test-Path -LiteralPath $prof) { @(Get-Content -LiteralPath $prof) } else { @() }
        $mine = @($lines | Where-Object { $_ -match $script:ChatProfilePattern })
        if (-not $mine.Count) { continue }
        Copy-Item -LiteralPath $prof -Destination "$prof.bak" -Force
        Set-ChatProfileText $prof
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

# the aliases, in shell.ps1: a lazy shell sets them before the tool loads
Set-ChatShellAliases

Register-ArgumentCompleter -CommandName chatfind, chatdigest, chatrm, chatarchive, chatindex -ParameterName Provider -ScriptBlock {
    param($cmd, $param, $word)
    @('claude', 'copilot', 'codex', 'gemini', 'antigravity', 'copilotcli') | Where-Object { $_ -like "$word*" } | ForEach-Object {
        [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_)
    }
}

$script:ChatTitleCompleter = {
    # One completer for chatrm, chatarchive, chatfind and chatq. All five
    # parameters, because the last one - the switches already typed - is how
    # -All and -AllProjects reach it. The rows are chatq-cli's (`complete
    # titles`, cmd/tab.rs).
    param($cmd, $param, $word, $ast, $bound)
    Set-StrictMode -Off
    $width = try { [int]$Host.UI.RawUI.WindowSize.Width } catch { 80 }
    Get-ChatCliCompletion titles ([string]$word) @{
        queue = $cmd -eq 'chatq'; width = $width
        new = [bool]($bound -and $bound.ContainsKey('New'))
        all = [bool]($bound -and $bound['All'])
        wide = [bool]($bound -and $bound['AllProjects'])
    }
}
Register-ArgumentCompleter -CommandName chatrm, chatarchive -ParameterName Target -ScriptBlock $script:ChatTitleCompleter
Register-ArgumentCompleter -CommandName chatfind -ParameterName Text -ScriptBlock $script:ChatTitleCompleter
Register-ArgumentCompleter -CommandName chatq, chatchanges -ParameterName Target -ScriptBlock $script:ChatTitleCompleter

# the saved prompts' names (chatprompts), for chatq -Use and chatprompts -Remove
Register-ArgumentCompleter -CommandName chatq -ParameterName Use -ScriptBlock {
    param($cmd, $param, $word)
    Get-ChatCliCompletion prompts $word
}
Register-ArgumentCompleter -CommandName chatprompts -ParameterName Remove -ScriptBlock {
    param($cmd, $param, $word)
    Get-ChatCliCompletion prompts $word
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

# What Format-ChatPickTail writes, anchored, so Enter can take it back off.
# It has to come off: "#1/3" alone was a comment and harmless to leave, but
# "(5d)" in front of it is not - PowerShell would run it as an expression.
$script:ChatTailPattern = '\s*(\([^)]*\))?\s*#\d+/\d+\s*$'
# The same tail with more typed after it. Narrow on purpose - only an age as
# the list writes it - so text in a prompt is never mistaken for one.
$script:ChatMidTailPattern = '\s(?:\((?:now|\d+(?:mo|m|h|d|y))\)\s)?#\d+/\d+(?=\s)'

function Format-ChatPickTail {
    # The decoration every path shares: the age, then where you are in the run.
    # Tab puts this straight into the command line, so Enter strips it again
    # before running - see the Enter handler.
    param([string]$Age, [int]$Index, [int]$Count)
    $t = ''
    if ($Age) { $t = " ($Age)" }
    return "$t #$Index/$Count"
}

function Get-ChatCycleRows {
    # The cycler's candidates, chatq-cli's (`complete cycle`): CompletionText
    # is what goes on the line, ListItemText the chat's file.
    param([string]$Filter, [switch]$Queue)
    Get-ChatCliCompletion cycle $Filter @{ queue = [bool]$Queue }
}

function Set-ChatCycleLine {
    # move by $Step through the run and rewrite the whole buffer
    param([int]$Step)
    $c = $script:ChatCycle
    $c.Index = ($c.Index + $Step) % $c.Items.Count
    if ($c.Index -lt 0) { $c.Index += $c.Items.Count }
    $row = $c.Items[$c.Index]

    $head = $c.Head + $row.CompletionText
    # once per chat per run: a grown transcript is read again for its age
    # (`complete age`), and arrowing back and forth would pay it every time
    $path = $row.ListItemText
    if (-not $c.Ages.ContainsKey($path)) { $c.Ages[$path] = [string](@(Get-ChatCliCompletion age $path) | ForEach-Object { $_.CompletionText }) }
    # the same tail the walk shows, so both look like one another
    $line = $head + (Format-ChatPickTail $c.Ages[$path] ($c.Index + 1) $c.Items.Count)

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
        return @(Get-ChatCliCompletion partial $arg).Count -gt 0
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
    # an absent index is not the same as no match, and silence made the two look
    # identical - the caller says so rather than leaving Tab looking broken
    if (-not (Test-Path -LiteralPath $script:ChatIndexPath)) {
        $script:ChatNoIndex = $true
        return $false
    }
    $script:ChatNoIndex = $false
    $rows = @(Get-ChatCycleRows $arg -Queue:$queue)
    if (-not $rows) { return $false }
    $script:ChatCycle = @{
        Head  = $Line.Substring(0, $m.Length)
        Items = $rows
        Index = -1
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
