# Cyberdeck Mk.5, src/overlay.ps1: dot-sourced by Chat-Session-Agent-Mk5.ps1
# in its turn, never on its own - see the list there.

#region overlay: the command ---------------------------------------------------

function Test-ChatOverlayAlive {
    return (Test-ChatqLockHeld $script:ChatOverlayLockPath)
}

function Test-ChatOverlayAutoStart {
    # on a system with a panel to draw, unless cyberdeck -AutoStart off -
    # on by default on Windows (Get-ChatOverlayConfig), so a missing
    # config.json, or one with no such key, reads as on there too. One that
    # is there but does not read is off: it may be the file that says off,
    # and a panel nobody wanted is worse than one not started.
    if (-not $script:ChatqIsWindows -and -not $script:ChatIsMac) { return $false }
    if (Test-Path -LiteralPath $script:ChatqConfigPath) {
        $cfg = Read-ChatqJson $script:ChatqConfigPath
        if ($null -eq $cfg) { return $false }
        return [bool](Get-ChatOverlayConfig $cfg).autoStart
    }
    return [bool](Get-ChatOverlayConfig).autoStart
}

function Test-ChatOverlayVsCodeOnly {
    # cyberdeck -AutoStart vscode: autoStart kept as that word, which
    # every other reader takes as on - [bool] of a non-empty string, as
    # config.rs's flag and the extension do - so a VS Code window starts the
    # overlay and a shell's start (Start-ChatShellDuties, Test-ChatShellDuty)
    # leaves it be.
    Set-StrictMode -Off
    if (-not (Test-Path -LiteralPath $script:ChatqConfigPath)) { return $false }
    $cfg = Read-ChatqJson $script:ChatqConfigPath
    return ("$($cfg.overlay.autoStart)" -eq 'vscode')
}

function Start-ChatOverlayAuto {
    <#
    The overlay started if it should be and is not running: what a new shell
    and every VS Code window (the extension, through setup.js) do as they
    open. Prints exactly one line for the caller to read - started, running,
    off (not to start here, -AutoStart off, no chatq-overlay.exe for this
    version, or closed by hand since this sign-in) or failed - and nothing else, so the launch's own words are
    kept off stdout. Those words say why a launch failed, so they go to
    overlay.log instead: nobody sees a shell's start or the extension's call.
    A close by hand is off rather than a word of its own: the extension
    takes these four, and to it both mean the same - nothing to start.
    #>
    $say = 'failed'
    $why = $null
    try {
        if (-not (Test-ChatOverlayAutoStart)) { $say = 'off' }
        elseif (Test-ChatOverlayAlive) { $say = 'running' }
        # the x, the tray's Quit or cyberdeck -Stop, since this sign-in:
        # closed until the next, or until cyberdeck starts it
        elseif (Test-ChatOverlayClosedByHand) { $say = 'off' }
        else {
            # Write-Host is the information stream: taken apart from what
            # the launch returns
            $out = @(Start-ChatOverlayProcess 6>&1)
            $said = @($out | Where-Object { $_ -is [System.Management.Automation.InformationRecord] } | ForEach-Object { ([string]$_.MessageData).Trim() } | Where-Object { $_ })
            $ok = @($out | Where-Object { $_ -isnot [System.Management.Automation.InformationRecord] })
            if ($ok.Count -and $ok[-1] -eq $true) { $say = 'started' }
            # no chatq-overlay.exe for this version: nothing to start, said
            # once a version in overlay.log (Start-ChatOverlayProcess), not a failure
            elseif ($script:ChatOverlayNoExe) { $say = 'off' }
            else { $why = if ($said.Count) { $said -join ' / ' } else { 'the launch gave no reason' } }
        }
    }
    catch { $say = 'failed'; $why = $_.Exception.Message }
    if ($say -eq 'failed') { Write-ChatOverlayLog "auto-start failed: $why" }
    Write-Output $say
}

function ConvertFrom-ChatOverlayHotkey {
    <#
    'Ctrl+Alt+Shift+O' -> @{ Mods; Vk; Text } for RegisterHotKey, and 'none'
    -> $null. Throws on anything it cannot read, so a typo shows when it is
    set rather than when the overlay next starts.
    #>
    param([string]$Text)
    $t = ([string]$Text).Trim()
    if (-not $t -or $t -eq 'none') { return $null }
    $mods = 0
    $vk = $null
    foreach ($p in @($t -split '\+' | ForEach-Object { $_.Trim() })) {
        if ($p -match '^(ctrl|control)$') { $mods = $mods -bor 2 }
        elseif ($p -eq 'alt') { $mods = $mods -bor 1 }
        elseif ($p -eq 'shift') { $mods = $mods -bor 4 }
        elseif ($p -match '^win(dows)?$') { $mods = $mods -bor 8 }
        elseif ($p -match '^f([1-9]|1[0-9]|2[0-4])$') { $vk = 0x6F + [int]$Matches[1] }
        elseif ($p -match '^[a-z]$') { $vk = [int][char]$p.ToUpperInvariant() }
        elseif ($p -match '^[0-9]$') { $vk = 0x30 + [int]$p }
        else { throw "cannot read '$p' in hotkey '$t' - use e.g. Ctrl+Alt+Shift+O, Ctrl+Win+F9 or none" }
    }
    if ($null -eq $vk) { throw "hotkey '$t' names no key - e.g. Ctrl+Alt+Shift+O" }
    if (-not $mods) { throw "hotkey '$t' needs Ctrl, Alt, Shift or Win with the key" }
    return @{ Mods = $mods; Vk = $vk; Text = $t }
}

