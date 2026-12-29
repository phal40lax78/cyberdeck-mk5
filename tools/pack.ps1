# Packs a VSIX of this tool from the working tree or from HEAD, and says
# which it was. install-local.ps1 and the Package tasks run it.
#
#     powershell -NoProfile -ExecutionPolicy Bypass -File tools/pack.ps1 -From Tree|Head [-ChatManager] [-NoBuild] [-Remote]
#
# -From Tree: the working tree as it is, uncommitted changes and all.
#   native/stage.ps1 builds and stages the exes in bin/<v>/, then vsce packs
#   data/try/Chat-Session-Agent-Mk5-<v>.vsix.
# -From Head: HEAD only, built in a clean detached worktree of this repo,
#   data/package/tree, so what is uncommitted cannot get in. The checks run
#   there first (tests/check.ps1 quick), the cargo target lives in
#   data/package/target - outside the worktree, which every run cleans, so
#   the build is incremental - and vsce packs dist/Chat-Session-Agent-Mk5-<v>.vsix,
#   the Marketplace upload. The VSIX's own build stamp must say clean, else
#   a tracked file was written during the build and the run fails. A Head VSIX
#   also takes the Mac's exe: the artifact mac-exe of a green run in the test
#   repo built from HEAD's public native/, downloaded into data/package/mac by
#   gh and checked (Get-MacPart in tools/publish.ps1). Where there is none, a
#   yellow line says why, the VSIX has no Mac part, and Publish refuses it.
# -ChatManager (Head only): the same worktree, check and stage, then the
#   panel-only exe and tools/make-chat-manager.js into data/chat-manager/.
#   Head means HEAD's own build.js and make-chat-manager.js run, so a change
#   to either counts only once committed; the run fails when no
#   chat-manager.vsix was written there.
# -NoBuild stages what the target folder already holds (native/stage.ps1).
# The desk device's firmware: PlatformIO builds it, not this script. The images
#   device/tools/image.py left in data/device-image, Character and Panel, go
#   into the VSIX (Copy-DeviceImage), each while it was built from the same
#   device/ as is packed; else it ships without, and a yellow line says so. Not in the Chat
#   Manager. A -Remote run takes the image from the other PC's mirror of this
#   checkout, since data/ is not mirrored: run image.py there.
# -Remote (Head only, alone): the same run on another PC, for speed. The
#   developer's own ~/.claude/scripts/remote.py mirrors this checkout there
#   and runs pack.ps1 -From Head; the VSIX comes back into dist/ once its
#   stamp says clean and this HEAD. That PC needs what a build here needs
#   (Git, Node, Rust with MSVC), with cargo-about 0.9.2 on its PATH (copy
#   data/tools/cargo-about/bin/cargo-about.exe into its .cargo\bin). Nothing
#   falls back to a build here.
#   Seen: 529 s with nothing built there, 82 s with the exes already built;
#   the VSIX held the same 49 files as a local one, and the exe the same
#   linker version (14.44). Killing the run here ended the build there too,
#   and the next run found the lock free. A dropped connection fails the run
#   (exit 255) and may leave the build going there: run it again, and it waits
#   for that build to end. Not tried: a lost network, which may leave the
#   build and its lock there.
# One Head run at a time per checkout: a second one says so and waits.
#
# The first line printed says the source: "source: WORKING TREE <sha> + <n>
# changed" or "source: HEAD <sha> (<n> uncommitted files NOT included)". A
# run that packs a VSIX writes data/try/pack.json or data/package/pack.json
# (from, vsix, stage, version, commit, dirty, changed) for install-local.ps1;
# a failed run leaves none. Each failure is one line on stderr and exit 1.
# This file is ASCII, for the reason tests/run-tests.ps1 gives.
param(
    [Parameter(Mandatory)][ValidateSet('Tree', 'Head')][string]$From,
    [switch]$ChatManager,
    [switch]$NoBuild,
    [switch]$Remote
)
$runStart = [DateTime]::UtcNow
$ErrorActionPreference = 'Stop'
trap { [Console]::Error.WriteLine("pack: $($_.Exception.Message)"); exit 1 }

$repo = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'
$name = 'Chat-Session-Agent-Mk5'
$loaderName = "$name.ps1"
$utf8 = New-Object System.Text.UTF8Encoding $false

