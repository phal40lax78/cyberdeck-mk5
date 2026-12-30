<#
Cyberdeck Mk.5 - find, delete and queue prompts for local AI chats.

INSTALL
    iex (irm https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/install.ps1)
  or, with this file and the src/ beside it already on disk
    . "$HOME\Tools\Chat-Session-Agent-Mk5\Chat-Session-Agent-Mk5.ps1"
    chatinstall

  The leading dot matters: `. file.ps1` loads the commands into this shell,
  `& file.ps1` or a double-click throws them away again as it exits.

Then type chat for the cheat sheet. Everything else is in README.md.
#>

# Bump this in the same commit that changes behaviour - chatinstall compares it
# against data/version.txt to say whether a reinstall actually landed anything,
# and raw.githubusercontent.com serves a stale copy for minutes after a push, so
# "updated" vs "unchanged" is the only way to tell a real upgrade from the CDN
# handing back what you already had. extension/package.json carries the same
# version: the extension installs this copy by it, and extension/build.js
# refuses to pack the two apart.
$script:ChatVersion = '1.6.50'

# The tool's folder and this file, read here once and never inside a function:
# data/ sits in that folder, and the profile line, the watcher and the overlay
# all load this file by that path. $PSScriptRoot and $PSCommandPath inside a
# function name the file that function is written in, which need not be this
# one. Empty under iex, where no file is behind the code.
$script:ChatRoot = $PSScriptRoot
$script:ChatScriptPath = $PSCommandPath

# The rest is in src/, loaded below in the order the one file had: each
# part's top level runs as it loads, and may use what an earlier one set.
# Dot-sourced into this file's own scope, so everything lands where a
# dot-source of this file puts it.
if (-not $PSScriptRoot) {
    Write-Host '  Cyberdeck Mk.5 loads its parts from src/ beside it, so it has to' -ForegroundColor Yellow
    Write-Host '  be loaded from its file:  . "C:\path\to\Chat-Session-Agent-Mk5.ps1"' -ForegroundColor DarkGray
    return
}
# Said, and the load goes on: the commands are there to say it too
if ($ExecutionContext.SessionState.PSVariable.GetValue('IsLinux')) {
    Write-Host '  Cyberdeck Mk.5 runs on Windows and Mac only for now - not on Linux.' -ForegroundColor Yellow
}
$chatParts = 'shell', 'discoverability', 'thin'
# .NET's own file test, not Test-Path: the cmdlet loads a module of its
# own, a few MB a profile's load (below) would not otherwise spend
$chatMissing = @($chatParts | Where-Object { -not [System.IO.File]::Exists([System.IO.Path]::Combine($PSScriptRoot, 'src', "$_.ps1")) })
if ($chatMissing) {
    # before any part loads: half the commands would fail in ways that
    # point nowhere near a missing file
    Write-Host "  Cyberdeck Mk.5: missing from $(Join-Path $PSScriptRoot 'src'): $(@($chatMissing | ForEach-Object { "$_.ps1" }) -join ', ')" -ForegroundColor Yellow
    Write-Host '  the script is this file and the src folder beside it - copy both, or run the installer again, then open a new terminal' -ForegroundColor DarkGray
    Remove-Variable chatParts, chatMissing -EA SilentlyContinue
    return
}
# A profile's load, in a shell a person types in: most such shells never run
# a command of this tool, so they take shell.ps1 alone - a stand-in for each
# command, the aliases, the key handlers and the checks a shell makes as it
# opens - and the rest loads the first time one is used (Enter-ChatShell,
# Import-ChatTool). The same tests as the shell-start duties below, and the
# processes that set CHATQ_ALLPARTS load as before. A profile's
# dot-source only: one at the prompt asks for the tool now, and a profile
# dot-sourcing it into a shell that has it already reloads it whole.
if ($MyInvocation.InvocationName -eq '.' -and -not $env:CHATQ_WATCHER -and -not $env:CHATQ_OVERLAY -and
    -not $env:CHATQ_ALLPARTS -and -not $env:CLAUDECODE -and [Environment]::UserInteractive -and
    $Host.Name -in 'ConsoleHost', 'Visual Studio Code Host' -and
    -not $ExecutionContext.SessionState.InvokeProvider.Item.Exists('function:\Invoke-ChatCli')) {
    # Asked of the session itself, here and below, not through Test-Path and
    # Get-Variable: each cmdlet loads its module, MBs a start like this does
    # not otherwise spend. $PROFILE and its four names read in a try: under
    # StrictMode a shell with none would throw, and the load with it.
    $chatProfile = $ExecutionContext.SessionState.PSVariable.GetValue('PROFILE')
    $chatProfiles = @("$chatProfile") + @(try { $chatProfile.AllUsersAllHosts, $chatProfile.AllUsersCurrentHost, $chatProfile.CurrentUserAllHosts, $chatProfile.CurrentUserCurrentHost } catch {})
    $chatLazy = $MyInvocation.ScriptName -and $chatProfiles -contains $MyInvocation.ScriptName
    Remove-Variable chatProfile, chatProfiles -EA SilentlyContinue
    if ($chatLazy) {
        . ([System.IO.Path]::Combine($PSScriptRoot, 'src', 'shell.ps1'))
        if (Enter-ChatShell) {
            Remove-Variable chatParts, chatMissing, chatLazy -EA SilentlyContinue
            return
        }
    }
    Remove-Variable chatLazy -EA SilentlyContinue
}
# Every part is looked for above, so a broken copy still shows.
foreach ($chatPart in $chatParts) { . (Join-Path (Join-Path $PSScriptRoot 'src') "$chatPart.ps1") }
Remove-Variable chatParts, chatMissing, chatPart -EA SilentlyContinue
# A copy from before - an overlay restarting itself onto these scripts, a
# terminal opened before an update - starts the overlay with CHATQ_OVERLAY set
# and calls it by name (native/SPEC.md, "Old copies' launch text"). One
# function under each of those names: cyberdeck, which starts the overlay
# whatever auto-start says and only shows a running one, with the console where
# the launch asked for it. Its other words are ignored. Where it fails, what it
# said is thrown, for the launch's catch to put in overlay.log.
if ($env:CHATQ_OVERLAY) {
    function Start-ChatOverlayHost {
        $bound = @{}
        for ($i = 0; $i + 1 -lt $args.Count; $i++) {
            if ("$($args[$i])" -eq '-Open' -and "$($args[$i + 1])" -eq 'console') { $bound.Console = $true }
        }
        # chatq-cli starts nothing further for a process marked as the overlay's
        Remove-Item -LiteralPath 'env:CHATQ_OVERLAY', 'env:CHATQ_ALLPARTS' -EA SilentlyContinue
        $said = (Invoke-ChatCli 'cyberdeck' $bound 6>&1 | Out-String).Trim()
        if ($LASTEXITCODE) { throw $(if ($said) { $said } else { 'the overlay did not start' }) }
    }
    foreach ($chatOld in 'Start-ChatOverlayProcess', 'Watch-ChatOverlayRustStart', 'Start-ChatOverlayHeadlessHost', 'Start-ChatOverlayMacHost') {
        Set-Alias -Name $chatOld -Value Start-ChatOverlayHost
    }
    Remove-Variable chatOld -EA SilentlyContinue
}
# A PowerShell watcher from before, restarting itself onto these scripts,
# calls its loop by name. There is none: chatq-cli is run as a shell's start
# runs it, which starts chatqd where there is work and no watcher holds the
# lock, and this process ends.
if ($env:CHATQ_WATCHER) {
    function Invoke-ChatqWatchLoop {
        Remove-Item -LiteralPath 'env:CHATQ_WATCHER' -EA SilentlyContinue
        Start-ChatShellDuties
    }
}

