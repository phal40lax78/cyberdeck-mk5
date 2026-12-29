# Cyberdeck Mk.5 one-line installer
#
#   iex (irm https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/install.ps1)
#
# Downloads the tool - Chat-Session-Agent-Mk5.ps1 and the src/ folder it loads -
# to a real folder and dot-sources it from there. It has to reach disk first:
# the script finds data/ and the line it writes into $PROFILE from its own file
# path, and the background watcher it starts re-loads the file by that path -
# running it out of memory leaves all three empty.
#
# One zip of the repo, never the files one by one: raw.githubusercontent.com
# caches each file on its own for minutes after a push, so files fetched singly
# can come from two versions - and a loader from one with parts from the other
# fails in ways that point nowhere near the cause. A zip is one commit.
#
# Under iex this runs in the caller's scope, which is the point - the dot-source
# at the end then lands the commands in the session you typed from. That also
# means it must not set $ErrorActionPreference or leave variables behind, and it
# cannot wrap itself in & { }, which would dot-source into a scope about to go.
#
# The zip holds no exe. On Windows the native one comes from the GitHub release
# of the version the zip holds, checked against its SHA256SUMS, and is put
# twice: as chatqd.exe (the watcher) and chatq-overlay.exe (the panel), one
# file that does what its name says. When it cannot be had the install goes on,
# with no watcher, so nothing queued is sent, and no overlay. On a Mac the same
# with its one universal exe, as chatqd and chatq-overlay.
#
# Set CHAT_MANAGER_DIR beforehand to install somewhere other than
# ~/Tools/Chat-Session-Agent-Mk5. Where that does not exist and the folder
# from before 0.11.11, ~/Tools/Charlie-and-the-chat-factory, holds the tool,
# that one is updated, data/ and all (Get-ChatDefaultRoot decides the same).
#
# Set CHAT_MANAGER_VERSION = '1.2.3' to install that release instead of main,
# scripts and exes both: the way back from a release that does not work.

if (Get-Variable -Name IsLinux -ValueOnly -ErrorAction SilentlyContinue) {
    Write-Host '  Cyberdeck Mk.5 runs on Windows and Mac only for now - not on Linux. Nothing was installed.' -ForegroundColor Yellow
    return
}

$chatManagerUrl = 'https://github.com/phal40lax78/cyberdeck-mk5/archive/refs/heads/main.zip'
if ($env:CHAT_MANAGER_VERSION) {
    $chatManagerUrl = & {
        param($Url, $Version)
        if ($Version -notmatch '^v?(\d+\.\d+\.\d+)$') { return }
        $Url -replace 'heads/main\.zip$', "tags/v$($Matches[1]).zip"
    } $chatManagerUrl $env:CHAT_MANAGER_VERSION
    if (-not $chatManagerUrl) {
        Write-Host "  CHAT_MANAGER_VERSION is not a version like 1.2.3 - nothing was installed" -ForegroundColor Yellow
        Remove-Variable chatManagerUrl -ErrorAction SilentlyContinue
        return
    }
}
$chatManagerDir = if ($env:CHAT_MANAGER_DIR) { $env:CHAT_MANAGER_DIR } else { Join-Path (Join-Path $HOME 'Tools') 'Chat-Session-Agent-Mk5' }
$chatManagerWas = Join-Path (Join-Path $HOME 'Tools') 'Charlie-and-the-chat-factory'
if (-not $env:CHAT_MANAGER_DIR -and -not (Test-Path -LiteralPath $chatManagerDir) -and
    @('data', 'Charlie-and-the-chat-factory.ps1', 'Chat-Session-Agent-Mk5.ps1' | Where-Object { Test-Path -LiteralPath (Join-Path $chatManagerWas $_) })) {
    $chatManagerDir = $chatManagerWas
}
# in full: .NET, which the exes' part below uses, does not know PowerShell's ~
# or its current folder
$chatManagerDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($chatManagerDir)
$chatManagerFile = Join-Path $chatManagerDir 'Chat-Session-Agent-Mk5.ps1'
# in data/, like every file the tool writes, and gone once copied out
$chatManagerTmp = Join-Path (Join-Path $chatManagerDir 'data') 'download'