function Get-LoaderVersion([string]$Path) {
    # as stage.ps1 and setup.js readVersion read it
    $text = [IO.File]::ReadAllText($Path, [Text.Encoding]::GetEncoding(28591))
    $m = [regex]::Match($text, '(?<![^\r\n])\$script:ChatVersion = ''(\d+\.\d+\.\d+)''')
    if ($m.Success) { return $m.Groups[1].Value }
    return $null
}

function Get-GitOut([string[]]$GitArgs) {
    # what git says on stdout; its stderr is left to the console, as 2>&1
    # would make it an error record under 5.1
    $o = & git @GitArgs
    if ($LASTEXITCODE -ne 0) { throw "git $($GitArgs -join ' ') failed (exit $LASTEXITCODE)" }
    return $o
}

function Get-ChangedCount([string]$Dir) {
    @(Get-GitOut @('-C', $Dir, 'status', '--porcelain') | Where-Object { $_ }).Count
}

function Invoke-Step([string]$What, [scriptblock]$Cmd) {
    & $Cmd
    if ($LASTEXITCODE -ne 0) { throw "$What failed (exit $LASTEXITCODE)" }
}

function Read-VsixText([string]$Vsix, [string]$Entry) {
    # one entry's text, or $null when the zip has none
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($Vsix)
    try {
        $e = $zip.GetEntry($Entry)
        if (-not $e) { return $null }
        $r = New-Object IO.StreamReader($e.Open(), [Text.Encoding]::UTF8)
        try { return $r.ReadToEnd() } finally { $r.Dispose() }
    }
    finally { $zip.Dispose() }
}

function Test-Worktree([string]$Dir) {
    # is $Dir a live worktree of this repo (not just a folder, nor one git forgot)
    if (-not (Test-Path -LiteralPath (Join-Path $Dir '.git'))) { return $false }
    $want = [IO.Path]::GetFullPath($Dir).TrimEnd('\')
    foreach ($l in @(Get-GitOut @('-C', $repo, 'worktree', 'list', '--porcelain'))) {
        if ($l -like 'worktree *') {
            $p = [IO.Path]::GetFullPath($l.Substring(9).Trim()).TrimEnd('\')
            if ($p -ieq $want) { return $true }
        }
    }
    return $false
}

function Set-Worktree([string]$Dir, [string]$Sha) {
    # HEAD's files and nothing else in $Dir: made once, then moved to $Sha
    # and cleaned, ignored files included
    if (Test-Worktree $Dir) {
        Get-GitOut @('-C', $Dir, 'checkout', '--detach', '--force', $Sha) | Out-Null
        Get-GitOut @('-C', $Dir, 'clean', '-ffdx') | Out-Null
        return
    }
    $null = Get-GitOut @('-C', $repo, 'worktree', 'prune')
    # a folder git does not know is ours (data/package/tree) and in the way
    if (Test-Path -LiteralPath $Dir) { Remove-Item -LiteralPath $Dir -Recurse -Force }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Dir) -Force
    Get-GitOut @('-C', $repo, 'worktree', 'add', '--detach', $Dir, $Sha) | Out-Null
}

function Copy-DeviceImage([string]$From, [string]$To, [string]$Tree, [switch]$Loose) {
    # the image in $From into $To, wiped first, when it was built from the
    # device/ of git tree $Tree; -Loose takes another tree's too, and says it
    # Both firmwares, Character and Panel, each on its own
    if (Test-Path -LiteralPath $To) { Remove-Item -LiteralPath $To -Recurse -Force }
    Copy-OneImage $From $To $Tree 'chatq-device' 'Character' -Loose:$Loose
    Copy-OneImage $From $To $Tree 'chatq-device-panel' 'Panel' -Loose:$Loose
}

function Copy-OneImage([string]$From, [string]$To, [string]$Tree, [string]$File, [string]$Ui, [switch]$Loose) {
    $json = Join-Path $From "$File.json"
    $bin = Join-Path $From "$File.bin"
    $none = "desk device: no $Ui firmware in this VSIX"
    if (-not (Test-Path -LiteralPath $json) -or -not (Test-Path -LiteralPath $bin)) {
        Write-Host "$none, none in $From (device/tools/image.py makes it)" -ForegroundColor Yellow
        return
    }
    $facts = [IO.File]::ReadAllText($json, [Text.Encoding]::UTF8) | ConvertFrom-Json
    if ((Get-FileHash -LiteralPath $bin -Algorithm SHA256).Hash -ine $facts.sha256) { throw "$bin is not the image $json describes - run device/tools/image.py again" }
    if ($facts.tree -ne $Tree) {
        if (-not $Loose) {
            Write-Host "$none, the one in $From was built from another device/ (build it again, then device/tools/image.py)" -ForegroundColor Yellow
            return
        }
        Write-Host "desk device: $Ui firmware $($facts.fw) was built from another device/ than HEAD's" -ForegroundColor Yellow
    }
    $null = New-Item -ItemType Directory -Path $To -Force
    foreach ($f in $bin, $json) { Copy-Item -LiteralPath $f -Destination $To }
    Write-Host "desk device: $Ui firmware $($facts.fw)"
}

function Get-HeadMacExe([string]$Repo, [string]$Sha, [string]$Version) {
    # the Mac's exe for this commit, or '' with why in yellow
    . (Join-Path $Repo 'tools\publish.ps1')
    $got = Get-MacPart $Version (Get-NativeTree $Repo $Sha) (Join-Path $Repo 'data\package\mac')
    if ($got.Exe) {
        Write-Host "Mac: $($got.Exe)"
        return $got.Exe
    }
    Write-Host "Mac: no Mac part in this VSIX, and Publish will refuse it - $($got.Why)" -ForegroundColor Yellow
    return ''
}

function Invoke-Vsce([string]$Dir, [string]$Exe, [string]$Out, [string]$MacExe) {
    # vsce runs extension/build.js (vscode:prepublish), which stages the exe
    # CHATQ_OVERLAY_EXE names, the panel and the watcher in one, and, with
    # CHATQ_REQUIRE_BIN=1, fails without it
    $save = @{ exe = $env:CHATQ_OVERLAY_EXE; req = $env:CHATQ_REQUIRE_BIN; mac = $env:CHATQ_OVERLAY_MAC_EXE }
    $env:CHATQ_OVERLAY_EXE = $Exe
    $env:CHATQ_REQUIRE_BIN = '1'
    $env:CHATQ_OVERLAY_MAC_EXE = $MacExe
    Push-Location (Join-Path $Dir 'extension')
    try {
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Out) -Force
        Invoke-Step 'vsce package' { & npx.cmd --yes '@vscode/vsce@3' package --out $Out }
    }
    finally {
        Pop-Location
        $env:CHATQ_OVERLAY_EXE = $save.exe
        $env:CHATQ_REQUIRE_BIN = $save.req
        $env:CHATQ_OVERLAY_MAC_EXE = $save.mac
    }
    if (-not (Test-Path -LiteralPath $Out)) { throw "vsce wrote no $Out" }
}

