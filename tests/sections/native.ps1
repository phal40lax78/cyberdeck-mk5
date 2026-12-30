# tests/sections/native.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'native stage'

# Each stage check runs in a throwaway root of its own, never the sandbox's tool/
function Enter-NvRoot([string]$Name, [string]$Version) {
    # a root with a fake loader of $Version, as native/crates/chatqd/tests/watch.rs makes one
    $r = Join-Path (Join-Path $sb 'native') $Name
    if (Test-Path -LiteralPath $r) { Remove-Item -LiteralPath $r -Recurse -Force }
    $null = New-Item -ItemType Directory -Path (Join-Path $r 'data') -Force
    $l = Join-Path $r 'Chat-Session-Agent-Mk5.ps1'
    [IO.File]::WriteAllText($l, "# a fake loader`r`n`$script:ChatVersion = '$Version'`r`n", $utf8)
    $script:NvLoader = $l
    return $r
}

# stage.ps1 builds and stages chatq-cli.exe too; these runs are -NoBuild, so a
# stand-in that says the version stage.ps1 asks for goes where cargo would put
# it (csc.exe is in every Windows, and builds one from either edition)
function New-NvCliStandIn([string]$Path, [string]$Version) {
    $src = "$Path.cs"
    [IO.File]::WriteAllText($src, "static class S { static void Main() { System.Console.WriteLine(`"chatq-cli $Version`"); } }")
    $null = & (Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\csc.exe') -nologo -target:exe "-out:$Path" $src
    if ($LASTEXITCODE -or -not (Test-Path -LiteralPath $Path)) { throw "no stand-in chatq-cli at $Path" }
    Remove-Item -LiteralPath $src
}

# --- the real chatqd ---------------------------------------------------------
# a developer's build, never staged in a checkout's bin/: where cargo puts it
# (native/SPEC.md 3.1). With none built, or one built before Cargo.toml's
# version - a version bump not built yet - these checks say so and are
# skipped.
$nvExe = Get-RealChatqd
$nvVer = if (Test-Path -LiteralPath (Join-Path $root 'native\Cargo.toml')) { [regex]::Match([IO.File]::ReadAllText((Join-Path $root 'native\Cargo.toml')), '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value }
$nvBuilt = $null
if ($script:ChatqIsWindows -and (Test-Path -LiteralPath $nvExe) -and $nvVer) {
    $nvVi = Join-Path $sb 'native-version.txt'
    # without --root it prints nothing and exits 64; a build of another
    # version than the loader's refuses, still naming its own
    $nvVe = Join-Path $sb 'native-version-err.txt'
    $nvVp = Start-Process -FilePath $nvExe -ArgumentList 'version', '--root', "`"$root`"" -NoNewWindow -PassThru -RedirectStandardOutput $nvVi -RedirectStandardError $nvVe
    if (-not $nvVp.WaitForExit(10000)) { $nvVp.Kill() }
    if ("$(Read-TestFile $nvVi) $(Read-TestFile $nvVe)" -match 'chatqd (\d+\.\d+\.\d+)') { $nvBuilt = $Matches[1] }
}
if (-not $script:ChatqIsWindows -or -not (Test-Path -LiteralPath $nvExe) -or -not $nvVer) {
    Write-Host "  skip  the real chatqd: no build at native\target\release or native\target\x86_64-pc-windows-msvc\release" -ForegroundColor Yellow
}
elseif ($nvBuilt -and $nvBuilt -ne $nvVer) {
    Write-Host "  skip  the real chatqd: the build at $nvExe is $nvBuilt, native/Cargo.toml $nvVer - build it again (TESTING.md, S55)" -ForegroundColor Yellow
}
else {

    # native/stage.ps1 -NoBuild: this build put where its cargo build puts
    # one, in a throwaway target folder; never a cargo build here
    $r = Enter-NvRoot 'stage' $nvVer
    $nvStT = Join-Path $r 'target'
    $nvStSrc = [IO.Path]::Combine($nvStT, 'x86_64-pc-windows-msvc', 'release', 'chatqd.exe')
    $null = New-Item -ItemType Directory -Path (Split-Path $nvStSrc -Parent) -Force
    Copy-Item -LiteralPath $nvExe -Destination $nvStSrc
    $nvStCli = Join-Path (Split-Path $nvStSrc -Parent) 'chatq-cli.exe'
    New-NvCliStandIn $nvStCli $nvVer
    $nvStPs = (Get-Process -Id $PID).Path
    $nvStScript = Join-Path $root 'native\stage.ps1'
    # its refusals are on stderr, which Stop would make this run's error
    $nvStRun = { param([string[]]$More) $ErrorActionPreference = 'Continue'; $o = @(& $nvStPs -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $nvStScript -NoBuild -Root $nvStRoot -TargetDir $nvStT @More 2>&1 | ForEach-Object { "$_" }); [pscustomobject]@{ Code = $LASTEXITCODE; Out = $o -join ' | ' } }
    $nvStRoot = $r
    $nvSt0 = & $nvStRun @()
    $nvSt0Bin = Test-Path -LiteralPath (Join-Path $r 'bin')
    $nvSt1 = & $nvStRun @('-NoOverlay')
    $nvStTo = [IO.Path]::Combine($r, 'bin', $nvVer, 'x86_64-pc-windows-msvc', 'chatqd.exe')
    $nvStLen = if (Test-Path -LiteralPath $nvStTo) { (Get-Item -LiteralPath $nvStTo).Length } else { -1 }
    $nvStCur = [IO.Path]::Combine($r, 'bin', 'current', 'x86_64-pc-windows-msvc', 'chatqd.exe')
    $nvStOld = Join-Path (Split-Path $nvStCur -Parent) 'chatqd.old-1.exe'
    $nvStCurLen = if (Test-Path -LiteralPath $nvStCur) { (Get-Item -LiteralPath $nvStCur).Length } else { -1 }
    $nvStCliGot = @(foreach ($d in (Split-Path $nvStTo -Parent), (Split-Path $nvStCur -Parent)) {
            $x = Join-Path $d 'chatq-cli.exe'
            if ((Test-Path -LiteralPath $x) -and (Get-FileHash -LiteralPath $x).Hash -eq (Get-FileHash -LiteralPath $nvStCli).Hash) { $x } }).Count
    # one of another version, or none, stops it before anything is copied
    Remove-Item -LiteralPath (Join-Path $r 'bin') -Recurse -Force
    New-NvCliStandIn $nvStCli '0.0.1'
    $nvStC1 = & $nvStRun @('-NoOverlay')
    Remove-Item -LiteralPath $nvStCli
    $nvStC2 = & $nvStRun @('-NoOverlay')
    $nvStCBin = Test-Path -LiteralPath (Join-Path $r 'bin')
    New-NvCliStandIn $nvStCli $nvVer
    $null = & $nvStRun @('-NoOverlay')
    # a root that ends in a backslash reaches chatqd whole
    $nvStRoot = $r + '\'
    $nvSt2 = & $nvStRun @('-NoOverlay')
    $nvStRoot = $r
    # a stale copy is replaced; one held open is refused and left as it was
    [IO.File]::WriteAllText($nvStTo, 'stale', $utf8)
    $nvSt4 = & $nvStRun @('-NoOverlay')
    $nvSt4Len = (Get-Item -LiteralPath $nvStTo).Length
    [IO.File]::WriteAllText($nvStTo, 'stale', $utf8)
    $nvStHold = [IO.File]::Open($nvStTo, 'Open', 'Read', 'Read')
    try { $nvSt5 = & $nvStRun @('-NoOverlay') }
    finally { $nvStHold.Dispose() }
    $nvSt5Len = (Get-Item -LiteralPath $nvStTo).Length
    # a stale stable copy held as a running exe holds it - open, with
    # delete shared - is renamed aside and the build copied in its place;
    # the next run deletes the copy set aside once it is let go
    [IO.File]::WriteAllText($nvStCur, 'stale', $utf8)
    $nvStHold = [IO.File]::Open($nvStCur, 'Open', 'Read', 'Read, Delete')
    try {
        $nvSt7 = & $nvStRun @('-NoOverlay')
        $nvSt7Old = (Test-Path -LiteralPath $nvStOld) -and (Get-Item -LiteralPath $nvStOld).Length -eq 5
    }
    finally { $nvStHold.Dispose() }
    $nvSt7Len = (Get-Item -LiteralPath $nvStCur).Length
    $nvSt8 = & $nvStRun @('-NoOverlay')
    $nvSt8Old = Test-Path -LiteralPath $nvStOld
    # one held so it cannot be renamed is refused, and bin/<v> is left
    [IO.File]::WriteAllText($nvStCur, 'stale', $utf8)
    [IO.File]::WriteAllText($nvStTo, 'stale', $utf8)
    $nvStHold = [IO.File]::Open($nvStCur, 'Open', 'Read', 'Read')
    try { $nvSt9 = & $nvStRun @('-NoOverlay') }
    finally { $nvStHold.Dispose() }
    $nvSt9Len = (Get-Item -LiteralPath $nvStCur).Length
    $nvSt9To = (Get-Item -LiteralPath $nvStTo).Length
    $nvSt9Old = Test-Path -LiteralPath $nvStOld
    $null = & $nvStRun @('-NoOverlay')
    # the same stable copy is already staged while a stale bin/<v> is
    # replaced
    [IO.File]::WriteAllText($nvStTo, 'stale', $utf8)
    $nvSt10 = & $nvStRun @('-NoOverlay')
    $nvSt10To = (Get-Item -LiteralPath $nvStTo).Length
    # a copy set aside that still runs - held, delete not shared - is
    # left by the sweep, and the next stale copy goes aside beside it
    $nvStOld2 = Join-Path (Split-Path $nvStCur -Parent) 'chatqd.old-2.exe'
    [IO.File]::WriteAllText($nvStOld, 'held', $utf8)
    [IO.File]::WriteAllText($nvStCur, 'stale', $utf8)
    $nvStHold = [IO.File]::Open($nvStOld, 'Open', 'Read', 'Read')
    try { $nvSt11 = & $nvStRun @('-NoOverlay') }
    finally { $nvStHold.Dispose() }
    $nvSt11Old = (Test-Path -LiteralPath $nvStOld) -and (Test-Path -LiteralPath $nvStOld2)
    $nvSt11Len = (Get-Item -LiteralPath $nvStCur).Length
    $null = & $nvStRun @('-NoOverlay')
    $nvSt11Gone = -not (Test-Path -LiteralPath $nvStOld) -and -not (Test-Path -LiteralPath $nvStOld2)
    # a copy into the stable path cut short - a full disk, played by a
    # Copy-Item that leaves part of a file and throws - removes the part
    # and puts the old copy back, bin/<v> not yet touched
    [IO.File]::WriteAllText($nvStCur, 'stale', $utf8)
    [IO.File]::WriteAllText($nvStTo, 'stale', $utf8)
    $nvStQ = { param([string]$S) "'" + $S.Replace("'", "''") + "'" }
    $nvStCmd = 'function Copy-Item { param([string]$LiteralPath, [string]$Destination, [switch]$Force) if ($Destination -like ''*\current\*'') { [IO.File]::WriteAllText($Destination, ''part''); throw ''the disk is full'' }; Microsoft.PowerShell.Management\Copy-Item -LiteralPath $LiteralPath -Destination $Destination -Force:$Force }; & ' +
        (& $nvStQ $nvStScript) + ' -NoBuild -NoOverlay -Root ' + (& $nvStQ $nvStRoot) + ' -TargetDir ' + (& $nvStQ $nvStT)
    $nvSt12 = & { $ErrorActionPreference = 'Continue'; $o = @(& $nvStPs -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command $nvStCmd 2>&1 | ForEach-Object { "$_" }); [pscustomobject]@{ Code = $LASTEXITCODE; Out = $o -join ' | ' } }
    $nvSt12Cur = [IO.File]::ReadAllText($nvStCur)
    $nvSt12To = (Get-Item -LiteralPath $nvStTo).Length
    $nvSt12Old = Test-Path -LiteralPath $nvStOld
    $null = & $nvStRun @('-NoOverlay')
    # a panel that does not say chatq-overlay <v> is refused
    $nvStPanel = Join-Path (Split-Path $nvStSrc -Parent) 'chatq-overlay.exe'
    Copy-Item -LiteralPath $nvExe -Destination $nvStPanel
    $nvSt6 = & $nvStRun @()
    [IO.File]::WriteAllText($script:NvLoader, "# a fake loader`r`n`$script:ChatVersion = '9.9.9'`r`n", $utf8)
    $nvSt3 = & $nvStRun @('-NoOverlay')
    $nvSt3Bin = Test-Path -LiteralPath (Join-Path $r 'bin\9.9.9')
    Check 'native/stage.ps1 -NoBuild copies the build into bin/<version>/x86_64-pc-windows-msvc/, then says already staged' ($nvSt1.Code -eq 0 -and
        $nvStLen -eq (Get-Item -LiteralPath $nvExe).Length -and $nvSt1.Out -like "*staged chatqd $nvVer at *" -and
        $nvSt2.Code -eq 0 -and $nvSt2.Out -like '*already staged:*chatqd.exe*' -and $nvSt2.Out -like "*chatqd $nvVer was already staged*") "exit $($nvSt1.Code), size ${nvStLen}:$($nvSt1.Out); again with root\ exit $($nvSt2.Code): $($nvSt2.Out)"
    Check 'native/stage.ps1 stages chatq-cli.exe in bin/<version> and bin/current, and copies nothing with one of another version or none' (
        $nvStCliGot -eq 2 -and $nvStC1.Code -ne 0 -and $nvStC1.Out -like "*is not chatq-cli $nvVer*" -and
        $nvStC2.Code -ne 0 -and $nvStC2.Out -like '*no build at*chatq-cli.exe*' -and -not $nvStCBin) "$nvStCliGot of 2; other: exit $($nvStC1.Code), $($nvStC1.Out); none: exit $($nvStC2.Code), $($nvStC2.Out); bin $nvStCBin"
    Check 'native/stage.ps1 copies chatqd to the stable bin/current/x86_64-pc-windows-msvc/ too, then says it is already staged' ($nvStCurLen -eq (Get-Item -LiteralPath $nvExe).Length -and
        $nvSt1.Out -like '*staged *\bin\current\x86_64-pc-windows-msvc\chatqd.exe*' -and $nvSt2.Out -like '*already staged: *\bin\current\x86_64-pc-windows-msvc\chatqd.exe*') "size $nvStCurLen; $($nvSt1.Out); $($nvSt2.Out)"
    Check 'native/stage.ps1 renames a stale stable copy that runs aside, copies the build, and deletes the old one on the next run' ($nvSt7.Code -eq 0 -and $nvSt7Old -and
        $nvSt7Len -eq (Get-Item -LiteralPath $nvExe).Length -and $nvSt7.Out -like '*set aside *chatqd.old-1.exe*' -and $nvSt8.Code -eq 0 -and -not $nvSt8Old -and
        $nvSt8.Out -like '*removed *chatqd.old-1.exe*') "aside: exit $($nvSt7.Code), old $nvSt7Old, size $nvSt7Len, $($nvSt7.Out); next: exit $($nvSt8.Code), old $nvSt8Old, $($nvSt8.Out)"
    Check 'native/stage.ps1 refuses a stable copy it cannot rename, and copies nothing' ($nvSt9.Code -ne 0 -and $nvSt9.Out -like '*cannot be renamed aside*nothing was copied*' -and
        $nvSt9Len -eq 5 -and $nvSt9To -eq 5 -and -not $nvSt9Old) "exit $($nvSt9.Code), stable $nvSt9Len, bin/<v> $nvSt9To, old $nvSt9Old, $($nvSt9.Out)"
    Check 'native/stage.ps1 says an identical stable copy is already staged and still replaces a stale bin/<version>' ($nvSt10.Code -eq 0 -and
        $nvSt10.Out -like '*already staged: *\bin\current\x86_64-pc-windows-msvc\chatqd.exe*' -and $nvSt10To -eq (Get-Item -LiteralPath $nvExe).Length -and
        $nvSt10.Out -like "*staged chatqd $nvVer at *") "exit $($nvSt10.Code), bin/<v> $nvSt10To, $($nvSt10.Out)"
    Check 'native/stage.ps1 leaves a set-aside copy still held, sets the next aside beside it, and deletes both once let go' ($nvSt11.Code -eq 0 -and $nvSt11Old -and
        $nvSt11Len -eq (Get-Item -LiteralPath $nvExe).Length -and $nvSt11.Out -like '*set aside *chatqd.old-2.exe*' -and $nvSt11Gone) "exit $($nvSt11.Code), both $nvSt11Old, size $nvSt11Len, gone $nvSt11Gone, $($nvSt11.Out)"
    Check 'native/stage.ps1 puts the old stable copy back when the copy over it fails, and leaves bin/<version> untouched' ($nvSt12.Code -ne 0 -and
        $nvSt12.Out -like '*the disk is full*' -and $nvSt12Cur -eq 'stale' -and $nvSt12To -eq 5 -and -not $nvSt12Old) "exit $($nvSt12.Code), stable '$nvSt12Cur', bin/<v> $nvSt12To, old $nvSt12Old, $($nvSt12.Out)"
    Check 'native/stage.ps1 replaces a stale copy, refuses one held open and leaves it, and refuses a panel of another version' ($nvSt4.Code -eq 0 -and
        $nvSt4Len -eq (Get-Item -LiteralPath $nvExe).Length -and $nvSt5.Code -ne 0 -and $nvSt5.Out -like '*cannot be replaced*nothing was copied*' -and
        $nvSt5Len -eq 5 -and $nvSt6.Code -ne 0 -and $nvSt6.Out -like "*is not chatq-overlay $nvVer*") "stale: exit $($nvSt4.Code), size $nvSt4Len; held: exit $($nvSt5.Code), size $nvSt5Len, $($nvSt5.Out); panel: exit $($nvSt6.Code), $($nvSt6.Out)"
    Check 'native/stage.ps1 copies nothing for a loader of another version, or with no panel built' ($nvSt3.Code -ne 0 -and -not $nvSt3Bin -and
        $nvSt3.Out -like '*is not chatqd 9.9.9*' -and $nvSt0.Code -ne 0 -and -not $nvSt0Bin -and $nvSt0.Out -like '*no build at*chatq-overlay.exe*') "9.9.9: exit $($nvSt3.Code), bin $nvSt3Bin, $($nvSt3.Out); no panel: exit $($nvSt0.Code), bin $nvSt0Bin, $($nvSt0.Out)"

    # the contracts no vector file can hold - DPAPI, this PC's own zone -
    # asked of this build (native/SPEC.md 6.1)
    # live.ps1 seals its DPAPI cases as a key was sealed; the script's own
    # sealing went with the PowerShell watcher, Unprotect-ChatqSecret stays
    function Protect-ChatqSecret([string]$Plain) { @{ value = (ConvertFrom-SecureString (ConvertTo-SecureString $Plain -AsPlainText -Force)); protected = $true } }
    . (Join-Path $here 'vectors\live.ps1')
    foreach ($nvLc in @(Invoke-NvLiveChecks $nvExe)) { Check "the real chatqd, live: $($nvLc.name)" ([bool]$nvLc.ok) $nvLc.detail }
}


# --- the panel's stable copy, for the token saver's hook (docs/maintenance-spec.md 4.6) ----------
# native/stage.ps1 -NoBuild puts chatq-overlay.exe in bin/current/ as it does chatqd.exe, the same file
# under both names (native/overlay/src/main.rs). The debug build cargo leaves in native/overlay/target/debug
# stands in for a release's, in a throwaway target folder; with it missing, not of the loader's version,
# or from before the panel was the watcher too (its description then another), the checks are skipped
$nvPnVer = if (Test-Path -LiteralPath (Join-Path $root 'native\Cargo.toml')) { [regex]::Match([IO.File]::ReadAllText((Join-Path $root 'native\Cargo.toml')), '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value }
$nvPnOv = Join-Path $root 'native\overlay\target\debug\chatq-overlay.exe'
$nvPnSaid = if ($script:ChatqIsWindows -and (Test-Path -LiteralPath $nvPnOv)) { (& $nvPnOv --version 2>&1 | Out-String).Trim() }
if (-not $script:ChatqIsWindows -or -not $nvPnVer -or $nvPnSaid -cne "chatq-overlay $nvPnVer" -or (Get-Item -LiteralPath $nvPnOv).VersionInfo.FileDescription -cne 'chatq') {
    Write-Host "  skip  the panel's stable copy: no debug build of chatq-overlay $nvPnVer, watcher and all, beside the sources" -ForegroundColor Yellow
}
else {
    $nvPnBase = Join-Path $sb 'stage-panel'
    $nvPnRoot = Join-Path $nvPnBase 'root'
    $nvPnT = Join-Path $nvPnBase 'target'
    $nvPnOut = [IO.Path]::Combine($nvPnT, 'x86_64-pc-windows-msvc', 'release')
    $null = New-Item -ItemType Directory -Path $nvPnRoot, $nvPnOut -Force
    [IO.File]::WriteAllText((Join-Path $nvPnRoot 'Chat-Session-Agent-Mk5.ps1'), "`$script:ChatVersion = '$nvPnVer'`r`n")
    # what an earlier -NoOverlay build would leave at chatqd's name: cargo's
    # own chatqd, hard linked there
    $nvPnOwn = Join-Path $nvPnOut 'chatqd-cargo.exe'
    [IO.File]::WriteAllText($nvPnOwn, 'stale', $utf8)
    $null = New-Item -ItemType HardLink -Path (Join-Path $nvPnOut 'chatqd.exe') -Value $nvPnOwn
    Copy-Item -LiteralPath $nvPnOv -Destination (Join-Path $nvPnOut 'chatq-overlay.exe')
    [IO.File]::WriteAllText((Join-Path $nvPnOut 'THIRD-PARTY-NOTICES.html'), 'notices')
    New-NvCliStandIn (Join-Path $nvPnOut 'chatq-cli.exe') $nvPnVer
    $nvPnPs = (Get-Process -Id $PID).Path
    $nvPnStage = Join-Path $root 'native\stage.ps1'
    $nvPnRun = { param([string[]]$More) $ErrorActionPreference = 'Continue'; $o = @(& $nvPnPs -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $nvPnStage -NoBuild -Root $nvPnRoot -TargetDir $nvPnT @More 2>&1 | ForEach-Object { "$_" }); [pscustomobject]@{ Code = $LASTEXITCODE; Out = $o -join ' | ' } }
    $nvPnCur = [IO.Path]::Combine($nvPnRoot, 'bin', 'current', 'x86_64-pc-windows-msvc')
    $nvPnLen = (Get-Item -LiteralPath $nvPnOv).Length
    $nvPn1 = & $nvPnRun @()
    if ($nvPn1.Code -ne 0) { Write-Host "  skip  the panel's stable copy: the debug builds were refused ($($nvPn1.Out))" -ForegroundColor Yellow }
    else {
        $nvPn1Has = (Test-Path -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.exe')) -and (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.exe')).Length -eq $nvPnLen -and
        (Test-Path -LiteralPath ([IO.Path]::Combine($nvPnRoot, 'bin', $nvPnVer, 'x86_64-pc-windows-msvc', 'chatq-overlay.exe')))
        $nvPnWant = (Get-FileHash -LiteralPath $nvPnOv).Hash
        $nvPnBoth = @(foreach ($d in $nvPnCur, [IO.Path]::Combine($nvPnRoot, 'bin', $nvPnVer, 'x86_64-pc-windows-msvc')) {
                foreach ($n in 'chatqd.exe', 'chatq-overlay.exe') { $x = Join-Path $d $n; if ((Test-Path -LiteralPath $x) -and (Get-FileHash -LiteralPath $x).Hash -eq $nvPnWant) { $x } }
            }).Count
        $nvPn2 = & $nvPnRun @()
        $nvPnNo = & $nvPnRun @('-NoOverlay')
        # a stale panel copy that runs (open, delete shared) is renamed aside and replaced; the next run deletes the aside
        [IO.File]::WriteAllText((Join-Path $nvPnCur 'chatq-overlay.exe'), 'stale', $utf8)
        $nvPnHold = [IO.File]::Open((Join-Path $nvPnCur 'chatq-overlay.exe'), 'Open', 'Read', 'Read, Delete')
        try {
            $nvPn3 = & $nvPnRun @()
            $nvPn3Old = (Test-Path -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.old-1.exe')) -and (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.old-1.exe')).Length -eq 5
        }
        finally { $nvPnHold.Dispose() }
        $nvPn3Len = (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.exe')).Length
        $nvPn4 = & $nvPnRun @()
        $nvPn4Old = Test-Path -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.old-1.exe')
        # both stale and the panel's held so it cannot be renamed: refused, chatqd's rename put back, nothing copied
        [IO.File]::WriteAllText((Join-Path $nvPnCur 'chatqd.exe'), 'stale', $utf8)
        [IO.File]::WriteAllText((Join-Path $nvPnCur 'chatq-overlay.exe'), 'stale', $utf8)
        $nvPnHold = [IO.File]::Open((Join-Path $nvPnCur 'chatq-overlay.exe'), 'Open', 'Read', 'Read')
        try { $nvPn5 = & $nvPnRun @() }
        finally { $nvPnHold.Dispose() }
        $nvPn5Qd = (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatqd.exe')).Length
        $nvPn5QdOld = Test-Path -LiteralPath (Join-Path $nvPnCur 'chatqd.old-1.exe')
        $nvPn5Ov = (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.exe')).Length
        $nvPn6 = & $nvPnRun @()
        Check 'native/stage.ps1 stages the panel''s build under both names, chatqd.exe byte for byte chatq-overlay.exe, in bin/<version> and bin/current' ($nvPnBoth -eq 4) "$nvPnBoth of 4: $($nvPn1.Out)"
        Check 'native/stage.ps1 leaves the file chatqd.exe was hard linked to as it was' ((Get-Item -LiteralPath $nvPnOwn).Length -eq 5) "$((Get-Item -LiteralPath $nvPnOwn).Length) bytes"
        Check 'native/stage.ps1 copies chatq-overlay to the stable bin/current/x86_64-pc-windows-msvc/ too, says it is already staged, and -NoOverlay leaves the panel out' ($nvPn1.Out -like '*staged *\bin\current\x86_64-pc-windows-msvc\chatq-overlay.exe*' -and $nvPn1Has -and
            $nvPn2.Code -eq 0 -and $nvPn2.Out -like '*already staged: *\bin\current\x86_64-pc-windows-msvc\chatq-overlay.exe*' -and $nvPn2.Out -like "*chatq-overlay $nvPnVer was already staged*" -and
            $nvPnNo.Code -eq 0 -and $nvPnNo.Out -notlike '*chatq-overlay*') "first: $($nvPn1.Out); again: $($nvPn2.Out); -NoOverlay: $($nvPnNo.Out)"
        Check 'native/stage.ps1 renames a stale stable panel that runs aside, copies the build, and deletes the old one on the next run' ($nvPn3.Code -eq 0 -and $nvPn3Old -and $nvPn3Len -eq $nvPnLen -and
            $nvPn3.Out -like '*set aside *chatq-overlay.old-1.exe*' -and $nvPn4.Code -eq 0 -and -not $nvPn4Old -and $nvPn4.Out -like '*removed *chatq-overlay.old-1.exe*') "aside: $($nvPn3.Out); next: $($nvPn4.Out)"
        Check 'native/stage.ps1 refuses a stable panel it cannot rename, puts chatqd''s rename back, copies nothing, and the next run mends both' ($nvPn5.Code -ne 0 -and
            $nvPn5.Out -like '*cannot be renamed aside*nothing was copied*' -and $nvPn5Qd -eq 5 -and -not $nvPn5QdOld -and $nvPn5Ov -eq 5 -and $nvPn6.Code -eq 0 -and
            (Get-Item -LiteralPath (Join-Path $nvPnCur 'chatq-overlay.exe')).Length -eq $nvPnLen) "refused: exit $($nvPn5.Code), $($nvPn5.Out); mended: $($nvPn6.Out)"
    }
}

# --- the loader's stub for a watcher of before the update --------------------
# A PowerShell watcher from before restarts itself onto these scripts and
# calls Invoke-ChatqWatchLoop by name. A child loads a copy of the loader and
# src/ with CHATQ_WATCHER set, a stand-in counting the starts in place of
# Start-ChatShellDuties: no process of a watcher is made
$nvStub = Join-Path $sb 'stub-loader'
if (Test-Path -LiteralPath $nvStub) { Remove-Item -LiteralPath $nvStub -Recurse -Force }
$null = New-Item -ItemType Directory -Path (Join-Path $nvStub 'src'), (Join-Path $nvStub 'data') -Force
Copy-Item -LiteralPath (Join-Path $root 'Chat-Session-Agent-Mk5.ps1') -Destination $nvStub
Copy-Item -Path (Join-Path $root 'src\*.ps1') -Destination (Join-Path $nvStub 'src')
$nvStubRun = Join-Path $nvStub 'old-watcher.ps1'
[IO.File]::WriteAllText($nvStubRun, (@(
            '$ErrorActionPreference = ''Stop'''
            '$env:CHATQ_WATCHER = ''1'''
            '. (Join-Path $PSScriptRoot ''Chat-Session-Agent-Mk5.ps1'')'
            '$script:starts = 0'
            'function Start-ChatShellDuties { $script:starts++ }'
            'Invoke-ChatqWatchLoop'
            '"starts $($script:starts) variable [$env:CHATQ_WATCHER]"'
        ) -join "`r`n"), $utf8)
$nvStubSaid = & { $ErrorActionPreference = 'Continue'; @(& (Get-Process -Id $PID).Path -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $nvStubRun 2>&1 | ForEach-Object { "$_" }) -join ' | ' }
Check 'the loader''s stub for an old watcher: its call by name starts the shell''s duties once and clears CHATQ_WATCHER' (
    $nvStubSaid -ceq 'starts 1 variable []') $nvStubSaid

# --- the contract vectors (native/SPEC.md 6.1) ---------------------------------
Section 'native contract vectors'
# Every native/vectors/*.json made again by this PowerShell, from the
# functions it pins, and compared with the file: tests/vectors.ps1, in a
# process of its own, as its clock, zone and culture stand-ins must not
# outlive it. The Rust runners check chatq-core against the same files.
# Four shards at once, -Shard i/4, each in a sandbox of its own: one
# process took 14 minutes under 5.1. Their reports are put back together.
$nvShards = 4
$nvNoIn = Join-Path $sb 'vectors-in.txt'
[IO.File]::WriteAllText($nvNoIn, '')
$nvVecProcs = foreach ($i in 0..($nvShards - 1)) {
    $nvArgs = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "{0}" -Shard {1}/{2} -Report "{3}"' -f (Join-Path $here 'vectors.ps1'), $i, $nvShards, (Join-Path $sb "vectors-report-$i.json")
    Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList $nvArgs -NoNewWindow -PassThru -RedirectStandardInput $nvNoIn `
        -RedirectStandardOutput (Join-Path $sb "vectors-out-$i.txt") -RedirectStandardError (Join-Path $sb "vectors-err-$i.txt")
}
foreach ($p in $nvVecProcs) { if (-not $p.WaitForExit(2700000)) { $null = & taskkill.exe /PID $p.Id /T /F 2>&1 } }
$nvVecOut = foreach ($i in 0..($nvShards - 1)) { foreach ($k in 'out', 'err') { Read-TestFile (Join-Path $sb "vectors-$k-$i.txt") } }
$nvVecReps = @(foreach ($i in 0..($nvShards - 1)) { Read-ChatqJson (Join-Path $sb "vectors-report-$i.json") })
$nvVecRep = if ($nvVecReps.Count -eq $nvShards -and -not @($nvVecReps | Where-Object { $null -eq $_ }).Count) {
    [pscustomobject]@{ edition = $nvVecReps[0].edition; files = @($nvVecReps | ForEach-Object { @($_.files) }) }
}
if (-not $nvVecRep -or -not @($nvVecRep.files).Count) { Check 'tests/vectors.ps1 makes the vectors and says how they compare' $false (@($nvVecOut) -join ' | ') }
foreach ($nvVf in @($nvVecRep.files)) {
    Check "vector $($nvVf.name).json: its $($nvVf.cases) cases, as $($nvVecRep.edition) PowerShell answers them" ([bool]$nvVf.ok) (@($nvVf.problems) -join '; ')
}