function Get-ChatOverlayLaunch {
    <#
    How the overlay process is started: @{ Exe; Args; Command }. On Windows
    always Windows PowerShell with -STA, even from pwsh: WPF needs an STA
    thread, and every Windows has powershell.exe. The command carries the
    environment it needs, and a failure before the log function exists still
    reaches the log. CHATQ_OVERLAY marks the process as the overlay - no key
    bindings, no watches - and stays, for every process it starts to inherit;
    CHATQ_ALLPARTS loads the part only the Mac's host draws from, and goes
    once it is in, so none of the processes it starts loads it too.
    -Open console: the console opens as it starts - a command left for it
    now would be swept away as it takes its lock. The console is not a
    PowerShell start: the Rust host starts the exe in --console mode. -Rust
    (with -UiExe, the exe): the
    Rust host's start, watched - the command starts that exe first, before
    anything is loaded, so it keeps the caller's environment and starts as
    fast as ever, keeps its process, then loads the loader and runs
    Watch-ChatOverlayRustStart, with no CHATQ_ALLPARTS: an exe that exits
    before it takes the lock is a line in overlay.log. The process is hidden
    and ends with the watch. Windows has no other start since 0.12.0;
    without -Rust the entry is the Mac's.
    #>
    param([string]$Path = $script:ChatqScriptPath, [ValidateSet('', 'console')][string]$Open = '', [string]$UiExe = '', [switch]$Rust)
    $q = { param($s) "'" + [System.Management.Automation.Language.CodeGeneration]::EscapeSingleQuotedStringContent([string]$s) + "'" }
    $first = ''
    if ($Rust -and $UiExe) {
        $first = '$p = $null; try { $p = Start-Process -FilePath ' + (& $q $UiExe) + ' -ArgumentList ' + (& $q (Get-ChatOverlayRustArgs $Open)) +
        ' -WindowStyle Hidden -WorkingDirectory ' + (& $q ([WildcardPattern]::Escape($HOME))) + ' -PassThru -EA Stop; $null = $p.Handle } catch { $p = $_.Exception.Message }; '
    }
    $pre = if ($first) { '$env:CHATQ_OVERLAY=''1''; ' } else { '$env:CHATQ_OVERLAY=''1''; $env:CHATQ_ALLPARTS=''1''; ' }
    foreach ($n in @('HomeEnv', 'ExeEnv' | ForEach-Object { $k = $_; $script:ChatProviders.Values | ForEach-Object { Get-ChatField $_ $k } } | Where-Object { $_ }) + 'CHATQ_GH') {
        $v = [Environment]::GetEnvironmentVariable($n)
        if ($v) { $pre += "`$env:$n=$(& $q $v); " }
    }
    $entry = if ($first) { "[void](Watch-ChatOverlayRustStart `$p -UiExe $(& $q $UiExe) -Open '$Open')" }
    else { 'Start-ChatOverlayMacHost' }
    $log = Join-Path $script:ChatqLogDir 'overlay.log'
    $cmd = $first + $pre + "try { . $(& $q $Path); Remove-Item -LiteralPath 'env:CHATQ_ALLPARTS' -EA SilentlyContinue; $entry } catch { try { [void][IO.Directory]::CreateDirectory($(& $q $script:ChatqLogDir)); " +
    "[IO.File]::AppendAllText($(& $q $log), (Get-Date).ToString('o') + '  overlay failed to start: ' + `$_.Exception.Message + [char]10) } catch {} }"
    $enc = [Convert]::ToBase64String([System.Text.Encoding]::Unicode.GetBytes($cmd))
    if ($script:ChatqIsWindows) {
        $root = if ($env:SystemRoot) { $env:SystemRoot } else { 'C:\Windows' }
        $exe = Join-Path $root 'System32\WindowsPowerShell\v1.0\powershell.exe'
        return [pscustomobject]@{ Exe = $exe; Args = @('-NoProfile', '-NonInteractive', '-STA', '-EncodedCommand', $enc); Command = $cmd }
    }
    return [pscustomobject]@{ Exe = (Get-Process -Id $PID).Path; Args = @('-NoProfile', '-NonInteractive', '-EncodedCommand', $enc); Command = $cmd }
}

function Get-ChatOverlayPanelVersion {
    # the version the script on disk says - a restart onto new code is that
    # code's - else this process's own
    $ver = Get-ChatqLoaderVersion $script:ChatqScriptPath
    if (-not $ver) { $ver = $script:ChatVersion }
    return [string]$ver
}

function Get-ChatOverlayPanelLeaf {
    # under bin/<version>/: this system's folder and exe. Literals, not
    # $ChatqNativeTarget: a shell may not have loaded src/watcher.ps1's values
    if ($script:ChatIsMac -and -not $script:ChatqIsWindows) { return 'universal-apple-darwin/chatq-overlay' }
    return 'x86_64-pc-windows-msvc\chatq-overlay.exe'
}

function Test-ChatOverlayMacRust {
    # a Mac that asked for the Rust host: overlay.host rust, CHATQ_ENGINE_LAUNCH
    # not ps. A config that cannot be read is PowerShell's host
    if ($script:ChatqIsWindows -or -not $script:ChatIsMac) { return $false }
    if (([string]$env:CHATQ_ENGINE_LAUNCH).Trim() -eq 'ps') { return $false }
    if (-not (Test-Path -LiteralPath $script:ChatqConfigPath)) { return $false }
    $cfg = Read-ChatqJson $script:ChatqConfigPath
    if ($null -eq $cfg) { return $false }
    try { return ((Get-ChatOverlayConfig $cfg).host -ceq 'rust') }
    catch { return $false }
}

# Deferred: DEFERRED.md "Signing chatq-overlay.exe"
function Get-ChatOverlayPanelExe {
    <#
    The overlay's exe on Windows: chatq-overlay.exe staged beside the script
    under bin/<version>/x86_64-pc-windows-msvc/, as the VSIX puts it there
    and as chatqd is looked for (Get-ChatqNativePath) - the version the
    script on disk says, so a restart onto new code starts the new code's
    exe. Only that one: a checkout's own cargo build is never started, so a
    working-tree build cannot sit unstaged looking like the release -
    powershell -File native\stage.ps1 builds and stages it. On a Mac,
    bin/<version>/universal-apple-darwin/chatq-overlay, and only where it was
    asked for (Test-ChatOverlayMacRust). '' on any other system, or where it
    is not there - Start-ChatOverlayProcess says so
    (Get-ChatOverlayPanelMissing).
    #>
    if (-not $script:ChatRoot) { return '' }
    if (-not $script:ChatqIsWindows -and -not (Test-ChatOverlayMacRust)) { return '' }
    return (Find-ChatOverlayPanelExe $script:ChatRoot (Get-ChatOverlayPanelVersion))
}

function Get-ChatOverlayExeVersion {
    # what -Path says to --version, `chatq-overlay <version>`
    # (native/overlay/src/main.rs): '' where it will not start, says none or
    # has not ended in 10 s, when it is ended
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
        if (-not $p.WaitForExit(10000)) { $p.Kill(); return '' }
        if ($out.Wait(1000) -and $out.Result -match '^chatq-overlay (\d+\.\d+\.\d+)') { return $Matches[1] }
    }
    catch {}
    return ''
}