function Enter-PackLock([string]$Path) {
    # The open handle is the lock: Windows drops it when this process ends,
    # however it ends, so a file left behind locks nothing.
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Path) -Force
    $said = $false
    while ($true) {
        try { return [IO.File]::Open($Path, 'OpenOrCreate', 'ReadWrite', 'None') }
        catch {
            # only "in use by another process" (ERROR_SHARING_VIOLATION) is waited for
            if ($_.Exception.GetBaseException().HResult -ne 0x80070020) { throw }
        }
        if (-not $said) {
            Write-Host 'another Package run of this checkout is going: waiting for it to end'
            $said = $true
        }
        Start-Sleep -Seconds 1
    }
}

if ($ChatManager -and $From -ne 'Head') { throw '-ChatManager packs HEAD only: use -From Head' }
if ($Remote -and ($From -ne 'Head' -or $ChatManager -or $NoBuild)) { throw '-Remote packs HEAD''s VSIX and takes no other switch: use -From Head -Remote' }

if ($From -eq 'Head') {
    # Every Head run here shares data/package, and a -Remote one the other
    # PC's too: a second run cleaned the worktree under the first, or found
    # its chatqd.exe in use. Held to the end; HEAD is read after the wait.
    $packLock = Enter-PackLock (Join-Path $repo 'data\package\pack.lock')
    $runStart = [DateTime]::UtcNow
}

$sha = ([string](Get-GitOut @('-C', $repo, 'rev-parse', 'HEAD'))).Trim()
$short = $sha.Substring(0, 7)
$n = Get-ChangedCount $repo