# an untouched 5.1 may still default to TLS 1.0, which GitHub refuses - add
# 1.2 rather than replacing whatever is already enabled
if ([Net.ServicePointManager]::SecurityProtocol -notmatch 'Tls12') {
    [Net.ServicePointManager]::SecurityProtocol =
    [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
}

if (Test-Path -LiteralPath $chatManagerTmp) { Remove-Item -LiteralPath $chatManagerTmp -Recurse -Force -ErrorAction Stop }
New-Item -ItemType Directory -Path $chatManagerTmp -Force -ErrorAction Stop | Out-Null
Write-Host "  downloading Cyberdeck Mk.5 -> $chatManagerDir" -ForegroundColor DarkGray
Invoke-WebRequest $chatManagerUrl -OutFile (Join-Path $chatManagerTmp 'main.zip') -UseBasicParsing -ErrorAction Stop
Expand-Archive -LiteralPath (Join-Path $chatManagerTmp 'main.zip') -DestinationPath $chatManagerTmp -Force -ErrorAction Stop
# src/ before the file that loads it: stopped between the two, a copy from
# before src/ existed still loads whole, since it reads nothing there. The
# zip's one folder is the repo's name and the branch, whichever name the
# repo has had.
$chatManagerFrom = @(Get-ChildItem -LiteralPath $chatManagerTmp -Directory -ErrorAction Stop)[0].FullName
# The exes before the scripts, so the new loader finds its own version's when it
# first looks (native/SPEC.md 4.7). In & { }, as nothing here is for the session:
# what it sets is gone with it. Nothing in it throws.
# Deferred: DEFERRED.md "Signing chatq-overlay.exe" - no signature to check yet
if ($env:OS -eq 'Windows_NT') {
    & {
        param($Root, $From, $Tmp, $Releases, $Ask)
        $ErrorActionPreference = 'Stop'
        # 5.1 redraws its progress bar so often that a download takes minutes
        $ProgressPreference = 'SilentlyContinue'
        $target = 'x86_64-pc-windows-msvc'
        $hash = { param($f) [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($f))) -replace '-' }
        # As stableExe in extension/setup.js: Windows will not write over an exe
        # that runs but lets it be renamed, so a different one there goes aside
        # to <name>.old-<n>.exe, which a later install deletes
        # a copy or rename Windows refuses while something holds the file for a
        # moment (a virus scanner): tried again, 100 ms doubling to 3.2 s
        $retry = {
            param($do)
            for ($ms = 100; ; $ms *= 2) {
                try { & $do; return }
                catch {
                    $e = $_.Exception.GetBaseException()
                    if ($ms -gt 3200 -or -not ($e -is [IO.IOException] -or $e -is [UnauthorizedAccessException])) { throw }
                    Start-Sleep -Milliseconds $ms
                }
            }
        }
        $put = {
            param($a, $b)
            $dir = [IO.Path]::GetDirectoryName($b)
            $stem = [IO.Path]::GetFileNameWithoutExtension($b)
            $ext = [IO.Path]::GetExtension($b)
            if (-not [IO.File]::Exists($b) -or (& $hash $a) -ne (& $hash $b)) {
                [void][IO.Directory]::CreateDirectory($dir)
                & $retry { Copy-Item -LiteralPath $a -Destination "$b.new" -Force -ErrorAction Stop }
                if ([IO.File]::Exists($b)) {
                    $n = 1
                    while ([IO.File]::Exists("$dir\$stem.old-$n$ext")) { $n++ }
                    & $retry { [IO.File]::Move($b, "$dir\$stem.old-$n$ext") }
                    try { & $retry { [IO.File]::Move("$b.new", $b) } }
                    catch { & $retry { [IO.File]::Move("$dir\$stem.old-$n$ext", $b) }; throw }
                }
                else { & $retry { [IO.File]::Move("$b.new", $b) } }
            }
            Get-ChildItem -LiteralPath $dir -Filter "$stem.old-*$ext" | Remove-Item -Force -ErrorAction SilentlyContinue
        }
        $why = ''
        $sums = ''
        $v = ''
        try {
            $v = [regex]::Match([IO.File]::ReadAllText((Join-Path $From 'Chat-Session-Agent-Mk5.ps1')), '(?m)^\$script:ChatVersion = ''(\d+\.\d+\.\d+)''').Groups[1].Value
            Write-Host "  downloading chatq-overlay.exe $v, which is chatqd.exe too" -ForegroundColor DarkGray
            Invoke-WebRequest "$Releases/v$v/SHA256SUMS" -OutFile (Join-Path $Tmp 'SHA256SUMS') -UseBasicParsing
            $sums = [IO.File]::ReadAllText((Join-Path $Tmp 'SHA256SUMS'))
        }
        catch { $why = "no release $v to download from: $($_.Exception.Message)" }
        $out = Join-Path $Tmp 'exe'
        try {
            if ($why) { throw $why }
            $zip = "chatq-overlay-$v-$target.zip"
            $sum = [regex]::Match($sums, '(?m)^([0-9a-fA-F]{64}) [ *]' + [regex]::Escape($zip) + '\r?$').Groups[1].Value
            if (-not $sum) { throw "release $v has no $zip" }
            $file = Join-Path $Tmp $zip
            Invoke-WebRequest "$Releases/v$v/$zip" -OutFile $file -UseBasicParsing
            if ((& $hash $file) -ne $sum) { throw "$zip is not what SHA256SUMS says" }
            Expand-Archive -LiteralPath $file -DestinationPath $out -Force
            & $put (Join-Path $out 'THIRD-PARTY-NOTICES.html') "$Root\bin\$v\$target\THIRD-PARTY-NOTICES.html"
        }
        catch { $why = $_.Exception.Message }
        # each asked its version before it replaces anything: one Windows blocks
        # leaves the one already here
        $bad = @{}
        foreach ($leaf in 'chatq-cli', 'chatq-overlay') {
            $exe = Join-Path $out "$leaf.exe"
            if ($why -or -not [IO.File]::Exists($exe)) { continue }
            try {
                $said = "$(& $Ask $exe)".Trim()
                if ($said -ne "$leaf $v") { throw "it said '$said'" }
            }
            catch { $bad[$leaf] = "Windows did not run the downloaded $leaf.exe as $v (it is not signed - see 'Windows blocks the program' in the guide): $($_.Exception.Message)" }
        }
        # each name on its own: one that runs and cannot be replaced does not
        # keep the other back
        # chatq-cli, the console program the chat* commands run, is its own exe
        foreach ($name in 'chatqd', 'chatq-overlay', 'chatq-cli') {
            try {
                if ($why) { throw $why }
                # a release with a chatqd zip of its own holds the panel alone
                # in this one, which under chatqd's name is no watcher. A loader
                # pushed before its next version is released names such a one
                if ($name -eq 'chatqd' -and $sums.Contains("chatqd-$v-$target.zip")) { throw "release $v has a chatqd zip of its own: its chatq-overlay.exe is the panel alone" }
                $leaf = if ($name -eq 'chatq-cli') { 'chatq-cli' } else { 'chatq-overlay' }
                $exe = Join-Path $out "$leaf.exe"
                if (-not [IO.File]::Exists($exe)) { throw "release $v has no $name.exe" }
                if ($bad[$leaf]) { throw $bad[$leaf] }
                & $put $exe "$Root\bin\$v\$target\$name.exe"
                # the copy whose path no release moves, for the firewall rule and
                # the token saver's hook; the launch does without it
                try { & $put $exe "$Root\bin\current\$target\$name.exe" }
                catch { Write-Host "  could not replace bin\current\$target\$name.exe: $($_.Exception.Message)" -ForegroundColor DarkGray }
            }
            catch {
                Write-Host "  $(if ([IO.File]::Exists("$Root\bin\$v\$target\$name.exe")) { "$name.exe $v not downloaded again - the one already here stays" } elseif ($name -eq 'chatqd') { 'watcher unavailable - nothing queued is sent until it is installed' } elseif ($name -eq 'chatq-cli') { 'chatq-cli unavailable - every command will say it is missing' } else { 'overlay unavailable - there is no panel until it is installed' })" -ForegroundColor Yellow
                Write-Host "    $($_.Exception.Message)" -ForegroundColor DarkGray
                Write-Host '    run the installer again to try again' -ForegroundColor DarkGray
            }
        }
        # each started once, so one Windows blocks (they are not signed) is
        # said here and not at the first command
        foreach ($name in 'chatq-cli', 'chatq-overlay') {
            $exe = "$Root\bin\$v\$target\$name.exe"
            if (-not $v -or -not [IO.File]::Exists($exe)) { continue }
            try {
                $null = & $exe --version
                if ($LASTEXITCODE) { throw "it ended with $LASTEXITCODE" }
            }
            catch {
                Write-Host "  $name.exe is missing or Windows blocked it (it is not signed). See 'Windows blocks the program' in the guide, or run chatdoctor." -ForegroundColor Yellow
                Write-Host "    ${exe}: $($_.Exception.Message)" -ForegroundColor DarkGray
            }
        }
    } $chatManagerDir $chatManagerFrom $chatManagerTmp ($chatManagerUrl -replace '/archive/.*$', '/releases/download') { param($f) & $f --version }
}
# The Mac's: two universal files, chatq-overlay and chatq-cli, in the
# release's own zip, checked against SHA256SUMS, against the build.json inside it, for both its slices, and by
# asking it its version, which this machine can. It is put under both names by
# a copy made beside the target and moved over it, so what runs keeps its old
# file; Invoke-WebRequest and the copy set no quarantine attribute. The last
# two arguments are chmod and the version question, for the tests.
elseif ($IsMacOS) {
    & {
        param($Root, $From, $Tmp, $Releases, $Chmod, $Ask)
        $ErrorActionPreference = 'Stop'
        $ProgressPreference = 'SilentlyContinue'
        $target = 'universal-apple-darwin'
        $hash = { param($f) [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($f))) -replace '-' }
        # cafebabe, big-endian: the count, then 20 bytes a slice, its cpu type first
        $slices = {
            param($f)
            $b = [IO.File]::ReadAllBytes($f)
            $u = { param($at) [long]$b[$at] * 16777216 + [long]$b[$at + 1] * 65536 + [long]$b[$at + 2] * 256 + $b[$at + 3] }
            if ($b.Length -lt 48 -or (& $u 0) -ne 3405691582) { return $false }
            $n = & $u 4
            if ($n -lt 2 -or $n -gt 8 -or $b.Length -lt 8 + 20 * $n) { return $false }
            $cpus = @()
            for ($i = 0; $i -lt $n; $i++) {
                if ((& $u (16 + 20 * $i)) + (& $u (20 + 20 * $i)) -gt $b.Length) { return $false }
                $cpus += & $u (8 + 20 * $i)
            }
            $cpus -contains 16777228 -and $cpus -contains 16777223
        }
        $put = {
            param($a, $b, $exec)
            $dir = [IO.Path]::GetDirectoryName($b)
            [void][IO.Directory]::CreateDirectory($dir)
            $new = "$b.new"
            Copy-Item -LiteralPath $a -Destination $new -Force
            if ($exec) { & $Chmod $new }
            if ([IO.File]::Exists($b)) { [IO.File]::Replace($new, $b, [NullString]::Value) } else { [IO.File]::Move($new, $b) }
        }
        $v = ''
        try {
            $v = [regex]::Match([IO.File]::ReadAllText((Join-Path $From 'Chat-Session-Agent-Mk5.ps1')), '(?m)^\$script:ChatVersion = ''(\d+\.\d+\.\d+)''').Groups[1].Value
            Write-Host "  downloading chatq-overlay $v, which is chatqd too" -ForegroundColor DarkGray
            Invoke-WebRequest "$Releases/v$v/SHA256SUMS" -OutFile (Join-Path $Tmp 'SHA256SUMS') -UseBasicParsing
            $zip = "chatq-overlay-$v-$target.zip"
            $sum = [regex]::Match([IO.File]::ReadAllText((Join-Path $Tmp 'SHA256SUMS')), '(?m)^([0-9a-fA-F]{64}) [ *]' + [regex]::Escape($zip) + '\r?$').Groups[1].Value
            if (-not $sum) { throw "release $v has no $zip" }
            $file = Join-Path $Tmp $zip
            Invoke-WebRequest "$Releases/v$v/$zip" -OutFile $file -UseBasicParsing
            if ((& $hash $file) -ne $sum) { throw "$zip is not what SHA256SUMS says" }
            $out = Join-Path $Tmp 'exe'
            Expand-Archive -LiteralPath $file -DestinationPath $out -Force
            $exe = Join-Path $out 'chatq-overlay'
            $built = [IO.File]::ReadAllText((Join-Path $out 'build.json')) | ConvertFrom-Json
            if ($built.version -ne $v) { throw "$zip holds version $($built.version), not $v" }
            if ((& $hash $exe) -ne $built.sha256) { throw "$zip holds another chatq-overlay than its build.json says" }
            if (-not (& $slices $exe)) { throw "$zip holds no universal chatq-overlay: it needs arm64 and x86_64" }
            $cli = Join-Path $out 'chatq-cli'
            if (-not [IO.File]::Exists($cli) -or (& $hash $cli) -ne $built.cliSha256) { throw "$zip holds another chatq-cli than its build.json says" }
            if (-not (& $slices $cli)) { throw "$zip holds no universal chatq-cli: it needs arm64 and x86_64" }
            foreach ($f in $exe, $cli) {
                & $Chmod $f
                $leaf = [IO.Path]::GetFileName($f)
                $said = "$(& $Ask $f)".Trim()
                if ($said -ne "$leaf $v") { throw "macOS did not run the downloaded $leaf as $v (it said '$said')" }
            }
            & $put (Join-Path $out 'THIRD-PARTY-NOTICES.html') "$Root/bin/$v/$target/THIRD-PARTY-NOTICES.html" $false
            foreach ($name in 'chatqd', 'chatq-overlay') {
                & $put $exe "$Root/bin/$v/$target/$name" $true
                & $put $exe "$Root/bin/current/$target/$name" $true
            }
            & $put $cli "$Root/bin/$v/$target/chatq-cli" $true
            & $put $cli "$Root/bin/current/$target/chatq-cli" $true
        }
        catch {
            Write-Host "  $(if ([IO.File]::Exists("$Root/bin/$v/$target/chatq-overlay")) { "chatq-overlay $v not downloaded again - the one already here stays" } else { 'overlay and watcher unavailable - nothing queued is sent until they are installed' })" -ForegroundColor Yellow
            Write-Host "    $($_.Exception.Message)" -ForegroundColor DarkGray
            Write-Host '    run the installer again to try again' -ForegroundColor DarkGray
        }
    } $chatManagerDir $chatManagerFrom $chatManagerTmp ($chatManagerUrl -replace '/archive/.*$', '/releases/download') { param($f) & /bin/chmod 755 $f } { param($f) & $f --version }
}
# An update whose programs could not be put leaves the version that worked,
# whole: the new scripts would find none of their own, and do nothing
$chatManagerKept = & {
    param($Root, $From, $Target, $Suffix)
    $read = {
        param($f)
        if ([IO.File]::Exists($f)) { [regex]::Match([IO.File]::ReadAllText($f), '(?m)^\$script:ChatVersion = ''(\d+\.\d+\.\d+)''').Groups[1].Value }
    }
    $new = & $read (Join-Path $From 'Chat-Session-Agent-Mk5.ps1')
    $old = & $read (Join-Path $Root 'Chat-Session-Agent-Mk5.ps1')
    # one before chatq-cli worked in PowerShell alone: kept as any other is
    if (-not $old -or $old -eq $new) { return }
    foreach ($name in 'chatq-cli', 'chatqd') {
        if (-not [IO.File]::Exists("$Root/bin/$new/$Target/$name$Suffix")) {
            Write-Host "  the update to $new stopped: $name$Suffix could not be put - $old stays as it was" -ForegroundColor Yellow
            return $true
        }
    }
} $chatManagerDir $chatManagerFrom $(if ($env:OS -eq 'Windows_NT') { 'x86_64-pc-windows-msvc' } else { 'universal-apple-darwin' }) $(if ($env:OS -eq 'Windows_NT') { '.exe' } else { '' })
if ($chatManagerKept) {
    Remove-Item -LiteralPath $chatManagerTmp -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Variable chatManagerUrl, chatManagerDir, chatManagerFile, chatManagerTmp, chatManagerFrom, chatManagerWas, chatManagerKept -ErrorAction SilentlyContinue
    return
}
New-Item -ItemType Directory -Path (Join-Path $chatManagerDir 'src') -Force -ErrorAction Stop | Out-Null
Copy-Item -Path (Join-Path (Join-Path $chatManagerFrom 'src') '*.ps1') -Destination (Join-Path $chatManagerDir 'src') -Force -ErrorAction Stop
Copy-Item -LiteralPath (Join-Path $chatManagerFrom 'Chat-Session-Agent-Mk5.ps1') -Destination $chatManagerFile -Force -ErrorAction Stop
# src/ files of releases before, which this one has none of. Only these names,
# never another file there and nothing in data/ but the stop asked of a
# PowerShell watcher from before, which is waited for first
& {
    param($Root, $From)
    $gone = @(@('agy-hub-run', 'agyhub', 'alerts', 'ask', 'ask-hook', 'auto-continue', 'chatrm', 'codex-appserver',
        'codex-sidebar-run', 'commands', 'console', 'core', 'host-work', 'icon', 'live-chats', 'native-step',
        'overlay', 'overlay-data', 'overlay-host', 'overlay-mac', 'overlay-step', 'overlay-windows', 'permit', 'phone',
        'phone-board', 'phone-down', 'phone-extras', 'phone-setup', 'phone-setup-ops', 'providers', 'queue', 'watcher') | Where-Object {
            (Test-Path -LiteralPath (Join-Path $Root "src/$_.ps1")) -and -not (Test-Path -LiteralPath (Join-Path $From "src/$_.ps1")) })
    if (-not $gone.Count) { return }
    $old = {
        $n = 0
        try { $n = [int]([IO.File]::ReadAllText((Join-Path $Root 'data/watcher.pid'))).Trim() } catch {}
        # watcher.pid can be long stale and its number some terminal's by now,
        # this one's even: the watcher is the one that holds watcher.lock
        if ($n -le 0 -or $n -eq $PID) { return $false }
        $p = Get-Process -Id $n -ErrorAction SilentlyContinue
        if (-not ($p -and $p.ProcessName -match '^(powershell|pwsh)$')) { return $false }
        $lock = Join-Path $Root 'data/watcher.lock'
        if (-not [IO.File]::Exists($lock)) { return $false }
        try { [IO.File]::Open($lock, 'Open', 'ReadWrite', 'None').Dispose(); return $false } catch { return $true }
    }
    if (& $old) {
        Write-Host '  asking the old PowerShell watcher to stop - after the job it is running, if any' -ForegroundColor DarkGray
        try { [IO.File]::WriteAllText((Join-Path $Root 'data/stop'), 'stop') } catch {}
        $until = (Get-Date).AddMinutes(10)
        while ((& $old) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 500 }
        if (& $old) {
            Write-Host '  it is still running: the old files in src/ stay - run the installer again later' -ForegroundColor Yellow
            return
        }
    }
    foreach ($n in $gone) { Remove-Item -LiteralPath (Join-Path $Root "src/$n.ps1") -Force -ErrorAction SilentlyContinue }
} $chatManagerDir $chatManagerFrom
Remove-Item -LiteralPath $chatManagerTmp -Recurse -Force -ErrorAction SilentlyContinue
# Other versions' exes, once the new scripts and an exe of theirs are in. A
# folder with an exe that runs stays whole, for the next install to take.
& {
    param($Bin, $Loader)
    $v = [regex]::Match([IO.File]::ReadAllText($Loader), '(?m)^\$script:ChatVersion = ''(\d+\.\d+\.\d+)''').Groups[1].Value
    if (-not $v -or -not @(Get-ChildItem -LiteralPath (Join-Path $Bin $v) -Recurse -File -Filter *.exe -ErrorAction SilentlyContinue).Count) { return }
    foreach ($d in @(Get-ChildItem -LiteralPath $Bin -Directory | Where-Object { $_.Name -match '^\d+\.\d+\.\d+(\.prune)?$' -and $_.Name -ne $v })) {
        try {
            foreach ($e in @(Get-ChildItem -LiteralPath $d.FullName -Recurse -File -Filter *.exe)) { [IO.File]::Open($e.FullName, 'Open', 'ReadWrite', 'None').Dispose() }
            Remove-Item -LiteralPath $d.FullName -Recurse -Force -ErrorAction Stop
        }
        catch { Write-Host "  kept bin\$($d.Name), in use" -ForegroundColor DarkGray }
    }
} (Join-Path $chatManagerDir 'bin') $chatManagerFile
# A Mac's: other versions' bin/ folders, once this version's exe is in. One
# that runs goes on running without its file.
if ($env:OS -ne 'Windows_NT' -and $IsMacOS) {
    & {
        param($Bin, $Loader)
        $v = [regex]::Match([IO.File]::ReadAllText($Loader), '(?m)^\$script:ChatVersion = ''(\d+\.\d+\.\d+)''').Groups[1].Value
        if (-not $v -or -not [IO.File]::Exists("$Bin/$v/universal-apple-darwin/chatq-overlay")) { return }
        Get-ChildItem -LiteralPath $Bin -Directory | Where-Object { $_.Name -match '^\d+\.\d+\.\d+(\.prune)?$' -and $_.Name -ne $v } |
            Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
    } (Join-Path $chatManagerDir 'bin') $chatManagerFile
}
# The loader's name before 0.11.11, there from an older install: a stand-in
# that loads this one, as extension/setup.js writes, so whatever still names
# it - a watcher of the old version starting itself again, a profile line
# chatinstall below has not rewritten yet - loads this copy
# Deferred: DEFERRED.md "The old name's alias and loader"
$chatManagerWas = Join-Path $chatManagerDir 'Charlie-and-the-chat-factory.ps1'
if (Test-Path -LiteralPath $chatManagerWas) {
    $chatManagerVer = [regex]::Match([System.IO.File]::ReadAllText($chatManagerFile), '(?m)^\$script:ChatVersion = ''(\d+\.\d+\.\d+)''').Groups[1].Value
    [System.IO.File]::WriteAllText($chatManagerWas, (@(
                "# Charlie-and-the-chat-factory.ps1 was the loader's name until 0.11.11; it is Chat-Session-Agent-Mk5.ps1 now.",
                '# This stand-in, which every update writes, loads that one for whatever still',
                '# names this file. chatinstall rewrites a profile line to the new name.',
                "`$script:ChatVersion = '$chatManagerVer'",
                ". ([System.IO.Path]::Combine(`$PSScriptRoot, 'Chat-Session-Agent-Mk5.ps1'))", '') -join "`r`n"))
}

. $chatManagerFile
chatinstall

Remove-Variable chatManagerUrl, chatManagerDir, chatManagerFile, chatManagerTmp, chatManagerFrom, chatManagerWas, chatManagerVer, chatManagerKept -ErrorAction SilentlyContinue
