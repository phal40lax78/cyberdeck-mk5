<#
Stages a release's native exe where the scripts look for it:
R/bin/<version>/x86_64-pc-windows-msvc/ holds the one Windows exe under both
its names - chatqd.exe, the native watcher, and chatq-overlay.exe, the native
panel, byte for byte the same file (native/overlay/src/main.rs) - and its
THIRD-PARTY-NOTICES.html. Both names also go to R/bin/current/<target>/, the
version-stable copy: chatqd's the launcher takes first when it says this
version, one path for every release, so one firewall rule by path lasts
across them; the panel's the exe the token saver's hook runs
(docs/maintenance-spec.md 4.6, 8.3), a path the plugin names that no release
moves. native/SPEC.md 3.1, 4.2 and 4.7; TESTING.md S55. Windows only:
native/stage-mac.sh stages a Mac build.

    powershell -NoProfile -File native\stage.ps1 [-Root <R>] [-TargetDir <dir>] [-NoBuild] [-NoOverlay] [-CargoAbout <exe>]

- The version is the loader's on disk, R/Chat-Session-Agent-Mk5.ps1, read
  as Get-ChatqLoaderVersion reads it.
- Unless -NoBuild, the exe is built from the checkout this script sits in
  (not R), as TESTING.md S55 and test.yml build it: native/overlay,
  release, --locked, native/.cargo/config.toml's crt-static, the msvc
  target, -j 4, into -TargetDir; then native/notices.ps1 writes the notices
  beside it, as in test.yml. -CargoAbout names the cargo-about exe: by default the
  checkout's data/tools/cargo-about/bin/cargo-about.exe, else the one on
  PATH. -NoBuild stages what -TargetDir already holds.
- chatq-cli.exe (native/overlay/cli), the console program the chat*
  commands run, is built with it, asked its version and staged the same way,
  stable copy included; -NoOverlay builds and stages it too.
- chatqd.exe is then a copy of chatq-overlay.exe beside it in -TargetDir,
  -NoBuild too: whatever an earlier build left at that name is replaced.
- Each name is asked its version before anything is copied, through a
  process of its own and never &: it is a GUI-subsystem exe, which &
  neither waits for nor reads. chatqd must say chatqd <v> <target>, the panel
  chatq-overlay <v>; anything else stops the script with nothing copied.
- A file already there with the same bytes is "already staged" and not
  copied again: the live watcher or overlay may be running it, and an exe
  in use cannot be overwritten. One in use that differs stops the script
  before anything is copied.
  Copy-Item keeps the build's time, so verified.json sees a new identity
  only for a new build.