if ($Remote) {
    $tool = Join-Path $HOME '.claude\scripts\remote.py'
    if (-not (Test-Path -LiteralPath $tool)) { throw "-Remote needs $tool, which is not on this PC - package without it" }
    Write-Host "source: HEAD $short ($n uncommitted files NOT included), built on another PC"
    $packDir = Join-Path $repo 'data\package'
    $packJson = Join-Path $packDir 'pack.json'
    Remove-Item -LiteralPath $packJson -Force -EA SilentlyContinue
    # fetched here first: a VSIX that fails the checks below never reaches dist/
    $in = Join-Path $packDir 'remote'
    if (Test-Path -LiteralPath $in) { Remove-Item -LiteralPath $in -Recurse -Force }
    # "--release" in the command, if only in a comment, is what keeps
    # remote.py from setting its hosts' linker and profile for test builds
    $cmd = 'powershell -NoProfile -ExecutionPolicy Bypass -File tools/pack.ps1 -From Head # cargo build --release'
    $log = Join-Path $packDir 'remote.log'
    Write-Host "the build's output is shown when it ends; until then it goes to $log"
    $ra = @('-u', $tool, 'run', '--repo', $repo, '-o', $log, '--tail', '40', '--', $cmd)
    Invoke-Step 'the build on the other PC' { & python @ra }
    Invoke-Step 'fetching pack.json' { & python -u $tool fetch --repo $repo data/package/pack.json $in }
    $pack = [IO.File]::ReadAllText((Join-Path $in 'data\package\pack.json'), [Text.Encoding]::UTF8) | ConvertFrom-Json
    $file = "$name-$($pack.version).vsix"
    Invoke-Step 'fetching the VSIX' { & python -u $tool fetch --repo $repo "dist/$file" $in }
    $got = Join-Path $in "dist\$file"
    $stampText = Read-VsixText $got 'extension/payload/build.json'
    if (-not $stampText) { throw "$got holds no extension/payload/build.json" }
    $stamp = $stampText | ConvertFrom-Json
    if ($stamp.dirty -ne $false -or $stamp.commit -ne $sha) { throw "the VSIX from the other PC is not a clean build of $short (commit $($stamp.commit), dirty $($stamp.dirty)) - left in $in" }
    $vsix = Join-Path $repo "dist\$file"
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $vsix) -Force
    Move-Item -LiteralPath $got -Destination $vsix -Force
    $pack.vsix = $vsix
    # the staged exes stayed there; install-local.ps1 takes them from the VSIX
    $pack.stage = $null
    [IO.File]::WriteAllText($packJson, (($pack | ConvertTo-Json) + "`n"), $utf8)
    Remove-Item -LiteralPath $in -Recurse -Force
    Write-Host "pack: $($pack.version) from Head, $vsix, built on another PC"
    exit 0
}

if ($From -eq 'Tree') {
    Write-Host "source: WORKING TREE $short + $n changed"
    $dir = $repo
    $packDir = Join-Path $repo 'data\try'
}
else {
    Write-Host "source: HEAD $short ($n uncommitted files NOT included)"
    $dir = Join-Path $repo 'data\package\tree'
    $packDir = Join-Path $repo 'data\package'
    Set-Worktree $dir $sha
}
$packJson = Join-Path $packDir 'pack.json'
Remove-Item -LiteralPath $packJson -Force -EA SilentlyContinue

$v = Get-LoaderVersion (Join-Path $dir $loaderName)
if (-not $v) { throw "no `$script:ChatVersion in $dir\$loaderName" }

if ($From -eq 'Head') {
    # the checks first: a HEAD that fails them is not packed
    Write-Host "check: $dir (quick)"
    Invoke-Step 'tests\check.ps1 quick' { & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $dir 'tests\check.ps1') quick }
}

$stageArgs = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $dir 'native\stage.ps1'), '-Root', $dir)
if ($From -eq 'Head') {
    $targetDir = Join-Path $repo 'data\package\target'
    $stageArgs += '-TargetDir', $targetDir
    # the worktree has no data/tools of its own: this checkout's cargo-about
    $about = Join-Path $repo 'data\tools\cargo-about\bin\cargo-about.exe'
    if (Test-Path -LiteralPath $about) { $stageArgs += '-CargoAbout', $about }
}
if ($NoBuild) { $stageArgs += '-NoBuild' }
# Try's build is this PC's only: the quick profile (native/stage.ps1 -Fast)
if ($From -eq 'Tree') { $stageArgs += '-Fast' }
Invoke-Step 'native\stage.ps1' { & powershell @stageArgs }
$stage = Join-Path $dir "bin\$v\$target"

