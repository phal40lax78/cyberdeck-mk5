# Installs a build of this tool, from the working tree or from HEAD, on this
# PC: into the tool folder the profile loads (~/Tools/Chat-Session-Agent-Mk5
# by default), and as the VS Code extension. The Try and Install tasks run it.
#
#     powershell -NoProfile -ExecutionPolicy Bypass -File tools/install-local.ps1 -From Tree|Head [-Folder <dir>] [-NoBuild | -Packed]
#
# 1. tools/pack.ps1 -From <X> builds and packs the VSIX and writes its
#    pack.json (-NoBuild is passed on). Tree is the working tree, uncommitted
#    changes included; Head is HEAD alone, built in a clean worktree (and its
#    VSIX in dist/ is the Marketplace upload). -Packed packs nothing: it
#    installs the VSIX the last pack of <X> left (its pack.json), as the
#    Install task does after Package, and says in yellow when that VSIX's
#    commit is not HEAD.
# 2. The VSIX is unpacked (data/try/unpacked, data/package/unpacked, wiped
#    each run): what the folder gets is what the VSIX carries, not what this
#    checkout holds, so a Head install is HEAD exactly.
# 3. The source and the version change are printed: "<was> -> <v>", in
#    yellow DOWNGRADE when <v> is lower. A warning, not a refusal.
# 4. The payload's bin/<v>/<target>/ goes to the folder's, its
#    chatq-overlay.exe as chatqd.exe too (one exe, the watcher under that
#    name; a VSIX whose build.json does not say so is refused), and both names
#    also into bin/current/<target>/, made if need be: the one path of the
#    firewall rule, the token saver's hook and the Start menu's shortcut, as
#    setup.js stableExe puts them; the desk device's firmware, when the VSIX
#    has it, to bin/<v>/esp32s3-175c/; then src/, then the
#    loader last, in extension/setup.js copyPayload's order, so a run stopped
#    part way still loads the old loader whole. A file with the same bytes is
#    skipped; one that differs is copied beside it and renamed in, the old
#    one renamed aside to <name>.old-<n><ext> first - Windows lets a running
#    exe be renamed, so the overlay and the watcher keep running meanwhile.
#    One another program has open just then is tried again for 10 s.
#    Copies set aside by an earlier run go once nothing runs them.
# 5. The folder's data/build.json is the payload's: what `chatq` and the
#    next install say this build was made from. Nothing else in data/ is touched.
# 6. The folder's chatinstall runs in a fresh PowerShell: the watcher hands
#    over to the new copy after its job, the overlay restarts on it now, and
#    an overlay not running is started.
# 7. Other versions' bin/<x.y.z> folders go (never bin/current), as setup.js
#    pruneBin does: one with an exe running is kept, and so is one that
#    will not delete; each is said.
# 8. code --install-extension <vsix> --force replaces the installed
#    extension, and extensions.json must then name this version with its
#    folder there. VS Code missing from PATH is said and skipped.
# 9. A read-only look: the build's stamp, every running chatq-overlay.exe
#    and chatqd.exe with its path (an overlay from the folder but outside
#    its bin/<v> or bin/current is red and fails the run; one from outside
#    the folder is yellow), and whether both PowerShell profiles load the
#    folder's loader.
#
# The task restarts VS Code's extension host after this; other VS Code
# windows keep the old extension until reloaded.
#
# Never into a git checkout, nor into a folder holding something other than
# this tool (as setup.js refuses). This file is ASCII, for the reason
# tests/run-tests.ps1 gives.
param(
    [Parameter(Mandatory)][ValidateSet('Tree', 'Head')][string]$From,
    [string]$Folder = (Join-Path $HOME 'Tools\Chat-Session-Agent-Mk5'),
    [switch]$NoBuild,
    [switch]$Packed
)
$ErrorActionPreference = 'Stop'
trap { [Console]::Error.WriteLine("install: $($_.Exception.Message)"); exit 1 }

$repo = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'
$loaderName = 'Chat-Session-Agent-Mk5.ps1'
$extId = 'redaechan.chat-session-agent-mk5'
$Folder = [IO.Path]::GetFullPath($Folder)