function Find-ChatOverlayPanelExe {
    # the panel's exe for -Version under -Root: the one staged in bin/, else
    # ''. A start (Get-ChatOverlayPanelExe) and a restart onto new code (the
    # Rust host's, through Start-ChatOverlayProcess) both ask here, so they
    # agree.
    param([string]$Root, [string]$Version)
    # a Mac's wants its exec bit too, and is asked its version: it may be put
    # there by hand, and the host one of another version starts restarts on the
    # loader's for ever
    $exe = [System.IO.Path]::Combine($Root, 'bin', $Version, (Get-ChatOverlayPanelLeaf))
    if (-not [System.IO.File]::Exists($exe)) { return '' }
    if ($script:ChatIsMac -and -not $script:ChatqIsWindows -and
        (-not (Test-ChatqNativeRunnable $exe) -or (Get-ChatOverlayExeVersion $exe) -cne $Version)) { return '' }
    return $exe
}

function Get-ChatOverlayPanelMissing {
    <#
    Why there is no overlay for -Version, and what to do: @{ Log; Fix }.
    overlay.log's line, with the paths and what is there instead - other
    versions' exes under bin/, a bump nothing staged for - and the
    what-to-do alone, for the shell: in a git checkout native\stage.ps1,
    which builds and stages it, else the VS Code extension or the exe's
    path (install.ps1 says itself that running it again tries again). A Mac's
    checkout stages it with native/stage-mac.sh, and no package carries it.
    #>
    param([string]$Version)
    $leaf = Get-ChatOverlayPanelLeaf
    $mac = $script:ChatIsMac -and -not $script:ChatqIsWindows
    $bin = Join-Path ([string]$script:ChatRoot) 'bin'
    $want = Join-Path (Join-Path $bin $Version) $leaf
    $others = @(Get-ChildItem -LiteralPath $bin -Directory -EA SilentlyContinue | Where-Object { $_.Name -cne $Version -and [System.IO.File]::Exists((Join-Path $_.FullName $leaf)) } | ForEach-Object { $_.Name })
    $cmd = 'powershell -File native\stage.ps1'
    $repo = [System.IO.File]::Exists([System.IO.Path]::Combine([string]$script:ChatRoot, 'native', 'overlay', 'Cargo.toml'))
    $had = @()
    if ($others.Count) { $had += "bin has $($others -join ', ')" }
    $fix = if ($repo) { "build and stage it from $($script:ChatRoot): $cmd" } else { "install the VS Code extension, or put chatq-overlay.exe at $want" }
    if ($mac) {
        if ([System.IO.File]::Exists($want) -and -not (Test-ChatqNativeRunnable $want)) {
            $fix = "$want is not executable - chmod 755 $want"
            return [pscustomobject]@{ Log = "no overlay for $Version - $fix"; Fix = $fix }
        }
        $fix = if ($repo) { "build and stage it from $($script:ChatRoot): sh native/stage-mac.sh" } else { "put chatq-overlay at $want, chmod 755" }
        if ([System.IO.File]::Exists($want)) {
            $says = Get-ChatOverlayExeVersion $want
            if ($says -cne $Version) {
                $fix = "$want is not $Version's (it says $(if ($says) { $says } else { 'no version' })) - $fix"
                return [pscustomobject]@{ Log = "no overlay for $Version - $fix"; Fix = $fix }
            }
        }
    }
    return [pscustomobject]@{
        Log = "no overlay for $Version - $want is not there$(if ($had.Count) { " and $($had -join '; ')" }) - $fix"
        Fix = $fix
    }
}

function Clear-ChatOverlayHostFuse {
    # cyberdeck started by name: the Rust host's unclean starts forgotten
    # (host-starts.json), so a start asked for always tries - it would
    # otherwise give up at once on the 3 it counted (native/overlay/collect/src/host)
    Remove-Item -LiteralPath (Get-ChatqNativeFile 'host-starts.json') -Force -EA SilentlyContinue
}

function Write-ChatOverlayPsHostNote {
    # Once a version, on Windows: config.json's overlay.host ps or shadow, its
    # overlay.panel ps, or CHATQ_RUST_HOST=0 in the shell asks for
    # PowerShell's host or the WPF panel, which are gone since 0.12.0 - the
    # Rust host is the only one. A log line, not a balloon: nothing is
    # wrong, and config.json (and its vector) stay as they are. The raw
    # words, not Get-ChatOverlayConfig's, which read the default for none.
    # data/native/host-ps-said.json keeps the version said, as
    # panel-missing.json does.
    try {
        if (-not $script:ChatqIsWindows) { return }
        $cfg = Get-ChatqConfig
        $o = if ($cfg.PSObject.Properties['overlay'] -and $cfg.overlay) { $cfg.overlay } else { $null }
        $ask = @()
        if ($o -and $o.PSObject.Properties['host']) {
            $w = ([string]$o.host).ToLowerInvariant()
            if ($w -in 'ps', 'shadow') { $ask += "overlay.host $w" }
        }
        if ($o -and $o.PSObject.Properties['panel'] -and ([string]$o.panel).ToLowerInvariant() -eq 'ps') { $ask += 'overlay.panel ps' }
        if ($env:CHATQ_RUST_HOST -eq '0') { $ask += 'CHATQ_RUST_HOST=0' }
        if (-not $ask.Count) { return }
        $path = Get-ChatqNativeFile 'host-ps-said.json'
        $was = Read-ChatqJson $path
        if ($was -and [string]$was.version -ceq [string]$script:ChatVersion) { return }
        Save-ChatqJson $path ([ordered]@{ version = [string]$script:ChatVersion; at = Get-ChatqStamp })
        Write-ChatOverlayLog "$($ask -join ', ') is ignored on Windows since 0.12.0 - the Rust host, chatq-overlay.exe, is the only host and panel here" -Always
    }
    catch { Write-ChatOverlayLog "host note: $($_.Exception.Message)" }
}

function Test-ChatOverlayLaunchNative {
    # whether the exe is the launcher: on Windows and a Mac, unless
    # CHATQ_ENGINE_LAUNCH=ps
    return (($script:ChatqIsWindows -or $script:ChatIsMac) -and ([string]$env:CHATQ_ENGINE_LAUNCH).Trim() -ne 'ps')
}

function Test-ChatOverlayRustPanel {
    # whether the overlay that runs draws the Rust panel, which takes every
    # click: Windows' always; a Mac's by the process in overlay.pid, which is
    # PowerShell's after a fallback. With none to ask yet, by the one a start
    # would choose
    if ($script:ChatqIsWindows) { return $true }
    $id = 0
    try { $id = [int]([System.IO.File]::ReadAllText($script:ChatOverlayPidPath).Trim()) } catch {}
    $p = if ($id -gt 0) { Get-Process -Id $id -EA SilentlyContinue }
    if ($p) { return ($p.ProcessName -eq 'chatq-overlay') }
    return [bool](Get-ChatOverlayPanelExe)
}