- A stable copy is never overwritten in place: a running watcher or hook
  may be running it. One that differs is renamed aside to
  chatqd.old-<n>.exe (chatq-overlay.old-<n>.exe for the panel's) in its
  folder - Windows lets a running exe be renamed - and the build copied
  in its place; each copy set aside is deleted by a later run once nothing
  runs it. One that cannot be renamed stops the script before anything is
  copied, the other's rename put back. The stable copies are copied first: one copy that fails there
  removes what it left and puts the old one back, with bin/<version>/ not
  yet touched; one that fails in bin/<version>/ after it leaves the new
  stable copy, which the launcher takes first, so a failed run never
  leaves an older stable copy of this version over a newer bin/<version>/
  (native/SPEC.md 4.7).
- -NoOverlay builds and stages native's own chatqd alone, without the
  notices.
- -Fast builds with thin LTO, 16 codegen units and incremental: much
  quicker after a small change, a larger exe; the notices are kept while
  newer than notices.ps1, native/Cargo.toml and the overlay's Cargo.toml,
  Cargo.lock, about.toml and about.hbs. pack.ps1 -From Tree (Try) passes it; a release
  never does.
- Without -Fast the exe carries no path of the builder's home folder, as
  one there names the user: TargetDir/remap.toml has rustc write ~ for it
  and . for the checkout, and an exe that still holds one stops the script.

This file is ASCII, for the reason tests/run-tests.ps1 gives.
#>
param(
    [string]$Root = (Split-Path -Parent $PSScriptRoot),
    [string]$TargetDir = (Join-Path $PSScriptRoot 'target'),
    [switch]$NoBuild,
    [switch]$NoOverlay,
    [string]$CargoAbout,
    [switch]$Fast
)
$ErrorActionPreference = 'Stop'
# a refusal is one plain line on stderr and exit 1, not an error record
# wrapped at the console's width
trap { [Console]::Error.WriteLine("stage: $($_.Exception.Message)"); exit 1 }
$target = 'x86_64-pc-windows-msvc'
$notices = 'THIRD-PARTY-NOTICES.html'

if ([Environment]::OSVersion.Platform -ne 'Win32NT') { throw 'Windows only: a Mac build is staged by native/stage-mac.sh (native/SPEC.md 4.7)' }
# absolute, as cargo runs from the checkout and not from here
$here = (Get-Location).ProviderPath
$Root = [IO.Path]::GetFullPath([IO.Path]::Combine($here, $Root))
$TargetDir = [IO.Path]::GetFullPath([IO.Path]::Combine($here, $TargetDir))
if ($CargoAbout -match '[\\/]') { $CargoAbout = [IO.Path]::GetFullPath([IO.Path]::Combine($here, $CargoAbout)) }

$loader = Join-Path $Root 'Chat-Session-Agent-Mk5.ps1'
if (-not (Test-Path -LiteralPath $loader -PathType Leaf)) { throw "no loader at $loader - is -Root a checkout?" }
$text = [IO.File]::ReadAllText($loader, [Text.Encoding]::GetEncoding(28591))
$m = [regex]::Match($text, '(?<![^\r\n])\$script:ChatVersion = ''(\d+\.\d+\.\d+)''')
if (-not $m.Success) { throw "no `$script:ChatVersion in $loader" }
$v = $m.Groups[1].Value

$repo = Split-Path -Parent $PSScriptRoot
$out = Join-Path (Join-Path $TargetDir $target) 'release'
# what cargo builds: the one Windows exe, or with -NoOverlay native's chatqd;
# and in both cases chatq-cli (native/overlay/cli), the console program the
# chat* commands run
$built = if ($NoOverlay) { 'chatqd.exe' } else { 'chatq-overlay.exe' }
$cli = 'chatq-cli.exe'

function Invoke-StageCargo([string[]]$ArgList) {
    Write-Host "cargo $($ArgList -join ' ')"
    & cargo @ArgList
    if ($LASTEXITCODE -ne 0) { throw "cargo $($ArgList[0]) failed (exit $LASTEXITCODE)" }
}

# The paths of a crate's sources are in its panic messages, so in the exe.
# A file, as Windows PowerShell strips the quotes an inline --config needs;
# cargo joins its rustflags to native/.cargo/config.toml's. rustc takes the
# last prefix that matches, so a checkout inside the home folder is still "."
# One VSIX built without this held 710 paths of the home folder in its two
# exes, one built with it none.
$remap = Join-Path $TargetDir 'remap.toml'
if (-not $Fast) {
    $flags = foreach ($p in @("$HOME=~", "$repo=.")) { '"--remap-path-prefix=' + $p.Replace('\', '\\') + '"' }
    $null = New-Item -ItemType Directory -Path $TargetDir -Force
    [IO.File]::WriteAllText($remap, "[target.$target]`nrustflags = [$($flags -join ', ')]`n", (New-Object System.Text.UTF8Encoding $false))
}

if (-not $NoBuild) {
    Push-Location $repo
    try {
        $manifest = if ($NoOverlay) { 'native/Cargo.toml' } else { 'native/overlay/Cargo.toml' }
        # -Fast: Try's build, this PC only. Fat LTO over one codegen unit
        # took the overlay ~7.5 min for a one-line change; thin LTO, many
        # units and incremental cut that, for a larger exe. A release
        # (pack.ps1 -From Head) keeps the manifests' profile.
        # Set as cargo's env vars: Windows PowerShell strips the quotes a
        # --config profile.release.lto="thin" needs.
        if ($Fast) {
            $env:CARGO_PROFILE_RELEASE_LTO = 'thin'
            $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
            $env:CARGO_PROFILE_RELEASE_INCREMENTAL = 'true'
        }
        $configs = @('--config', 'native/.cargo/config.toml')
        if (-not $Fast) { $configs += '--config', $remap }
        $packages = if ($NoOverlay) { @() } else { @('-p', 'chatq-overlay', '-p', 'chatq-cli') }
        $how = $configs + @('--target', $target, '-j', '4', '--target-dir', $TargetDir)
        Invoke-StageCargo (@('build', '--release', '--locked', '--manifest-path', $manifest) + $packages + $how)
        if ($NoOverlay) { Invoke-StageCargo (@('build', '--release', '--locked', '--manifest-path', 'native/overlay/Cargo.toml', '-p', 'chatq-cli') + $how) }
        if (-not $Fast) {
            foreach ($exe in $built, $cli) {
                $bytes = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes((Join-Path $out $exe)))
                foreach ($p in $HOME, $HOME.Replace('\', '/')) {
                    if ($bytes.IndexOf($p, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$exe holds a path under $HOME, which names the user - see $remap" }
                }
            }
        }
        if (-not $NoOverlay) {
            if (-not $CargoAbout) {
                $CargoAbout = Join-Path $repo 'data\tools\cargo-about\bin\cargo-about.exe'
                if (-not (Test-Path -LiteralPath $CargoAbout)) { $CargoAbout = 'cargo-about' }
            }
            # -Fast: the notices kept when newer than all cargo-about reads
            # (it took ~85 s a run); a release always writes them anew
            $have = Get-Item -LiteralPath (Join-Path $out $notices) -EA SilentlyContinue
            $inputs = @('native/notices.ps1', 'native/Cargo.toml') + @(foreach ($f in 'Cargo.toml', 'Cargo.lock', 'about.toml', 'about.hbs') { "native/overlay/$f" })
            $fresh = $Fast -and $have -and -not @($inputs | Where-Object { (Get-Item -LiteralPath $_).LastWriteTimeUtc -gt $have.LastWriteTimeUtc })
            if ($fresh) { Write-Host "notices kept: nothing cargo-about reads changed (-Fast)" }
            else { & (Join-Path $PSScriptRoot 'notices.ps1') -Out (Join-Path $out $notices) -CargoAbout $CargoAbout }
        }
    }
    finally { Pop-Location }
}

function Get-StageAnswer([string]$Exe, [string[]]$ArgList) {
    # what the exe says on stdout, waited for before it is read: one line,
    # which fits in the pipe
    if (-not (Test-Path -LiteralPath $Exe)) { throw "no build at $Exe" }
    $si = New-Object System.Diagnostics.ProcessStartInfo
    $si.FileName = $Exe
    # backslashes before the closing quote are doubled, or C:\ would end in \"
    $si.Arguments = ($ArgList | ForEach-Object { '"' + ($_ -replace '(\\+)$', '$1$1') + '"' }) -join ' '
    $si.UseShellExecute = $false
    $si.CreateNoWindow = $true
    $si.RedirectStandardInput = $true
    $si.RedirectStandardOutput = $true
    $p = [Diagnostics.Process]::Start($si)
    try {
        $p.StandardInput.Close()
        if (-not $p.WaitForExit(10000)) { try { $p.Kill() } catch {}; throw "$Exe gave no answer within 10 s" }
        return [pscustomobject]@{ Code = $p.ExitCode; Said = $p.StandardOutput.ReadToEnd().TrimEnd([char[]]"`r`n") }
    }
    finally { $p.Dispose() }
}

# one exe under two names (native/overlay/src/main.rs)
if (-not $NoOverlay) {
    $one = Join-Path $out $built
    if (-not (Test-Path -LiteralPath $one)) { throw "no build at $one" }
    # gone first: a native/ build into -TargetDir leaves chatqd.exe hard
    # linked to cargo's own, and a copy over it writes both, which cargo then
    # takes as fresh
    $as = Join-Path $out 'chatqd.exe'
    if (Test-Path -LiteralPath $as) { Remove-Item -LiteralPath $as -Force }
    Copy-Item -LiteralPath $one -Destination $as
}

$files = @()
$q = Join-Path $out 'chatqd.exe'
$a = Get-StageAnswer $q @('version', '--root', $Root)
if ($a.Code -ne 0 -or $a.Said -cne "chatqd $v $target") { throw "$q is not chatqd $v (exit $($a.Code), said '$($a.Said)'; exit 2 means the scripts are another version) - build it again" }
$files += $q
$c = Join-Path $out $cli
$a = Get-StageAnswer $c @('--version')
if ($a.Code -ne 0 -or $a.Said -cne "chatq-cli $v") { throw "$c is not chatq-cli $v (exit $($a.Code), said '$($a.Said)') - build it again" }
$files += $c
if (-not $NoOverlay) {
    $o = Join-Path $out 'chatq-overlay.exe'
    $a = Get-StageAnswer $o @('--version')
    if ($a.Code -ne 0 -or $a.Said -cne "chatq-overlay $v") { throw "$o is not chatq-overlay $v (exit $($a.Code), said '$($a.Said)') - build it again" }
    $n = Join-Path $out $notices
    if (-not (Test-Path -LiteralPath $n)) { throw "no $notices beside $o - native\notices.ps1 writes it" }
    $files += $o, $n
}

function Test-StageSame([string]$A, [string]$B) {
    (Get-Item -LiteralPath $A).Length -eq (Get-Item -LiteralPath $B).Length -and
    (Get-FileHash -LiteralPath $A).Hash -eq (Get-FileHash -LiteralPath $B).Hash
}

$to = [IO.Path]::Combine($Root, 'bin', $v, $target)
$null = New-Item -ItemType Directory -Path $to -Force
# every file that differs is opened for writing before any is copied, so
# one in use stops the script with bin/<v> as it was
$copy = @()
foreach ($f in $files) {
    $dest = Join-Path $to (Split-Path -Leaf $f)
    if (-not (Test-Path -LiteralPath $dest)) { $copy += $f; continue }
    if (Test-StageSame $dest $f) {
        Write-Host "already staged: $dest"
        continue
    }
    try { [IO.File]::Open($dest, 'Open', 'ReadWrite', 'None').Dispose() }
    catch { throw "$dest differs from the build and cannot be replaced - is it running? Stop it and stage again; nothing was copied ($($_.Exception.Message))" }
    $copy += $f
}

# the stable copies, chatqd's and the panel's: copies an earlier run set
# aside go once nothing runs them, and one that differs is renamed aside
# before anything is copied. The panel's (docs/maintenance-spec.md 4.6) is the
# exe the token saver's hook runs, named in Claude Code's plugin, so no
# release may move it.
$curTo = [IO.Path]::Combine($Root, 'bin', 'current', $target)
function Set-StageAside([string]$Src) {
    $leaf = Split-Path -Leaf $Src
    $stem = [IO.Path]::GetFileNameWithoutExtension($leaf)
    $cur = Join-Path $curTo $leaf
    foreach ($old in @(Get-ChildItem -LiteralPath $curTo -Filter "$stem.old-*.exe" -File -EA SilentlyContinue | Where-Object { $_.Name -match "^$([regex]::Escape($stem))\.old-\d+\.exe$" })) {
        try { Remove-Item -LiteralPath $old.FullName -Force -EA Stop; Write-Host "removed $($old.FullName), set aside before" } catch {}
    }
    $state = [pscustomobject]@{ Src = $Src; Cur = $cur; New = $true; Aside = $null }
    if (Test-Path -LiteralPath $cur) {
        if (Test-StageSame $cur $Src) { Write-Host "already staged: $cur"; $state.New = $false }
        else {
            $k = 1
            while (Test-Path -LiteralPath (Join-Path $curTo "$stem.old-$k.exe")) { $k++ }
            $aside = Join-Path $curTo "$stem.old-$k.exe"
            try { [IO.File]::Move($cur, $aside) }
            catch { throw "$cur differs from the build and cannot be renamed aside - what holds it? Close it and stage again; nothing was copied ($($_.Exception.Message))" }
            Write-Host "set aside $cur as $aside"
            $state.Aside = $aside
        }
    }
    $state
}
function Copy-StageStable($State) {
    if (-not $State.New) { return }
    try {
        $null = New-Item -ItemType Directory -Path $curTo -Force
        Copy-Item -LiteralPath $State.Src -Destination $State.Cur
    }
    catch {
        # a copy cut short - a full disk - may leave part of a file there
        $no = $_
        Remove-Item -LiteralPath $State.Cur -Force -EA SilentlyContinue
        if ($State.Aside) { try { [IO.File]::Move($State.Aside, $State.Cur) } catch {} }
        throw $no
    }
    Write-Host "staged $($State.Cur)"
}
# every rename aside first: one that cannot be renamed puts back the ones
# already set aside, so the script stops with nothing changed
$stables = @()
try {
    foreach ($src in @($q, $c) + @(if (-not $NoOverlay) { $o })) { $stables += Set-StageAside $src }
}
catch {
    $no = $_
    foreach ($st in $stables) { if ($st.Aside) { try { [IO.File]::Move($st.Aside, $st.Cur) } catch {} } }
    throw $no
}
foreach ($st in $stables) { Copy-StageStable $st }
$cur = $stables[0].Cur
$curNew = $stables[0].New
foreach ($f in $copy) {
    $dest = Join-Path $to (Split-Path -Leaf $f)
    Copy-Item -LiteralPath $f -Destination $dest -Force
    Write-Host "staged $dest"
}
$qTo = Join-Path $to 'chatqd.exe'
if ($curNew -or $copy -contains $q) { Write-Host "staged chatqd $v at $cur and $qTo - allow $cur outbound in the firewall once: that rule lasts across releases, and without it a firewall that blocks chatqd stops the phone's replies (TESTING.md S59 step 8)" }
else { Write-Host "chatqd $v was already staged at $cur and $qTo" }
$cTo = Join-Path $to $cli
if ($stables[1].New -or $copy -contains $c) { Write-Host "staged chatq-cli $v at $($stables[1].Cur) and $cTo" }
else { Write-Host "chatq-cli $v was already staged at $($stables[1].Cur) and $cTo" }
if (-not $NoOverlay) {
    $oCur = $stables[2].Cur
    $oTo = Join-Path $to 'chatq-overlay.exe'
    if ($stables[2].New -or $copy -contains $o) { Write-Host "staged chatq-overlay $v at $oCur and $oTo - the token saver's hook runs $oCur" }
    else { Write-Host "chatq-overlay $v was already staged at $oCur and $oTo" }
}