function Get-LoaderVersion([string]$Path) {
    # as stage.ps1 and setup.js readVersion read it
    $text = [IO.File]::ReadAllText($Path, [Text.Encoding]::GetEncoding(28591))
    $m = [regex]::Match($text, '(?<![^\r\n])\$script:ChatVersion = ''(\d+\.\d+\.\d+)''')
    if ($m.Success) { return $m.Groups[1].Value }
    return $null
}

function Test-Same([string]$A, [string]$B) {
    (Get-Item -LiteralPath $A).Length -eq (Get-Item -LiteralPath $B).Length -and
    (Get-FileHash -LiteralPath $A).Hash -eq (Get-FileHash -LiteralPath $B).Hash
}

function Remove-SetAside([string]$Dir) {
    foreach ($old in @(Get-ChildItem -LiteralPath $Dir -File -EA SilentlyContinue | Where-Object { $_.Name -match '\.old-\d+(\.[^.]+)?$' })) {
        try { Remove-Item -LiteralPath $old.FullName -Force -EA Stop } catch {}
    }
}

function Install-File([string]$From, [string]$To, [int]$WaitMs = 10000) {
    # same bytes: left; else copied beside it, the old renamed aside, the
    # new renamed in - a running exe is renamed, never overwritten
    if ((Test-Path -LiteralPath $To) -and (Test-Same $From $To)) { return }
    $dir = Split-Path -Parent $To
    $null = New-Item -ItemType Directory -Path $dir -Force
    $new = "$To.new"
    Copy-Item -LiteralPath $From -Destination $new -Force
    if (Test-Path -LiteralPath $To) {
        $ext = [IO.Path]::GetExtension($To)
        $stem = $To.Substring(0, $To.Length - $ext.Length)
        $n = 1
        while (Test-Path -LiteralPath "$stem.old-$n$ext") { $n++ }
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($true) {
            try { [IO.File]::Move($To, "$stem.old-$n$ext"); break }
            catch {
                # "in use by another process" (ERROR_SHARING_VIOLATION) is mostly
                # a moment: a shell loading the part, an antivirus reading it
                if ($_.Exception.GetBaseException().HResult -ne 0x80070020 -or $clock.ElapsedMilliseconds -ge $WaitMs) {
                    Remove-Item -LiteralPath $new -Force -EA SilentlyContinue
                    throw "$To cannot be set aside - what holds it? ($($_.Exception.Message))"
                }
            }
            Start-Sleep -Milliseconds 200
        }
    }
    [IO.File]::Move($new, $To)
    Write-Host "  $To"
}

function Expand-Vsix([string]$Vsix, [string]$Dest) {
    # the VSIX unpacked into $Dest, wiped first; returns its payload folder
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    if (Test-Path -LiteralPath $Dest) { Remove-Item -LiteralPath $Dest -Recurse -Force }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Dest) -Force
    [IO.Compression.ZipFile]::ExtractToDirectory($Vsix, $Dest)
    return (Join-Path $Dest 'extension\payload')
}