function Start-ChatOverlayLauncher {
    <#
    The start through the exe itself: -Exe given --launch, which starts it as
    the host, watches it until it holds overlay.lock and logs a start that
    died, so no PowerShell stays for that. $true: the launcher has it - done,
    logged, or still watching after ChatOverlayLauncherMs. $false: start it
    the old way (Get-ChatOverlayLaunch -Rust) - it would not start, which
    PowerShell then tries and logs in Windows' own words, or it ended without
    having started a host (any code but 0, 4 and 5). On a Mac a 4 has had
    PowerShell's host started by the launcher itself.
    #>
    param([string]$Exe, [string]$Open = '')
    if ($script:ChatOverlayLauncherSeam) { return (& $script:ChatOverlayLauncherSeam $Exe $Open) }   # tests
    try {
        # a window to hide on Windows alone: pwsh refuses -WindowStyle off it.
        # A Mac's launcher is given files of its own, not the caller's streams:
        # the extension's call would wait for the whole of its watch
        $how = @{}
        if ($script:ChatqIsWindows) { $how.WindowStyle = 'Hidden' }
        else {
            New-ChatqDir $script:ChatqLogDir
            $how.RedirectStandardOutput = Join-Path $script:ChatqLogDir 'overlay-launch.out'
            $how.RedirectStandardError = Join-Path $script:ChatqLogDir 'overlay-launch.err'
        }
        $p = Start-Process -FilePath $Exe -ArgumentList ((Get-ChatOverlayRustArgs $Open) -replace '^--host', '--launch') @how -WorkingDirectory ([WildcardPattern]::Escape($HOME)) -PassThru -EA Stop
        $null = $p.Handle   # Windows PowerShell 5.1 keeps ExitCode only once the handle is taken
        if (-not $p.WaitForExit($script:ChatOverlayLauncherMs)) { return $true }
        return ($p.ExitCode -in 0, 4, 5)
    }
    catch { return $false }
}

function Start-ChatOverlayProcess {
    # just the launch; cyberdeck decides whether one is needed. On Windows
    # the Rust host: chatq-overlay.exe (Get-ChatOverlayPanelExe) given --host
    # and the data folder, -Open console as --open console, which takes the
    # same lock. Its start is watched until it holds the lock or exits, by the
    # exe's own launcher (Start-ChatOverlayLauncher), waited for
    # ChatOverlayLauncherMs at most, else by a hidden PowerShell
    # (Get-ChatOverlayLaunch -Rust), never waited for; either way an exe that
    # dies first is a line in overlay.log. No exe for this version starts
    # nothing: one line a version and reason in overlay.log, the
    # same at the shell, $false - and ChatOverlayNoExe, for
    # Start-ChatOverlayAuto, which says off for it. On macOS the Mac host, or
    # the Rust one where it was asked for (Test-ChatOverlayMacRust): with no
    # exe for this version, or one that will not start, the Mac host still.
    # -UiExe and -Wpf: ignored, there for the launch text of a copy older
    # than 0.12.0 - the Rust host's restart sent -Wpf.
    param([string]$Open = '', [string]$UiExe = '', [switch]$Wpf)
    $script:ChatOverlayNoExe = $false
    $exe = Get-ChatOverlayPanelExe
    $kind = if ($script:ChatqIsWindows -or $exe) { 'rust' } else { 'ps' }
    if ($script:ChatOverlaySpawn) { return (& $script:ChatOverlaySpawn $Open $exe $kind) }   # tests: no real process
    if (-not $script:ChatqIsWindows -and -not $script:ChatIsMac) { return $false }
    if ($script:ChatqIsWindows) { Write-ChatOverlayPsHostNote }
    # no exe: Windows has nothing else to start; a Mac that asked for one has
    # PowerShell's host, and goes on to it
    if (-not $exe -and ($script:ChatqIsWindows -or (Test-ChatOverlayMacRust))) {
        $ver = Get-ChatOverlayPanelVersion
        $miss = Get-ChatOverlayPanelMissing $ver
        $then = if (-not $script:ChatqIsWindows) { " - PowerShell's overlay is started instead" }
        try {
            $said = Get-ChatqNativeFile 'panel-missing.json'
            $was = Read-ChatqJson $said
            # again under one version where the reason is another
            $why = if ($was -and $was.PSObject.Properties['why']) { [string]$was.why }
            if (-not ($was -and [string]$was.version -ceq $ver -and $why -ceq $miss.Log)) {
                Save-ChatqJson $said ([ordered]@{ version = $ver; why = $miss.Log; at = Get-ChatqStamp })
                Write-ChatOverlayLog "$($miss.Log)$then" -Always
            }
        }
        catch { Write-ChatOverlayLog "panel missing note: $($_.Exception.Message)" }
        if ($script:ChatqIsWindows) {
            $script:ChatOverlayNoExe = $true
            Write-Host "  cannot start the overlay: no chatq-overlay.exe for $ver - $($miss.Fix)" -ForegroundColor Yellow
            return $false
        }
        Write-Host "  no chatq-overlay for $ver - $($miss.Fix); starting PowerShell's overlay" -ForegroundColor Yellow
    }
    $path = $script:ChatqScriptPath
    if (-not $path -or -not (Test-Path -LiteralPath $path)) {
        Write-Host '  cannot start the overlay: this shell does not know where Chat-Session-Agent-Mk5.ps1 is' -ForegroundColor Yellow
        return $false
    }
    # nothing set in the environment first: the exe gets the caller's
    if ($exe -and (Test-ChatOverlayLaunchNative)) {
        if (Start-ChatOverlayLauncher $exe $Open) { return $true }
        if (-not $script:ChatqIsWindows) { Write-ChatOverlayLog "the Rust host would not start - PowerShell's overlay is started instead" -Always }
    }
    $l = if ($script:ChatqIsWindows) { Get-ChatOverlayLaunch $path -Open $Open -UiExe $exe -Rust } else { Get-ChatOverlayLaunch $path -Open $Open }
    # in your home folder, never the caller's, escaped, and -EA Stop, for
    # the reasons in Start-ChatqWatcherProcess: the panel outlives the shell
    # or VS Code that started it, and every copy it restarts into
    $wd = [WildcardPattern]::Escape($HOME)
    try {
        # the Rust host's, where its own launcher could not: the hidden
        # PowerShell starts its exe and watches it
        if ($script:ChatqIsWindows) { Start-Process -FilePath $l.Exe -ArgumentList $l.Args -WindowStyle Hidden -WorkingDirectory $wd -EA Stop | Out-Null }
        else {
            New-ChatqDir $script:ChatqLogDir
            Start-Process -FilePath 'nohup' -ArgumentList (@($l.Exe) + $l.Args) -WorkingDirectory $wd -EA Stop `
                -RedirectStandardOutput (Join-Path $script:ChatqLogDir 'overlay.out') `
                -RedirectStandardError (Join-Path $script:ChatqLogDir 'overlay.err') | Out-Null
        }
    }
    catch {
        Write-Host "  cannot start the overlay: $($_.Exception.Message)" -ForegroundColor Yellow
        return $false
    }
    return $true
}