$script:ChatqJobCompleter = {
    param($cmd, $param, $word)
    Get-ChatCliCompletion jobs $word
}
Register-ArgumentCompleter -CommandName chatqrm, chatqrun, chatqlog -ParameterName Ref -ScriptBlock $script:ChatqJobCompleter


# a shell opened after the delete picks the watch back up
if (Test-Path -LiteralPath $script:ChatTombPath) { Start-ChatGhostWatch }

# Run instead of dot-sourced - & file.ps1, powershell -File, a double-click.
# Everything above was defined in a scope about to be thrown away, leaving a
# shell with no chat command and nothing said about why. InvocationName is '.'
# for a real dot-source, at the prompt and from inside a profile alike, and the
# path or '&' otherwise, so this cannot fire on a legitimate load.
if ($MyInvocation.InvocationName -ne '.') {
    Write-Host ''
    Write-Host '  nothing was loaded - this file has to be dot-sourced' -ForegroundColor Yellow
    Write-Host '  a dot and a space in front of the path is the whole difference:' -ForegroundColor DarkGray
    # iex has no file behind it, so PSCommandPath is empty there - printing
    # . "" would be advice nobody can follow, and is how an empty dot-source
    # line ends up pasted into a profile in the first place
    $shown = if ($PSCommandPath) { $PSCommandPath } else { 'C:\path\to\Chat-Session-Agent-Mk5.ps1' }
    Write-Host "      . `"$shown`"" -ForegroundColor Cyan
    Write-Host '  then chatinstall, to have every new shell do it for you' -ForegroundColor DarkGray
    Write-Host ''
}
elseif (-not $env:CHATQ_WATCHER -and -not $env:CHATQ_OVERLAY -and -not $env:CLAUDECODE -and [Environment]::UserInteractive -and
    $Host.Name -in 'ConsoleHost', 'Visual Studio Code Host' -and -not $ExecutionContext.SessionState.PSVariable.GetValue('global:ChatShellLazy') -and
    -not (Test-ChatShellScripted)) {
    # The watcher and the overlay back after a reboot, and the phone's
    # listening (Start-ChatShellDuties). Not in a lazy shell: it ran them as
    # it opened (Enter-ChatShell), and this is its first use loading the tool.
    # Asked of the session, not Get-Variable, which files a miss in $Error.
    # Not in a shell started to run a command (Test-ChatShellScripted).
    if (Test-ChatShellDuty) { Start-ChatShellDuties }
}