function Install-Payload([string]$Payload, [string]$Folder, [string]$V, [string]$Loader = 'Chat-Session-Agent-Mk5.ps1', [string]$Triple = 'x86_64-pc-windows-msvc') {
    # the payload into the tool folder: bin, then src, then the loader last
    # (extension/setup.js copyPayload's order), then data/build.json
    $binFrom = [IO.Path]::Combine($Payload, 'bin', $V, $Triple)
    if (-not (Test-Path -LiteralPath $binFrom)) { throw "the VSIX has no bin\$V\$Triple - was it packed without the exe?" }
    # the VSIX's one exe is the panel and, named chatqd.exe, the watcher: a
    # VSIX that cannot give both is refused before anything is put
    $exe = Join-Path $binFrom 'chatq-overlay.exe'
    if (-not (Test-Path -LiteralPath $exe)) { throw "the VSIX has no chatq-overlay.exe in bin\$V\$Triple - was it packed without it?" }
    $cli = Join-Path $binFrom 'chatq-cli.exe'
    if (-not (Test-Path -LiteralPath $cli)) { throw "the VSIX has no chatq-cli.exe in bin\$V\$Triple - was it packed without it?" }
    $built = Join-Path $Payload 'build.json'
    if (-not (Test-Path -LiteralPath $built) -or -not ([IO.File]::ReadAllText($built) | ConvertFrom-Json).watcher) {
        throw "the VSIX's build.json does not say its chatq-overlay.exe is the watcher too - packed before it was one exe? Pack again"
    }
    $binTo = [IO.Path]::Combine($Folder, 'bin', $V, $Triple)
    Remove-SetAside $binTo
    foreach ($f in @(Get-ChildItem -LiteralPath $binFrom -File)) { Install-File $f.FullName (Join-Path $binTo $f.Name) }
    Install-File $exe (Join-Path $binTo 'chatqd.exe')
    # the desk device's firmware, in a VSIX that has one
    $board = [IO.Path]::Combine('bin', $V, 'esp32s3-175c')
    foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $Payload $board) -File -EA SilentlyContinue)) { Install-File $f.FullName ([IO.Path]::Combine($Folder, $board, $f.Name)) }
    # its stable copies, made where there were none, as setup.js stableExe does
    $curTo = [IO.Path]::Combine($Folder, 'bin', 'current', $Triple)
    Remove-SetAside $curTo
    foreach ($n in 'chatq-overlay.exe', 'chatqd.exe') { Install-File $exe (Join-Path $curTo $n) }
    Install-File $cli (Join-Path $curTo 'chatq-cli.exe')
    $srcTo = Join-Path $Folder 'src'
    Remove-SetAside $srcTo
    Remove-SetAside $Folder
    foreach ($f in @(Get-ChildItem -LiteralPath (Join-Path $Payload 'src') -File | Sort-Object Name)) { Install-File $f.FullName (Join-Path $srcTo $f.Name) }
    Install-File (Join-Path $Payload $Loader) (Join-Path $Folder $Loader)
    Remove-RetiredParts $Folder $Payload
    # a small file nothing runs, and data/ is the user's: copied, not set aside
    $dataTo = Join-Path $Folder 'data'
    $null = New-Item -ItemType Directory -Path $dataTo -Force
    Copy-Item -LiteralPath (Join-Path $Payload 'build.json') -Destination (Join-Path $dataTo 'build.json') -Force
}

function Remove-RetiredParts([string]$Folder, [string]$Payload) {
    # src/ files of releases before that this build has none of, by name, as
    # install.ps1 removes them: a PowerShell watcher from before is asked to
    # stop and waited for first; while it runs they stay
    $gone = @(@('agy-hub-run', 'agyhub', 'alerts', 'ask', 'ask-hook', 'auto-continue', 'chatrm', 'codex-appserver',
            'codex-sidebar-run', 'commands', 'console', 'core', 'host-work', 'icon', 'live-chats', 'native-step',
            'overlay', 'overlay-data', 'overlay-host', 'overlay-mac', 'overlay-step', 'overlay-windows', 'permit',
            'phone', 'phone-board', 'phone-down', 'phone-extras', 'phone-setup', 'phone-setup-ops', 'providers',
            'queue', 'watcher') | Where-Object {
            (Test-Path -LiteralPath (Join-Path $Folder "src\$_.ps1")) -and -not (Test-Path -LiteralPath (Join-Path $Payload "src\$_.ps1")) })
    if (-not $gone.Count) { return }
    $old = {
        $n = 0
        try { $n = [int]([IO.File]::ReadAllText((Join-Path $Folder 'data\watcher.pid'))).Trim() } catch {}
        # as install.ps1: a stale number is some terminal's by now, and the
        # watcher is the one that holds watcher.lock
        if ($n -le 0 -or $n -eq $PID) { return $false }
        $p = Get-Process -Id $n -ErrorAction SilentlyContinue
        if (-not ($p -and $p.ProcessName -match '^(powershell|pwsh)$')) { return $false }
        $lock = Join-Path $Folder 'data\watcher.lock'
        if (-not [IO.File]::Exists($lock)) { return $false }
        try { [IO.File]::Open($lock, 'Open', 'ReadWrite', 'None').Dispose(); return $false } catch { return $true }
    }
    if (& $old) {
        Write-Host '  asking the old PowerShell watcher to stop - after the job it is running, if any'
        [IO.File]::WriteAllText((Join-Path $Folder 'data\stop'), 'stop')
        $until = (Get-Date).AddMinutes(10)
        while ((& $old) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 500 }
        if (& $old) { Write-Host '  it is still running: the old files in src\ stay - install again later' -ForegroundColor Yellow; return }
    }
    foreach ($n in $gone) { Remove-Item -LiteralPath (Join-Path $Folder "src\$n.ps1") -Force -EA SilentlyContinue; Write-Host "  removed src\$n.ps1" }
}