if ($ChatManager) {
    $panelOnly = Join-Path $targetDir 'panel-only'
    Push-Location $dir
    try {
        # its own target dir: a panel-only exe in the release/ the launcher
        # looks in would be the one it starts
        # remap.toml: stage.ps1's, above, which keeps the user's name out of the exe
        # panel-only: Panel view alone. watcher: the exe is chatqd too, which
        # setup.js puts beside it under that name
        Invoke-Step 'cargo build (panel-only)' { & cargo build --release --locked --manifest-path native/overlay/Cargo.toml --config native/.cargo/config.toml --config (Join-Path $targetDir 'remap.toml') --target $target -j 4 --no-default-features --features 'panel-only,watcher' --target-dir $panelOnly }
        # the console program its commands run, beside the panel's exe
        Invoke-Step 'cargo build (chatq-cli)' { & cargo build --release --locked --manifest-path native/overlay/Cargo.toml --config native/.cargo/config.toml --config (Join-Path $targetDir 'remap.toml') --target $target -j 4 -p chatq-cli --target-dir $panelOnly }
        $exe = Join-Path $panelOnly "$target\release\chatq-overlay.exe"
        $out = Join-Path $repo 'data\chat-manager'
        $saveCommit = $env:CHATQ_COMMIT
        $env:CHATQ_COMMIT = $sha
        try { Invoke-Step 'make-chat-manager.js' { & node (Join-Path $dir 'tools\make-chat-manager.js') $exe (Join-Path $panelOnly 'stage') $out } }
        finally { $env:CHATQ_COMMIT = $saveCommit }
    }
    finally { Pop-Location }
    # HEAD's own make-chat-manager.js ran: one from before it took an out
    # dir exits 0 and writes into the worktree's data/chat-manager instead
    $cmVsix = Join-Path $out 'chat-manager.vsix'
    if (-not (Test-Path -LiteralPath $cmVsix) -or (Get-Item -LiteralPath $cmVsix).LastWriteTimeUtc -lt $runStart) {
        throw "make-chat-manager.js wrote no $cmVsix - HEAD's own copy of it may predate the out dir argument (commit it first)"
    }
    Write-Host "pack: Chat Manager $v from HEAD $short in $out"
    exit 0
}

# beside the exes: extension/build.js takes it from there
$deviceTree = ([string](Get-GitOut @('-C', $repo, 'rev-parse', "${sha}:device"))).Trim()
Copy-DeviceImage (Join-Path $repo 'data\device-image') (Join-Path $dir "bin\$v\esp32s3-175c") $deviceTree -Loose:($From -eq 'Tree')

if ($From -eq 'Tree') { $vsix = Join-Path $repo "data\try\$name-$v.vsix" }
else { $vsix = Join-Path $repo "dist\$name-$v.vsix" }
# the Try task's build is Windows' alone: the runner builds committed files
$macExe = if ($From -eq 'Head') { Get-HeadMacExe $repo $sha $v } else { '' }
Invoke-Vsce $dir (Join-Path $stage 'chatq-overlay.exe') $vsix $macExe

# what the VSIX says it was built from, read back out of it
$stampText = Read-VsixText $vsix 'extension/payload/build.json'
if (-not $stampText) { throw "$vsix holds no extension/payload/build.json - is extension/build.js writing it?" }
$stamp = $stampText | ConvertFrom-Json
if ($stamp.version -ne $v) { throw "$vsix says version $($stamp.version), the loader says $v" }
if ($From -eq 'Head' -and $stamp.dirty -ne $false) {
    Write-Host "the worktree after the build:" -ForegroundColor Red
    Get-GitOut @('-C', $dir, 'status', '--porcelain') | ForEach-Object { Write-Host "  $_" -ForegroundColor Red }
    throw "the HEAD build's stamp says dirty ($($stamp.dirty)): the check or the stage wrote a tracked file"
}

$null = New-Item -ItemType Directory -Path $packDir -Force
$pack = [ordered]@{
    from    = $From
    vsix    = $vsix
    stage   = $stage
    version = $v
    commit  = $(if ($stamp.commit) { [string]$stamp.commit } else { $sha })
    dirty   = [bool]$stamp.dirty
    changed = [int]$stamp.changed
}
[IO.File]::WriteAllText($packJson, (($pack | ConvertTo-Json) + "`n"), $utf8)
Write-Host "pack: $v from $From, $vsix"