function Start-ChatOverlayHost {
    <#
    What a copy older than 0.12.0 runs to start its WPF host again onto this
    code (the launch text it sends names this, with CHATQ_ALLPARTS set). The
    WPF host is gone: Windows starts the Rust host (Start-ChatOverlayProcess),
    this returns at once and the process ends. Where that starts nothing, it
    throws what was said, for the launcher's catch to put in overlay.log.
    Off Windows it is the Mac's, as it always was, where the Mac's part is
    loaded: the loader's stand-in for the Mac's name calls this one back, so
    where only that stand-in is there it goes on to the Rust host's start, as
    the loader's own copy of this did. (Kept when
    the WPF overlay's file, where it was, went: an old copy's restart calls
    it by name; the loader defines a stand-in of the Mac's name where only
    CHATQ_OVERLAY is set.)
    #>
    param([string]$Open)
    Set-StrictMode -Off
    if (-not $script:ChatqIsWindows) {
        $mac = Get-Command Start-ChatOverlayMacHost -CommandType Function -EA SilentlyContinue
        if ($mac -and $mac.ScriptBlock.File -like '*overlay-mac.ps1') { Start-ChatOverlayMacHost; return }
    }
    # Write-Host is the information stream: what the launch said, kept apart from what it returns
    $out = @(Start-ChatOverlayProcess -Open $Open 6>&1)
    $ok = @($out | Where-Object { $_ -isnot [System.Management.Automation.InformationRecord] })
    if ($ok.Count -and $ok[-1] -eq $true) { return }
    $said = @($out | Where-Object { $_ -is [System.Management.Automation.InformationRecord] } | ForEach-Object { ([string]$_.MessageData).Trim() } | Where-Object { $_ })
    throw $(if ($said.Count) { $said -join ' / ' } else { 'the Rust host did not start' })
}