function Remove-OldBins([string]$Folder, [string]$Keep, [string[]]$Running = @()) {
    # as setup.js pruneBin: a version folder that is not $Keep goes, unless an
    # exe in it runs (it is skipped whole, never renamed) or it will not
    # delete (renamed aside first, put back when the delete fails); bin/current
    # and anything else in bin/ stays
    $bin = Join-Path $Folder 'bin'
    foreach ($d in @(Get-ChildItem -LiteralPath $bin -Directory -EA SilentlyContinue | Where-Object { $_.Name -match '^\d+\.\d+\.\d+(\.prune)?$' -and $_.Name -ne $Keep })) {
        $prefix = $d.FullName.TrimEnd('\') + '\'
        $busy = @($Running | Where-Object { $_ -and $_.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase) })
        if ($busy.Count) { Write-Host "  kept bin\$($d.Name), in use: $($busy[0])" -ForegroundColor Yellow; continue }
        $aside = if ($d.Name.EndsWith('.prune')) { $d.FullName } else { $d.FullName + '.prune' }
        try { if ($aside -ne $d.FullName) { [IO.Directory]::Move($d.FullName, $aside) } }
        catch { Write-Host "  kept bin\$($d.Name), in use: $($_.Exception.Message)" -ForegroundColor Yellow; continue }
        try { Remove-Item -LiteralPath $aside -Recurse -Force -EA Stop; Write-Host "  removed bin\$($d.Name)" }
        catch {
            $back = ''
            if ($aside -ne $d.FullName) {
                try { [IO.Directory]::Move($aside, $d.FullName); $back = ', put back' }
                catch { $back = ", left as $aside" }
            }
            Write-Host "  kept bin\$($d.Name), would not delete: $($_.Exception.Message)$back" -ForegroundColor Yellow
        }
    }
}

function Get-RunningExes {
    # name and path of every running chatq-overlay.exe, chatqd.exe and chatq-cli.exe
    @(Get-CimInstance Win32_Process -Filter "Name='chatq-overlay.exe' OR Name='chatqd.exe' OR Name='chatq-cli.exe'" -EA SilentlyContinue |
        ForEach-Object { [pscustomobject]@{ Name = $_.Name; Path = $_.ExecutablePath } })
}

function Get-ListedExtension([string]$Json, [string]$Id) {
    # extensions.json's entry for $Id, or $null. Not @(... | ConvertFrom-Json):
    # 5.1 hands the array over as one object, which @() then nests, and a
    # filter over the nest tests the whole array of ids and returns all of it
    $all = $Json | ConvertFrom-Json
    foreach ($e in $all) {
        if ($e -and $e.identifier -and $e.identifier.id -ieq $Id) { return $e }
    }
    return $null
}

function Test-Under([string]$Path, [string[]]$Dirs) {
    foreach ($d in $Dirs) { if ($Path.StartsWith($d.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) { return $true } }
    return $false
}

function Get-OverlayFrom([string]$Path, [string[]]$Ok, [string]$Folder) {
    # 'ok' from the version installed, 'old' from another place in the folder
    # (the install gone wrong), 'other' from anywhere else - a cargo build,
    # another checkout - which is not this install's and fails no run
    if (Test-Under $Path $Ok) { return 'ok' }
    if (Test-Under $Path @($Folder)) { return 'old' }
    return 'other'
}

# the refusals come before anything is built
if ($Folder.TrimEnd('\') -ieq $repo.TrimEnd('\')) { throw "$Folder is this checkout - the profile can load it as it is" }
if (Test-Path -LiteralPath (Join-Path $Folder '.git')) { throw "$Folder is a git checkout - not installed over" }
$there = Join-Path $Folder $loaderName
$was = $null
if (Test-Path -LiteralPath $there) { $was = Get-LoaderVersion $there }
elseif ((Test-Path -LiteralPath $Folder) -and @(Get-ChildItem -LiteralPath $Folder -Force | Where-Object { $_.Name -notin 'data', 'bin', 'src' }).Count) {
    throw "$Folder holds something other than this tool - not installed over"
}

# 1. the VSIX: packed now, or (-Packed) the one the last pack left
if ($NoBuild -and $Packed) { throw '-NoBuild and -Packed together: -Packed builds nothing anyway' }
$banner = $null
$packDir = Join-Path $repo "data\$(if ($From -eq 'Tree') { 'try' } else { 'package' })"
$packJson = Join-Path $packDir 'pack.json'
if (-not $Packed) {
    $packArgs = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'pack.ps1'), '-From', $From)
    if ($NoBuild) { $packArgs += '-NoBuild' }
    & powershell @packArgs | ForEach-Object { Write-Host $_; if (-not $banner -and "$_" -like 'source:*') { $banner = "$_" } }
    if ($LASTEXITCODE -ne 0) { throw "tools\pack.ps1 failed (exit $LASTEXITCODE)" }
    if (-not (Test-Path -LiteralPath $packJson)) { throw "tools\pack.ps1 wrote no $packJson" }
}
elseif (-not (Test-Path -LiteralPath $packJson)) { throw "no $packJson - pack first (the Package task, or tools\pack.ps1 -From $From)" }
$pack = [IO.File]::ReadAllText($packJson, [Text.Encoding]::UTF8) | ConvertFrom-Json
$v = [string]$pack.version
if ($Packed) {
    if (-not (Test-Path -LiteralPath $pack.vsix)) { throw "$packJson names $($pack.vsix), which is gone - pack again" }
    $short = if ($pack.commit) { ([string]$pack.commit).Substring(0, 7) } else { 'unknown' }
    $banner = "packed: $($pack.vsix) ($v, $(if ($pack.dirty -eq $true) { "working tree $short + $($pack.changed) changed" } else { "commit $short" }))"
    # a VSIX packed before the last commit installs the old build: said, not refused
    $head = "$(& git -C $repo rev-parse HEAD)".Trim()
    if ($From -eq 'Head' -and $head -and $pack.commit -and $head -ne [string]$pack.commit) {
        Write-Host "install: this VSIX was packed from $short, HEAD is now $($head.Substring(0, 7)) - run Package first for HEAD" -ForegroundColor Yellow
    }
}

# 2. unpacked: what is installed is what the VSIX carries
$payload = Expand-Vsix $pack.vsix (Join-Path $packDir 'unpacked')
$stamp = [IO.File]::ReadAllText((Join-Path $payload 'build.json'), [Text.Encoding]::UTF8) | ConvertFrom-Json
if ($stamp.version -ne $v) { throw "the VSIX's build.json says $($stamp.version), pack.json says $v" }
$pv = Get-LoaderVersion (Join-Path $payload $loaderName)
if ($pv -ne $v) { throw "the VSIX's loader says $pv, pack.json says $v" }

# 3. what is being installed, and over what
if ($banner) { Write-Host $banner }
Write-Host "install: $(if ($was) { $was } else { 'nothing' }) -> $v in $Folder"
if ($was -and [version]$v -lt [version]$was) { Write-Host "install: DOWNGRADE - $v is lower than $was" -ForegroundColor Yellow }

# 4. and 5. bin, src, the loader, data/build.json
Install-Payload $payload $Folder $v $loaderName $target

# 6. the folder's own chatinstall, then the overlay up
& powershell -NoProfile -ExecutionPolicy Bypass -Command ". '$($there -replace "'", "''")'; chatinstall; if (-not (Test-ChatqLockHeld (Get-ChatShellPaths).OverlayLock)) { cyberdeck }"
# the files are in either way: a failure here is the restart's, said above
if ($LASTEXITCODE) { Write-Host "install: chatinstall ended with exit $LASTEXITCODE - see above" -ForegroundColor Yellow }

# 7. other versions' bin folders, but not those a running exe is in
Remove-OldBins $Folder $v @(Get-RunningExes | ForEach-Object { $_.Path })

# 8. the extension
$bad = $false
$code = Get-Command code -EA SilentlyContinue | Select-Object -First 1
if (-not $code) { Write-Host 'install: code is not on PATH - the extension not installed' -ForegroundColor Yellow }
else {
    & $code.Source --install-extension $pack.vsix --force
    if ($LASTEXITCODE -ne 0) { Write-Host "install: code --install-extension failed (exit $LASTEXITCODE)" -ForegroundColor Red; $bad = $true }
    else {
        $extRoot = Join-Path $HOME '.vscode\extensions'
        $listed = $null
        try { $listed = Get-ListedExtension ([IO.File]::ReadAllText((Join-Path $extRoot 'extensions.json'), [Text.Encoding]::UTF8)) $extId } catch {}
        $rel = if ($listed -and $listed.relativeLocation) { [string]$listed.relativeLocation } else { "$extId-$v" }
        if (-not $listed -or $listed.version -ne $v -or -not (Test-Path -LiteralPath (Join-Path $extRoot $rel))) {
            Write-Host "install: extensions.json does not list $extId $v with its folder ($(if ($listed) { "it lists $($listed.version)" } else { 'no entry' }))" -ForegroundColor Red
            $bad = $true
        }
        else { Write-Host "install: extension $v installed ($rel)" }
    }
}

# 9. what is running, read only
$short = if ($stamp.commit) { ([string]$stamp.commit).Substring(0, 7) } else { 'unknown' }
if ($stamp.dirty -eq $true) { Write-Host "install: build is working tree $short + $($stamp.changed) changed" }
else { Write-Host "install: build is commit $short" }
$ok = @((Join-Path $Folder "bin\$v"), (Join-Path $Folder 'bin\current'))
$overlays = 0
foreach ($p in @(Get-RunningExes)) {
    if (-not $p.Path) { Write-Host "  $($p.Name): path unreadable" -ForegroundColor Yellow; continue }
    if ($p.Name -ieq 'chatq-overlay.exe') {
        $overlays++
        switch (Get-OverlayFrom $p.Path $ok $Folder) {
            'ok' { Write-Host "  $($p.Name): $($p.Path)" }
            'old' { Write-Host "  $($p.Name): $($p.Path) - not from $Folder\bin\$v" -ForegroundColor Red; $bad = $true }
            default { Write-Host "  $($p.Name): $($p.Path) - another copy, not this install's" -ForegroundColor Yellow }
        }
    }
    elseif (Test-Under $p.Path $ok) { Write-Host "  $($p.Name): $($p.Path)" }
    else { Write-Host "  $($p.Name): $($p.Path) - elsewhere (an old one may be finishing)" -ForegroundColor Yellow }
}
if (-not $overlays) { Write-Host '  no chatq-overlay.exe running' -ForegroundColor Yellow }
$docs = [Environment]::GetFolderPath('MyDocuments')
foreach ($prof in @(@('Windows PowerShell 5.1', (Join-Path $docs 'WindowsPowerShell\Microsoft.PowerShell_profile.ps1')), @('PowerShell 7', (Join-Path $docs 'PowerShell\Microsoft.PowerShell_profile.ps1')))) {
    $text = if (Test-Path -LiteralPath $prof[1]) { [IO.File]::ReadAllText($prof[1]) } else { '' }
    if ($text.IndexOf($there, [StringComparison]::OrdinalIgnoreCase) -ge 0) { Write-Host "  profile $($prof[0]): loads $there" }
    else { Write-Host "  profile $($prof[0]) does not load $there" -ForegroundColor Yellow }
}
# Try and Install leave the window alone: a reload stops the chats in it
Write-Host "install: $v in $Folder. The overlay and watcher run the new copy; VS Code's windows were NOT reloaded and keep the old extension until they are - after an extension/ change run the 'Reload window' task."
if ($bad) { exit 1 }