function Get-ChatOverlayRustArgs {
    # the Rust host's command line: --host and the data folder, -Open console
    # as --open console. A trailing \ would escape the closing quote.
    param([string]$Open = '')
    return '--host "' + ([string]$script:ChatqData).TrimEnd('\') + '"' + $(if ($Open) { " --open $Open" })
}

function Start-ChatOverlayRustExe {
    # the Rust host's exe, hidden, in your home folder (as Start-ChatOverlayProcess
    # starts a host): its process, or the message of a start that failed. Never throws.
    param([string]$UiExe, [string]$Open = '')
    if ($script:ChatOverlayRustSpawnSeam) { return (& $script:ChatOverlayRustSpawnSeam $UiExe $Open) }   # tests
    try {
        $p = Start-Process -FilePath $UiExe -ArgumentList (Get-ChatOverlayRustArgs $Open) -WindowStyle Hidden -WorkingDirectory ([WildcardPattern]::Escape($HOME)) -PassThru -EA Stop
        $null = $p.Handle   # Windows PowerShell 5.1 keeps ExitCode only once the handle is taken
        return $p
    }
    catch { return $_.Exception.Message }
}

function Wait-ChatOverlayRustStart {
    <#
    Watches the Rust host's start, -Proc (Start-ChatOverlayRustExe), until it
    holds overlay.lock or ends: '' where the start is good, else why not.
    Good: the lock is held (by it, or by a host already running); it exited 0,
    in its own order (it found one running, or gave up on its own count of
    unclean starts); or it exited otherwise after it had written its start
    to host-starts.json - it took the lock and then died, which its own
    count has. Not: it would not start, it exited before it took the lock (a
    missing DLL, an early panic, a quarantine), or took none in -Ms, and is
    then killed.
    #>
    param($Proc, [int]$Ms = $script:ChatOverlayRustWatchMs)
    if ($Proc -is [string]) { return "it would not start: $Proc" }
    $until = (Get-Date).AddMilliseconds($Ms)
    while ($true) {
        if (Test-ChatOverlayAlive) { return '' }
        if ($Proc.HasExited) {
            $code = [int]$Proc.ExitCode
            if ($code -eq 0) { return '' }
            $st = Read-ChatqJson (Get-ChatqNativeFile 'host-starts.json')
            if ($st -and $st.PSObject.Properties['starts'] -and @($st.starts | Where-Object { [string]$_.pid -eq [string]$Proc.Id }).Count) { return '' }
            return "it exited ($code) before it took the lock"
        }
        if ((Get-Date) -ge $until) { break }
        Start-Sleep -Milliseconds 100
    }
    try { $Proc.Kill() } catch {}
    return "it took no lock in $([Math]::Round($Ms / 1000, 1)) s"
}

function Watch-ChatOverlayRustStart {
    # what the hidden watcher runs (Get-ChatOverlayLaunch -Rust): $true where
    # the Rust host started; else a line in overlay.log - cyberdeck or the
    # next shell tries again - and $false. -UiExe, -Open and -Fallback: ignored,
    # there for the launch text of a copy older than 0.12.0, whose failed
    # start fell back to PowerShell's host.
    param($Proc, [string]$UiExe, [string]$Open = '', [switch]$Fallback)
    $why = Wait-ChatOverlayRustStart $Proc
    if (-not $why) { return $true }
    Write-ChatOverlayLog "the Rust host did not start ($why) - cyberdeck tries again" -Always
    return $false
}

function Stop-ChatOverlay {
    # $true once it has let go of its lock
    if (-not (Test-ChatOverlayAlive)) { return $true }
    Send-ChatOverlayCommand 'stop'
    $until = (Get-Date).AddMilliseconds($script:ChatOverlayStopWaitMs)
    while ((Get-Date) -lt $until) {
        Start-Sleep -Milliseconds 200
        if (-not (Test-ChatOverlayAlive)) { return $true }
    }
    return $false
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
    are on the card a rest on it brings up. On macOS and with -Print its
    newest prompt is under it instead.
    Chats the limit cut off are red, with when it resets; once it is
    over, the panel says how many it cut off and continues them if you say
    so (chatq -AutoContinue off only marks them). Queued prompts
    are rows too (purple), or ride on their chat's row when it is open. On
    Windows, a chat that finished a turn while you were elsewhere, since
    you last opened it from the overlay, has a small dot, cyan in the dark
    look and blue in the light - not one whose window was in front as it
    finished; macOS has no such dot, as it has no open chip to clear it.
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
    two minutes after the pointer leaves. Windows and macOS (untested);
    elsewhere -Print shows the same in the console. charlie, its name from
    0.10.11 to 0.11.10, still works. On Windows it is chatq-overlay.exe, the
    Rust host and its panel in one process, which the VS Code extension puts
    under bin/<version>/x86_64-pc-windows-msvc/ beside the script; a git
    checkout builds and stages it with powershell -File native\stage.ps1.
    With none there (a failed download; a checkout not staged since a bump)
    there is no overlay, and overlay.log says what to do. overlay.host and overlay.panel ps in config.json are ignored there.
    .PARAMETER Stop
    Close it.
    .PARAMETER Unlock
    Take the mouse, to drag it somewhere else. -Lock lets clicks through again.
    .PARAMETER Reset
    Back to the main screen's top-right corner.
    .PARAMETER Collapse
    Fold to the counts: how many chats wait, work or idle, and usage - marks with figures on Windows, one line of words elsewhere. In Character view only the quest list folds, to a title a project. -Expand undoes it.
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
    vscode (the default): VS Code's colour theme, as the extension writes it, the window last used deciding, and the dark look until it has (macOS draws it dark). Or dark (blue-black, cyan and gold), light, or system - following the OS's own light or dark setting.
    .PARAMETER Opacity
    How opaque the panel is, 0.3 to 1 - or as a percent, 30 to 100.
    .PARAMETER Width
    How wide the panel is on macOS, 260 to 800 (380 by default) - in pixels at 100% scaling. The Windows panel is as wide as a tile.
    .PARAMETER Rows
    How many chat rows it shows at most, 1 to 30 (8 by default); the rest are counted on a line of their own.
    .PARAMETER Compact
    on: one line a chat, no newest prompt under it - on macOS and with -Print. off (the default): the prompt line too. The Windows panel's row is its tile alone either way.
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
    On macOS and with -Print - lines (the default): usage as one line a provider. bars: a bar and a reset countdown per window. The Windows panel draws a thin bar per window, its figures on its card.
    .PARAMETER CopilotUsage
    off: no Copilot line, and gh is never run for it.
    .PARAMETER CodexUsage
    off: Codex's line only from what Codex wrote on its last run, and codex app-server is never started for it.
    .PARAMETER AntigravityUsage
    off: no Antigravity line, and agy is never run for usage.
    .PARAMETER HostCheck
    on: on Windows, a PowerShell checker runs beside the Rust host, about 130 MB while it does, and data/logs/overlay-check.log says what differs. off (the default): none. A running overlay starts again on the one chosen.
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
        [ValidateSet('on', 'off')][string]$HostCheck,
        [ValidateSet('on', 'off')][string]$ServiceStatus
    )
    Set-StrictMode -Off
    if ($Print) { Write-ChatOverlayPrint; return }
    $alive = Test-ChatOverlayAlive
    if ($Stop) {
        # A close by hand, kept against this sign-in: the overlay keeps its
        # own as it takes the stop (as the WPF Invoke-ChatOverlayVerb did), this one where
        # none runs. What stays closed is said only where the auto start
        # would otherwise have brought it back.
        $auto = (Get-ChatOverlayConfig).autoStart
        $until = " - it stays closed until you next sign in, or cyberdeck starts it"
        if (-not $alive) {
            $kept = Set-ChatOverlayClosed
            Write-Host "  the overlay is not running$(if ($kept -and $auto) { $until })" -ForegroundColor DarkGray
            return
        }
        if (Stop-ChatOverlay) {
            $after = if (-not $auto) { '' } elseif (Test-ChatOverlayClosedByHand) { $until } elseif (Test-ChatOverlayVsCodeOnly) { ' - the next VS Code window starts it again' } else { ' - the next shell or VS Code window starts it again' }
            Write-Host "  overlay closed$after" -ForegroundColor DarkGray
        }
        else { Write-Host '  asked the overlay to close - it has not yet; data/logs/overlay.log may say why' -ForegroundColor Yellow }
        return
    }
    $set = @{}
    # vscode is kept as the word: every reader but a shell's start takes it
    # as on (Test-ChatOverlayVsCodeOnly)
    if ($AutoStart) { $set.autoStart = if ($AutoStart -eq 'vscode') { 'vscode' } else { $AutoStart -eq 'on' } }
    if ($LiveUsage) { $set.liveUsage = ($LiveUsage -eq 'on') }
    if ($Theme) { $set.theme = $Theme.ToLowerInvariant() }
    if ($UsageView) { $set.usageView = $UsageView.ToLowerInvariant() }
    if ($CopilotUsage) { $set.copilotUsage = ($CopilotUsage -eq 'on') }
    if ($CodexUsage) { $set.codexUsage = ($CodexUsage -eq 'on') }
    if ($AntigravityUsage) { $set.antigravityUsage = ($AntigravityUsage -eq 'on') }
    # read raw by the Rust host (service.rs), at its start and again whenever
    # config.json changes - so a reload, never a restart
    if ($ServiceStatus) { $set.serviceStatus = ($ServiceStatus -eq 'on') }
    # a check day: read by the Rust host at its start only
    if ($HostCheck) { $set.hostCheck = ($HostCheck -eq 'on') }
    # compact is prompts off: the name from when full rows showed the prompt
    # everywhere - on macOS and in -Print they still do; the Windows panel's
    # row is its tile alone whichever (as the WPF Add-ChatOverlayTileRow drew it)
    if ($Compact) { $set.prompts = ($Compact -eq 'off') }
    if ($PSBoundParameters.ContainsKey('Opacity')) {
        $o = if ($Opacity -gt 1) { $Opacity / 100 } else { $Opacity }
        if ($o -lt 0.3 -or $o -gt 1) { Write-Host '  -Opacity takes 0.3 to 1, or 30 to 100 as a percent' -ForegroundColor Yellow; return }
        $set.opacity = [Math]::Round($o, 2)
    }
    # refused out of range rather than held to it, as -Opacity is: a typo
    # shows now, not as a panel of some other size
    if ($PSBoundParameters.ContainsKey('Width')) {
        if ($Width -lt 260 -or $Width -gt 800) { Write-Host '  -Width takes 260 to 800' -ForegroundColor Yellow; return }
        $set.width = $Width
    }
    if ($PSBoundParameters.ContainsKey('Rows')) {
        if ($Rows -lt 1 -or $Rows -gt 30) { Write-Host '  -Rows takes 1 to 30' -ForegroundColor Yellow; return }
        $set.maxRows = $Rows
    }
    if ($PSBoundParameters.ContainsKey('ChipDelay')) {
        if ($ChipDelay -lt 100 -or $ChipDelay -gt 3000) { Write-Host '  -ChipDelay takes 100 to 3000 milliseconds' -ForegroundColor Yellow; return }
        $set.chipDelayMs = $ChipDelay
    }
    if ($PSBoundParameters.ContainsKey('Recent')) {
        if ($Recent -lt 0 -or $Recent -gt 20) { Write-Host '  -Recent takes 0 to 20 - 0 for none' -ForegroundColor Yellow; return }
        $set.recent = $Recent
    }
    if ($PSBoundParameters.ContainsKey('Hotkey')) {
        try { $k = ConvertFrom-ChatOverlayHotkey $Hotkey }
        catch { Write-Host "  $($_.Exception.Message)" -ForegroundColor Yellow; return }
        $set.hotkey = if ($k) { $k.Text } else { 'none' }
    }
    if ($PSBoundParameters.ContainsKey('ConsoleHotkey')) {
        try { $k = ConvertFrom-ChatOverlayHotkey $ConsoleHotkey }
        catch { Write-Host "  $($_.Exception.Message)" -ForegroundColor Yellow; return }
        $set.consoleHotkey = if ($k) { $k.Text } else { 'none' }
    }
    if ($PSBoundParameters.ContainsKey('NextHotkey')) {
        try { $k = ConvertFrom-ChatOverlayHotkey $NextHotkey }
        catch { Write-Host "  $($_.Exception.Message)" -ForegroundColor Yellow; return }
        $set.nextHotkey = if ($k) { $k.Text } else { 'none' }
    }
    if ($set.Count) {
        Set-ChatOverlayConfig $set
        # on asked for by name: a close by hand no longer holds it off
        if ($set.autoStart) { Clear-ChatOverlayClosed }
        if ($set.ContainsKey('autoStart')) {
            # the extension's Overlay: start by itself reads these lines back
            if ($AutoStart -eq 'vscode') { Write-Host '  start with every VS Code window, not a shell: vscode' -ForegroundColor Green }
            else { Write-Host "  start with every shell and VS Code window: $AutoStart" -ForegroundColor Green }
        }
        if ($set.ContainsKey('liveUsage')) { Write-Host "  live usage: $LiveUsage" -ForegroundColor Green }
        if ($set.ContainsKey('hotkey')) { Write-Host "  hotkey: $($set.hotkey)" -ForegroundColor Green }
        if ($set.ContainsKey('consoleHotkey')) { Write-Host "  console hotkey: $($set.consoleHotkey)" -ForegroundColor Green }
        if ($set.ContainsKey('nextHotkey')) { Write-Host "  next hotkey: $($set.nextHotkey)" -ForegroundColor Green }
        if ($set.ContainsKey('theme')) { Write-Host "  theme: $($set.theme)" -ForegroundColor Green }
        if ($set.ContainsKey('opacity')) { Write-Host "  opacity: $([int]($set.opacity * 100))%" -ForegroundColor Green }
        if ($set.ContainsKey('width')) { Write-Host "  width: $($set.width)$(if ($script:ChatqIsWindows) { ' - for macOS; the panel here is as wide as a tile' })" -ForegroundColor Green }
        if ($set.ContainsKey('maxRows')) { Write-Host "  rows: $($set.maxRows) at most" -ForegroundColor Green }
        if ($set.ContainsKey('prompts')) { Write-Host "  compact rows: $Compact$(if ($script:ChatqIsWindows) { ' - for -Print; the panel''s row is its tile alone either way' } elseif ($Compact -eq 'on') { ' - one line a chat' } else { ' - each with its newest prompt' })" -ForegroundColor Green }
        if ($set.ContainsKey('chipDelayMs')) { Write-Host "  open chip: after a $($set.chipDelayMs) ms rest on a row" -ForegroundColor Green }
        if ($set.ContainsKey('recent')) { Write-Host "  recent chats: $(if ($set.recent) { "the newest $($set.recent) not open, under the open ones" } else { 'off' })" -ForegroundColor Green }
        if ($set.ContainsKey('usageView')) { Write-Host "  usage as $($set.usageView)$(if ($script:ChatqIsWindows) { ' - for -Print; the panel draws a thin bar a window' })" -ForegroundColor Green }
        if ($set.ContainsKey('copilotUsage')) { Write-Host "  Copilot usage: $CopilotUsage$(if ($CopilotUsage -eq 'on') { ' - through the GitHub CLI, gh, when it is logged in' })" -ForegroundColor Green }
        if ($set.ContainsKey('codexUsage')) { Write-Host "  Codex usage asked live: $CodexUsage$(if ($CodexUsage -eq 'on') { ' - through codex app-server, no turn spent' } else { ' - from what Codex wrote on its last run only' })" -ForegroundColor Green }
        if ($set.ContainsKey('antigravityUsage')) { Write-Host "  Antigravity usage: $AntigravityUsage$(if ($AntigravityUsage -eq 'on') { ' - through agy usage --json, no turn spent' } else { ' - agy is never run for usage' })" -ForegroundColor Green }
        if ($set.ContainsKey('serviceStatus')) {
            Write-Host "  service status: $ServiceStatus$(if ($ServiceStatus -eq 'on') { ' - status.claude.com, and status.openai.com with Codex installed, about every 2 minutes' } else { ' - nothing asked' })" -ForegroundColor Green
            if (-not $script:ChatqIsWindows) { Write-Host '  for the Rust host - Windows only' -ForegroundColor Yellow }
        }
        if ($set.ContainsKey('hostCheck')) {
            Write-Host "  host check: $HostCheck - $(if ($set.hostCheck) { 'a PowerShell checker beside the Rust host, about 130 MB while it runs' } else { 'none' })" -ForegroundColor Green
            if (-not $script:ChatqIsWindows) { Write-Host '  for the Rust host - Windows only' -ForegroundColor Yellow }
        }
        # a check day is read by the Rust host at its start only, so a
        # running one starts again onto it; every other setting is a reload
        $restart = $set.ContainsKey('hostCheck') -and $script:ChatqIsWindows
        if ($alive) { Send-ChatOverlayCommand $(if ($restart) { 'restart' } else { 'reload' }) }
    }
    $verbs = @()
    if ($Unlock) { $verbs += 'unlock' }
    if ($Lock) { $verbs += 'lock' }
    if ($Reset) { $verbs += 'reset' }
    if ($Collapse) { $verbs += 'collapse' }
    if ($Expand) { $verbs += 'expand' }
    if ($verbs) {
        if ($alive) { foreach ($v in $verbs) { Send-ChatOverlayCommand $v } }
        else {
            # not running: left the way the next start will read it (the
            # native panel has no lock and ignores -Lock and -Unlock)
            $st = Read-ChatOverlayState
            if ($Unlock) { $st.locked = $false }
            if ($Lock) { $st.locked = $true }
            if ($Reset) { $st.x = $null; $st.y = $null }
            if ($Collapse) { $st.collapsed = $true }
            if ($Expand) { $st.collapsed = $false }
            Save-ChatOverlayState $st
        }
        Write-Host "  $($verbs -join ', ')$(if (-not $alive) { ' - applies when it next starts' })" -ForegroundColor DarkGray
    }
    if ($Refresh) {
        # a wait the endpoint named: said here, not asked through
        $snapNow = Read-ChatqJson $script:ChatOverlayPath
        $held = if ($snapNow -and $snapNow.PSObject.Properties['header'] -and $snapNow.header.PSObject.Properties['liveHold'] -and $snapNow.header.liveHold) { [int64]$snapNow.header.liveHold } else { 0 }
        if ($held -gt [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()) {
            $until = [DateTimeOffset]::FromUnixTimeMilliseconds($held).LocalDateTime.ToString('HH:mm', [System.Globalization.CultureInfo]::InvariantCulture)
            Write-Host "  Claude's usage endpoint asked to wait until $until - asking earlier only gets refused again" -ForegroundColor Yellow
        }
        elseif ($alive) {
            Send-ChatOverlayCommand 'refresh'
            $cxSay = if ((Get-ChatOverlayConfig).codexUsage) { ' Codex is asked too.' } else { " Codex's moves only when Codex runs (-CodexUsage off)." }
            Write-Host "  asked Claude for usage now - it shows within a few seconds.$cxSay" -ForegroundColor DarkGray
        }
        else { Write-Host '  the overlay is not running - cyberdeck -Print asks once' -ForegroundColor DarkGray }
    }
    if ($Console) {
        if (-not $script:ChatqIsWindows) { Write-Host '  the console is Windows only for now - chatq, chatqlist and chatqrm do the same from a shell' -ForegroundColor Yellow; return }
        # Windows gives the focus to what the user started; a running overlay
        # only told to open it may just flash its taskbar button
        if ($alive) { [void](Grant-ChatOverlayHostFront); Send-ChatOverlayCommand 'console'; Write-Host '  the console opens beside the panel - the queue button on the panel''s bar closes it' -ForegroundColor DarkGray }
        elseif (Start-ChatOverlayProcess -Open 'console') { Write-Host '  starting the overlay with its console beside the panel - a few seconds; the queue button on the panel''s bar closes it' -ForegroundColor DarkGray }
        return
    }
    if ($set.Count -or $verbs -or $Refresh) { return }

    # Deferred: DEFERRED.md "The overlay on Linux"
    if (-not $script:ChatqIsWindows -and -not $script:ChatIsMac) {
        Write-Host '  the panel is Windows and macOS only - cyberdeck -Print shows the same here' -ForegroundColor Yellow
        return
    }
    if ($alive) {
        Send-ChatOverlayCommand 'show'
        Write-Host '  the overlay is running - shown' -ForegroundColor DarkGray
    }
    else {
        # asked for by name: shown, even if it was hidden when it last closed,
        # and a close by hand holds no longer - the overlay clears that as it
        # starts too, but a start that fails should not leave it
        $st = Read-ChatOverlayState
        if ($st.hidden -or $null -ne $st.closedSignIn) { $st.hidden = $false; $st.closedSignIn = $null; Save-ChatOverlayState $st }
        # and the Rust host's count of unclean starts: asked for by name, it
        # always tries (host-starts.json)
        Clear-ChatOverlayHostFuse
        if (-not (Start-ChatOverlayProcess)) { return }
        $up = $false
        for ($i = 0; $i -lt 40 -and -not $up; $i++) { Start-Sleep -Milliseconds 250; $up = Test-ChatOverlayAlive }
        if (-not $up) {
            Write-Host '  the overlay did not start - data/logs/overlay.log may say why' -ForegroundColor Yellow
            return
        }
        Write-Host '  overlay started - top right of the main screen' -ForegroundColor Green
        if ($script:ChatIsMac) { Write-Host '  macOS support is untested - TESTING.md lists what to check' -ForegroundColor DarkGray }
    }
    # the Rust host's panel has no lock: it takes every click
    if (Test-ChatOverlayRustPanel) { Write-Host '  drag its frame to move it, swipe a chat sideways and click its bin to delete it; its bar collapses, hides and closes it' -ForegroundColor DarkGray }
    else { Write-Host '  clicks go through it - the CQ menu bar item unlocks it to drag' -ForegroundColor DarkGray }
    # what comes back by itself, as config.json has it now
    # a close kept until the next sign-in is Windows' alone: a Mac's
    # sign-in is not looked for (Get-ChatqSignInAt)
    if ((Get-ChatOverlayConfig).autoStart -and $script:ChatqIsWindows) {
        Write-Host "  cyberdeck -Stop, or its x, closes it until you next sign in $($script:ChatqDot) -AutoStart off keeps it to when you start it" -ForegroundColor DarkGray
    }
    elseif ((Get-ChatOverlayConfig).autoStart) {
        Write-Host "  cyberdeck -Stop closes it $($script:ChatqDot) it starts again with every $(if (-not (Test-ChatOverlayVsCodeOnly)) { 'shell and ' })VS Code window unless -AutoStart off" -ForegroundColor DarkGray
    }
    else { Write-Host "  cyberdeck -Stop closes it $($script:ChatqDot) -AutoStart on brings it back with every shell and VS Code window" -ForegroundColor DarkGray }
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
    Set-StrictMode -Off
    cyberdeck -Console
}

#endregion
