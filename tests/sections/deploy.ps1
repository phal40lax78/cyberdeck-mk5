# tests/sections/deploy.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'deploy'
# tools/install-local.ps1 and tools/pack.ps1, the Try and Package tasks'
# scripts. Their functions are taken out of the files by their syntax tree and
# run here against sandbox folders: no cargo, vsce, code or chatinstall runs,
# and the whole of it is in its own scope so the names go with it. What
# only the real build can show is TESTING.md's Tier 1.
& {
    $dpInstall = Join-Path (Join-Path $root 'tools') 'install-local.ps1'
    $dpPack = Join-Path (Join-Path $root 'tools') 'pack.ps1'
    $dpTriple = 'x86_64-pc-windows-msvc'
    $dpLoader = 'Chat-Session-Agent-Mk5.ps1'
    $dp = Join-Path $sb 'deploy'
    $null = New-Item -ItemType Directory -Path $dp -Force

    function Get-DpFunctions([string]$Script, [string[]]$Names) {
        $ast = [System.Management.Automation.Language.Parser]::ParseFile($Script, [ref]$null, [ref]$null)
        $defs = $ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -in $Names }, $true)
        ($defs | ForEach-Object { $_.Extent.Text }) -join "`n"
    }
    . ([scriptblock]::Create((Get-DpFunctions $dpInstall @('Get-LoaderVersion', 'Test-Same', 'Remove-SetAside', 'Install-File', 'Expand-Vsix', 'Install-Payload', 'Remove-OldBins', 'Test-Under', 'Get-OverlayFrom', 'Get-ListedExtension'))))
    . ([scriptblock]::Create((Get-DpFunctions $dpPack @('Read-VsixText', 'Enter-PackLock', 'Copy-DeviceImage', 'Copy-OneImage'))))

    function Write-DpFile([string]$Path, $Content) {
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Path) -Force
        if ($Content -is [byte[]]) { [IO.File]::WriteAllBytes($Path, $Content) } else { [IO.File]::WriteAllText($Path, [string]$Content, $utf8) }
    }
    function Read-DpFile([string]$Path) { if (Test-Path -LiteralPath $Path) { [IO.File]::ReadAllText($Path, $utf8) } else { $null } }
    function New-DpLoader([string]$V) { "# loader`n`$script:ChatVersion = '$V'`n" }

    # a child PowerShell's exit code and stderr: only its output is caught, as
    # 2>&1 would make a native's stderr an error under 5.1
    $dpExe = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    function Invoke-DpChild([string[]]$ArgList) {
        $si = New-Object System.Diagnostics.ProcessStartInfo
        $si.FileName = $dpExe
        $si.Arguments = ($ArgList | ForEach-Object { '"' + ($_ -replace '(\\+)$', '$1$1') + '"' }) -join ' '
        $si.UseShellExecute = $false
        $si.CreateNoWindow = $true
        $si.RedirectStandardInput = $true
        $si.RedirectStandardOutput = $true
        $si.RedirectStandardError = $true
        $p = [Diagnostics.Process]::Start($si)
        try {
            $p.StandardInput.Close()
            $o = $p.StandardOutput.ReadToEndAsync()
            $e = $p.StandardError.ReadToEnd()
            $null = $p.WaitForExit(60000)
            [pscustomobject]@{ Code = $p.ExitCode; Err = $e; Out = $o.Result }
        }
        finally { $p.Dispose() }
    }

    # refusals: before anything is packed, so no build runs behind them
    if (Test-Path -LiteralPath $dpExe) {
        $dpGit = Join-Path $dp 'a-checkout'
        $null = New-Item -ItemType Directory -Path (Join-Path $dpGit '.git') -Force
        $dpForeign = Join-Path $dp 'foreign'
        Write-DpFile (Join-Path $dpForeign 'notes.txt') 'mine'
        $dpBase = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $dpInstall, '-From', 'Tree')
        $dpR1 = Invoke-DpChild ($dpBase + @('-Folder', $root))
        $dpR2 = Invoke-DpChild ($dpBase + @('-Folder', $dpGit))
        $dpR3 = Invoke-DpChild ($dpBase + @('-Folder', $dpForeign))
        Check 'install-local refuses this checkout as the folder' ($dpR1.Code -eq 1 -and $dpR1.Err -match 'is this checkout') "exit $($dpR1.Code): $($dpR1.Err)"
        Check 'install-local refuses a git checkout' ($dpR2.Code -eq 1 -and $dpR2.Err -match 'is a git checkout') "exit $($dpR2.Code): $($dpR2.Err)"
        Check 'install-local refuses a folder holding something else, and leaves it' ($dpR3.Code -eq 1 -and $dpR3.Err -match 'something other than this tool' -and (Read-DpFile (Join-Path $dpForeign 'notes.txt')) -eq 'mine') "exit $($dpR3.Code): $($dpR3.Err)"
        $dpR4 = Invoke-DpChild @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $dpPack, '-From', 'Tree', '-ChatManager')
        Check 'pack refuses a Chat Manager from the working tree' ($dpR4.Code -eq 1 -and $dpR4.Err -match 'HEAD only') "exit $($dpR4.Code): $($dpR4.Err)"
        $dpR5 = @(@('-From', 'Tree', '-Remote'), @('-From', 'Head', '-Remote', '-NoBuild'), @('-From', 'Head', '-Remote', '-ChatManager') | ForEach-Object { Invoke-DpChild (@('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $dpPack) + $_) })
        Check 'pack -Remote refuses the working tree and any other switch' (@($dpR5 | Where-Object { $_.Code -eq 1 -and $_.Err -match '-Remote packs HEAD' }).Count -eq 3) (($dpR5 | ForEach-Object { "exit $($_.Code): $($_.Err)" }) -join ' / ')
    }

    # tools/task.ps1: the script's own exit code; Ctrl+C's is by hand
    # (docs/testing-by-hand.md, "VS Code tasks and the queue, by hand")
    if (Test-Path -LiteralPath $dpExe) {
        $dpTask = Join-Path $root 'tools\task.ps1'
        $dpT = @(foreach ($c in @("'fine'", 0), @('exit 3', 3), @("throw 'no'", 1), @("cmd /c exit 5; 'fine'", 0), @("cmd /c exit -1073741510; 'fine'", -1073741510), @("cmd /c exit -1073741510; throw 'no'", -1073741510), @('param($From, [switch]$R); if ($From -eq ''Head'' -and $R) { exit 7 }', 7), @($null, 1)) {
                $dpS = Join-Path $dp 'task-script.ps1'
                if ($null -ne $c[0]) { Write-DpFile $dpS $c[0] } else { $dpS = Join-Path $dp 'gone.ps1' }
                $r = Invoke-DpChild @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', "& '$dpTask' { & '$dpS' -From Head -R }")
                if ($r.Code -ne $c[1]) { "$($c[0]): exit $($r.Code), not $($c[1])" }
            })
        Check 'task.ps1 ends with its script''s exit code: good, exit n, a throw, an older native code, a child stopped by Ctrl+C, switches, a missing script' ($dpT.Count -eq 0) ($dpT -join ' / ')
        $dpSlow = @(Get-Content -LiteralPath $dpTask | Where-Object { $_ -notmatch '^\s*#' -and $_ -match 'Environment\]::Exit' })
        Check 'task.ps1 does not end with [Environment]::Exit, 2 seconds slower in Windows PowerShell' ($dpSlow.Count -eq 0) ($dpSlow -join ' / ')
    }

    # Enter-PackLock: a second Package run waits for the first, whose end frees it
    if (Test-Path -LiteralPath $dpExe) {
        $dpLock = Join-Path $dp 'package\pack.lock'
        $dpWait = Join-Path $dp 'wait.ps1'
        Write-DpFile $dpWait ((Get-DpFunctions $dpPack @('Enter-PackLock')) + "`n`$h = Enter-PackLock '$dpLock'`nWrite-Host 'got it'`n")
        $dpSi = New-Object System.Diagnostics.ProcessStartInfo
        $dpSi.FileName = $dpExe
        $dpSi.Arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$dpWait`""
        $dpSi.UseShellExecute = $false
        $dpSi.CreateNoWindow = $true
        $dpSi.RedirectStandardOutput = $true
        $dpHeld = Enter-PackLock $dpLock
        $dpP = $null
        try {
            $dpP = [Diagnostics.Process]::Start($dpSi)
            $dpLine = $dpP.StandardOutput.ReadLineAsync()
            $null = $dpLine.Wait(30000)
            $dpFirst = if ($dpLine.IsCompleted) { $dpLine.Result }
            $dpBlocked = -not $dpP.HasExited
            $dpHeld.Dispose()
            $dpEnded = $dpP.WaitForExit(30000)
            $dpRest = if ($dpEnded) { $dpP.StandardOutput.ReadToEnd() }
        }
        finally {
            $dpHeld.Dispose()
            if ($dpP) { if (-not $dpP.HasExited) { $dpP.Kill() }; $dpP.Dispose() }
        }
        Check 'a second Package run says it waits, and goes on once the first ends' ($dpFirst -match 'waiting for it to end' -and $dpBlocked -and $dpEnded -and $dpRest -match 'got it') "first '$dpFirst', blocked $dpBlocked, ended $dpEnded, rest '$dpRest'"
        # the child ended without closing its handle, and its file is still there
        $dpAgain = Invoke-DpChild @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $dpWait)
        Check 'a lock file left by an ended run holds nobody' ((Test-Path -LiteralPath $dpLock) -and $dpAgain.Code -eq 0 -and $dpAgain.Out -match 'got it' -and $dpAgain.Out -notmatch 'waiting') "exit $($dpAgain.Code): $($dpAgain.Out)"
    }

    # src/ files of releases before (b7 D1): install.ps1's block and
    # install-local's function, each run against a folder of its own, and
    # their list beside setup.js's
    $dpIps = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'install.ps1'), [ref]$null, [ref]$null)
    $dpOldBlock = @($dpIps.FindAll({ param($n) $n -is [System.Management.Automation.Language.ScriptBlockExpressionAst] -and $n.ScriptBlock.ParamBlock -and
                (@($n.ScriptBlock.ParamBlock.Parameters | ForEach-Object { $_.Name.VariablePath.UserPath }) -join ',') -eq 'Root,From' }, $true))
    $dpText = $dpOldBlock[0].ScriptBlock.Extent.Text
    $dpRetire = [scriptblock]::Create($dpText.Substring(1, $dpText.Length - 2))
    . ([scriptblock]::Create((Get-DpFunctions $dpInstall @('Remove-RetiredParts'))))
    function Get-DpNames([string]$File, [string]$Open, [string]$Close) {
        $t = [IO.File]::ReadAllText((Join-Path $root $File))
        $at = $t.IndexOf($Open)
        if ($at -lt 0) { return "no list in $File" }
        @([regex]::Matches($t.Substring($at, $t.IndexOf($Close, $at) - $at), "'([a-z-]+)'") | ForEach-Object { $_.Groups[1].Value }) -join ' '
    }
    $dpLists = @((Get-DpNames 'install.ps1' '$gone = @(@(' 'Where-Object'), (Get-DpNames 'tools\install-local.ps1' '$gone = @(@(' 'Where-Object'), (Get-DpNames 'extension\setup.js' 'const RETIRED = [' '];'))
    $dpNames = @($dpLists[0] -split ' ')
    Check 'the three installers list the same retired parts, and src/ has none of them' (
        $dpNames.Count -eq 32 -and @($dpLists | Select-Object -Unique).Count -eq 1 -and -not @($dpNames | Where-Object { Test-Path -LiteralPath (Join-Path $root "src\$_.ps1") }).Count) ($dpLists -join ' / ')

    $dpShell = (Get-Process -Id $PID).Path
    $dpRuns = @(
        @{ Name = 'install.ps1'; Run = { param($f, $p) & $dpRetire $f $p } }
        @{ Name = 'install-local'; Run = { param($f, $p) Remove-RetiredParts $f $p } })
    foreach ($dpHow in $dpRuns) {
        $dpOver = Join-Path $dp "over-$($dpHow.Name)"
        $dpNew = Join-Path $dp "over-$($dpHow.Name)-new"
        foreach ($f in 'core', 'overlay-host', 'native-step', 'mine') { Write-DpFile (Join-Path $dpOver "src\$f.ps1") 'old' }
        Write-DpFile (Join-Path $dpOver 'data\overlay-host.ps1') 'kept'
        Write-DpFile (Join-Path $dpNew 'src\core.ps1') 'new'
        # a PowerShell standing for the old watcher: it ends on the stop file,
        # having said whether the old files were still there when it saw it
        $dpStop = Join-Path $dpOver 'data\stop'
        $dpSeen = Join-Path $dpOver 'data\seen'
        $dpPart = Join-Path $dpOver 'src\overlay-host.ps1'
        $dpLockFile = Join-Path $dpOver 'data\watcher.lock'
        $dpCode = "`$h = [IO.File]::Open('$dpLockFile', 'OpenOrCreate', 'ReadWrite', 'None'); [IO.File]::WriteAllText('$dpOver\data\up', 'up'); foreach (`$i in 1..300) { if (Test-Path -LiteralPath '$dpStop') { break }; Start-Sleep -Milliseconds 200 }; Start-Sleep -Seconds 1; [IO.File]::WriteAllText('$dpSeen', [string](Test-Path -LiteralPath '$dpPart'))"
        $dpOld = Start-Process $dpShell -PassThru -WindowStyle Hidden -ArgumentList @('-NoProfile', '-EncodedCommand', [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($dpCode)))
        try {
            Write-DpFile (Join-Path $dpOver 'data\watcher.pid') "$($dpOld.Id)"
            foreach ($i in 1..300) { if (Test-Path -LiteralPath (Join-Path $dpOver 'data\up')) { break }; Start-Sleep -Milliseconds 100 }
            & $dpHow.Run $dpOver $dpNew 6>$null
            $dpLeftSrc = @(Get-ChildItem -LiteralPath (Join-Path $dpOver 'src') -Name | Sort-Object) -join ','
            Check "$($dpHow.Name) asks an old PowerShell watcher to stop and waits for it before its files go" (
                $dpOld.HasExited -and (Read-DpFile $dpSeen) -eq 'True' -and (Read-DpFile $dpStop) -eq 'stop') "ended $($dpOld.HasExited), there when it saw the stop: $(Read-DpFile $dpSeen)"
            Check "$($dpHow.Name) removes only retired parts of src/: never an unknown file, a listed one or anything in data/" (
                $dpLeftSrc -eq 'core.ps1,mine.ps1' -and (Read-DpFile (Join-Path $dpOver 'data\overlay-host.ps1')) -eq 'kept') $dpLeftSrc
        }
        finally { if (-not $dpOld.HasExited) { $dpOld.Kill() } }
        # no watcher from before: nothing is asked
        Write-DpFile (Join-Path $dpOver 'src\agyhub.ps1') 'old'
        Remove-Item -LiteralPath $dpStop -Force -ErrorAction SilentlyContinue
        & $dpHow.Run $dpOver $dpNew 6>$null
        Check "$($dpHow.Name) asks nothing where no PowerShell watcher runs" (
            -not (Test-Path -LiteralPath (Join-Path $dpOver 'src\agyhub.ps1')) -and -not (Test-Path -LiteralPath $dpStop)) 'a stop was written, or the file stayed'
        # watcher.pid long stale, its number a terminal's by now: the lock is free
        $dpTerm = Start-Process $dpShell -PassThru -WindowStyle Hidden -ArgumentList @('-NoProfile', '-Command', 'Start-Sleep -Seconds 60')
        try {
            Write-DpFile (Join-Path $dpOver 'data\watcher.pid') "$($dpTerm.Id)"
            Write-DpFile (Join-Path $dpOver 'src\agyhub.ps1') 'old'
            $dpAt = Get-Date
            & $dpHow.Run $dpOver $dpNew 6>$null
            Check "$($dpHow.Name) does not ask or wait for a PowerShell under a stale watcher.pid, the watcher's lock free" (
                -not $dpTerm.HasExited -and ((Get-Date) - $dpAt).TotalSeconds -lt 30 -and -not (Test-Path -LiteralPath (Join-Path $dpOver 'src\agyhub.ps1')) -and -not (Test-Path -LiteralPath $dpStop)) 'waited, or asked'
        }
        finally { if (-not $dpTerm.HasExited) { $dpTerm.Kill() } }
        # the very PowerShell installing, the lock held by another watcher
        Write-DpFile (Join-Path $dpOver 'data\watcher.pid') "$PID"
        Write-DpFile (Join-Path $dpOver 'src\agyhub.ps1') 'old'
        $dpHeldW = [IO.File]::Open($dpLockFile, 'OpenOrCreate', 'ReadWrite', 'None')
        try { & $dpHow.Run $dpOver $dpNew 6>$null } finally { $dpHeldW.Dispose() }
        Check "$($dpHow.Name) never takes its own PowerShell for the watcher" (
            -not (Test-Path -LiteralPath (Join-Path $dpOver 'src\agyhub.ps1')) -and -not (Test-Path -LiteralPath $dpStop)) 'a stop was written, or the file stayed'
    }

    # Install-File: copied, skipped on the same bytes, the old set aside
    $dpFrom = Join-Path $dp 'from\x.dll'
    $dpTo = Join-Path $dp 'to\x.dll'
    Write-DpFile $dpFrom ([byte[]](1, 2, 3))
    Install-File $dpFrom $dpTo 6>$null
    $dpStamp = (Get-Item -LiteralPath $dpTo).CreationTimeUtc
    Install-File $dpFrom $dpTo 6>$null
    Check 'Install-File copies a new file and leaves one with the same bytes alone' (
        [IO.File]::ReadAllBytes($dpTo).Length -eq 3 -and -not (Test-Path -LiteralPath "$dpTo.new") -and -not (Test-Path -LiteralPath (Join-Path $dp 'to\x.old-1.dll')) -and (Get-Item -LiteralPath $dpTo).CreationTimeUtc -eq $dpStamp) 'copied wrongly'
    Write-DpFile $dpFrom ([byte[]](4, 5, 6, 7))
    Install-File $dpFrom $dpTo 6>$null
    Write-DpFile $dpFrom ([byte[]](8, 9))
    Install-File $dpFrom $dpTo 6>$null
    $dpOld1 = Join-Path $dp 'to\x.old-1.dll'
    $dpOld2 = Join-Path $dp 'to\x.old-2.dll'
    Check 'Install-File renames a differing file aside as <name>.old-<n><ext> and puts the new one in' (
        [IO.File]::ReadAllBytes($dpTo).Length -eq 2 -and (Test-Path -LiteralPath $dpOld1) -and [IO.File]::ReadAllBytes($dpOld1).Length -eq 3 -and
        (Test-Path -LiteralPath $dpOld2) -and [IO.File]::ReadAllBytes($dpOld2).Length -eq 4 -and -not (Test-Path -LiteralPath "$dpTo.new")) 'not set aside'
    Remove-SetAside (Join-Path $dp 'to')
    Check 'Remove-SetAside removes the copies set aside and keeps the file' (
        -not (Test-Path -LiteralPath $dpOld1) -and -not (Test-Path -LiteralPath $dpOld2) -and (Test-Path -LiteralPath $dpTo)) 'left or removed wrongly'

    # a file another process has open: tried again until it is let go, or given up
    if (Test-Path -LiteralPath $dpExe) {
        $dpHold = Join-Path $dp 'hold.ps1'
        Write-DpFile $dpHold "`$f = [IO.File]::Open('$dpTo', 'Open', 'Read', 'Read')`n[Console]::Out.WriteLine('held')`nStart-Sleep -Milliseconds 1500`n`$f.Dispose()`n"
        $dpSi.Arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$dpHold`""
        Write-DpFile $dpFrom ([byte[]](1, 2, 3, 4, 5))
        $dpP = [Diagnostics.Process]::Start($dpSi)
        try {
            $dpLine = $dpP.StandardOutput.ReadLine()
            $dpClock = [Diagnostics.Stopwatch]::StartNew()
            $dpErr = $null
            try { Install-File $dpFrom $dpTo 30000 6>$null } catch { $dpErr = $_.Exception.Message }
            $dpTook = $dpClock.ElapsedMilliseconds
        }
        finally { if (-not $dpP.HasExited) { $null = $dpP.WaitForExit(30000) }; $dpP.Dispose() }
        Check 'Install-File waits for a file another process has open, then replaces it' ($dpLine -eq 'held' -and -not $dpErr -and $dpTook -ge 500 -and [IO.File]::ReadAllBytes($dpTo).Length -eq 5) "line '$dpLine', $dpTook ms, $dpErr"
        Remove-SetAside (Join-Path $dp 'to')
    }
    $dpWas = [IO.File]::ReadAllBytes($dpTo).Length
    Write-DpFile $dpFrom ([byte[]](6))
    $dpHeld = [IO.File]::Open($dpTo, 'Open', 'Read', 'Read')
    $dpErr = $null
    try { Install-File $dpFrom $dpTo 300 6>$null } catch { $dpErr = $_.Exception.Message } finally { $dpHeld.Dispose() }
    Check 'Install-File gives up on a file that stays open, names it and leaves it as it was' ($dpErr -match 'x\.dll cannot be set aside' -and -not (Test-Path -LiteralPath "$dpTo.new") -and [IO.File]::ReadAllBytes($dpTo).Length -eq $dpWas) "$dpErr"

    # a fake VSIX: the payload build.js makes, zipped with / in the names as vsce does
    $dpPkg = Join-Path $dp 'pkg'
    Write-DpFile (Join-Path $dpPkg "extension\payload\$dpLoader") (New-DpLoader '9.9.9')
    Write-DpFile (Join-Path $dpPkg 'extension\payload\src\b.ps1') '# b'
    Write-DpFile (Join-Path $dpPkg 'extension\payload\src\a.ps1') '# a'
    Write-DpFile (Join-Path $dpPkg "extension\payload\bin\9.9.9\$dpTriple\chatq-overlay.exe") ([byte[]](10, 11))
    Write-DpFile (Join-Path $dpPkg "extension\payload\bin\9.9.9\$dpTriple\chatq-cli.exe") ([byte[]](12, 13, 14))
    Write-DpFile (Join-Path $dpPkg "extension\payload\bin\9.9.9\$dpTriple\THIRD-PARTY-NOTICES.html") '<html>'
    Write-DpFile (Join-Path $dpPkg 'extension\payload\bin\9.9.9\esp32s3-175c\chatq-device.bin') ([byte[]](40, 41, 42))
    Write-DpFile (Join-Path $dpPkg 'extension\payload\build.json') '{"version":"9.9.9","commit":null,"dirty":null,"changed":null,"built":"2026-01-01T00:00:00Z","watcher":true}'
    Write-DpFile (Join-Path $dpPkg 'extension\package.json') '{}'
    $dpVsix = Join-Path $dp 'fake.vsix'
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $dpZip = [IO.Compression.ZipFile]::Open($dpVsix, 'Create')
    try {
        foreach ($f in @(Get-ChildItem -LiteralPath $dpPkg -Recurse -File)) {
            $rel = $f.FullName.Substring($dpPkg.Length + 1).Replace('\', '/')
            $entry = $dpZip.CreateEntry($rel)
            $es = $entry.Open()
            try { $bytes = [IO.File]::ReadAllBytes($f.FullName); $es.Write($bytes, 0, $bytes.Length) } finally { $es.Dispose() }
        }
    }
    finally { $dpZip.Dispose() }
    Check 'Read-VsixText reads a zip entry by its / name, and says nothing for a missing one' (
        (Read-VsixText $dpVsix 'extension/payload/build.json') -match '"version":"9\.9\.9"' -and $null -eq (Read-VsixText $dpVsix 'extension/payload/nothing.json')) 'entry read wrongly'

    # the desk device's firmware: packed only while it was built from the device/ that is packed
    $dpImg = Join-Path $dp 'device-image'
    $dpImgTo = Join-Path $dp 'bin-9\esp32s3-175c'
    Write-DpFile (Join-Path $dpImgTo 'old.bin') 'x'
    Copy-DeviceImage $dpImg $dpImgTo 'aa' 6>$null
    Check 'with no image made, none is packed and an old one goes' (-not (Test-Path -LiteralPath $dpImgTo)) 'left there'
    Write-DpFile (Join-Path $dpImg 'chatq-device.bin') ([byte[]](1, 2, 3))
    Write-DpFile (Join-Path $dpImg 'chatq-device.json') '{"fw":"0.2.0","sha256":"039058c6f2c0cb492c533b0a4d14ef77cc0f78abccced5287d84a1a2011cfb81","tree":"aa"}'
    Copy-DeviceImage $dpImg $dpImgTo 'bb' 6>$null
    $dpImgOther = Test-Path -LiteralPath $dpImgTo
    Copy-DeviceImage $dpImg $dpImgTo 'bb' -Loose 6>$null
    $dpImgLoose = @(Get-ChildItem -LiteralPath $dpImgTo -File).Count
    Copy-DeviceImage $dpImg $dpImgTo 'aa' 6>$null
    Check 'an image of another device/ is left out of a HEAD package, taken by a Try, and one of this device/ is packed' (-not $dpImgOther -and $dpImgLoose -eq 2 -and @(Get-ChildItem -LiteralPath $dpImgTo -File).Count -eq 2) "other $dpImgOther, loose $dpImgLoose"
    # the Panel firmware: files of its own beside it, each judged by its own json
    Write-DpFile (Join-Path $dpImg 'chatq-device-panel.bin') ([byte[]](1, 2, 3))
    Write-DpFile (Join-Path $dpImg 'chatq-device-panel.json') '{"fw":"0.2.0","sha256":"039058c6f2c0cb492c533b0a4d14ef77cc0f78abccced5287d84a1a2011cfb81","tree":"bb"}'
    Copy-DeviceImage $dpImg $dpImgTo 'aa' 6>$null
    $dpImgOne = (@(Get-ChildItem -LiteralPath $dpImgTo -File).Name | Sort-Object) -join ' '
    Copy-DeviceImage $dpImg $dpImgTo 'aa' -Loose 6>$null
    Check 'the Panel firmware is packed beside the other, and left out alone when it is the old one' ($dpImgOne -eq 'chatq-device.bin chatq-device.json' -and @(Get-ChildItem -LiteralPath $dpImgTo -File).Count -eq 4) "one '$dpImgOne'"
    Write-DpFile (Join-Path $dpImg 'chatq-device.bin') ([byte[]](1, 2, 4))
    $dpImgErr = ''
    try { Copy-DeviceImage $dpImg $dpImgTo 'aa' 6>$null } catch { $dpImgErr = $_.Exception.Message }
    Check 'an image that is not the one its json describes fails the package' ($dpImgErr -match 'image\.py again') "err '$dpImgErr'"

    # the folder it goes into: an older install with a running chatqd's copies, and the user's live data
    $dpTools = Join-Path $dp 'Tools'
    Write-DpFile (Join-Path $dpTools $dpLoader) (New-DpLoader '9.9.8')
    Write-DpFile (Join-Path $dpTools 'src\a.ps1') '# old a'
    # copies an earlier run set aside, of a part and of the loader
    Write-DpFile (Join-Path $dpTools 'src\gone.old-12.ps1') '# older'
    Write-DpFile (Join-Path $dpTools ($dpLoader -replace '\.ps1$', '.old-7.ps1')) '# older'
    Write-DpFile (Join-Path $dpTools "bin\9.9.8\$dpTriple\chatqd.exe") ([byte[]](20))
    Write-DpFile (Join-Path $dpTools "bin\current\$dpTriple\chatqd.exe") ([byte[]](20))
    Write-DpFile (Join-Path $dpTools 'data\config.json') '{"mine":true}'
    $dpPayload = Expand-Vsix $dpVsix (Join-Path $dp 'unpacked')
    Check 'Expand-Vsix unpacks into a folder it wipes first, and returns the payload' (
        $dpPayload -eq (Join-Path (Join-Path $dp 'unpacked') 'extension\payload') -and (Get-LoaderVersion (Join-Path $dpPayload $dpLoader)) -eq '9.9.9') "payload $dpPayload"
    Write-DpFile (Join-Path $dp 'unpacked\left-over.txt') 'x'
    $null = Expand-Vsix $dpVsix (Join-Path $dp 'unpacked')
    Check 'a second Expand-Vsix leaves nothing of the first' (-not (Test-Path -LiteralPath (Join-Path $dp 'unpacked\left-over.txt'))) 'left over'

    # what order the files go in: the original Install-File, logging each target
    $dpOrig = ${function:Install-File}
    $dpLog = New-Object System.Collections.Generic.List[string]
    function Install-File([string]$From, [string]$To) { $dpLog.Add($To); & $dpOrig $From $To }
    Install-Payload $dpPayload $dpTools '9.9.9' $dpLoader $dpTriple 6>$null
    Set-Item function:Install-File $dpOrig
    $dpLoaderTo = Join-Path $dpTools $dpLoader
    $dpFirstSrc = $dpLog.FindIndex({ param($t) $t -like '*\src\*' })
    $dpLastBin = $dpLog.FindLastIndex({ param($t) $t -like '*\bin\*' })
    Check 'Install-Payload puts bin first, then src, and the loader last' (
        $dpLog.Count -gt 0 -and $dpLog[$dpLog.Count - 1] -eq $dpLoaderTo -and $dpLastBin -ge 0 -and $dpLastBin -lt $dpFirstSrc -and $dpFirstSrc -ge 0) "order $($dpLog -join ' | ')"
    Check 'the folder then has the payload loader and every src file' (
        (Get-LoaderVersion $dpLoaderTo) -eq '9.9.9' -and (Read-DpFile (Join-Path $dpTools 'src\a.ps1')) -eq '# a' -and (Read-DpFile (Join-Path $dpTools 'src\b.ps1')) -eq '# b') 'files not there'
    Check 'copies an earlier install set aside in src and beside the loader are gone, this one''s stay' (
        -not (Test-Path -LiteralPath (Join-Path $dpTools 'src\gone.old-12.ps1')) -and -not (Test-Path -LiteralPath (Join-Path $dpTools ($dpLoader -replace '\.ps1$', '.old-7.ps1'))) -and
        (Test-Path -LiteralPath (Join-Path $dpTools 'src\a.old-1.ps1'))) 'left or removed wrongly'
    $dpBinTo = Join-Path $dpTools "bin\9.9.9\$dpTriple"
    Check 'the VSIX''s one exe goes in as the overlay and as chatqd.exe, byte for byte, with the notices' (
        [IO.File]::ReadAllBytes((Join-Path $dpBinTo 'chatq-overlay.exe')).Length -eq 2 -and (Test-Path -LiteralPath (Join-Path $dpBinTo 'THIRD-PARTY-NOTICES.html')) -and
        (Test-Same (Join-Path $dpBinTo 'chatqd.exe') (Join-Path $dpBinTo 'chatq-overlay.exe'))) 'bin wrong'
    Check 'chatq-cli.exe goes into the version''s folder and into bin/current' (
        [IO.File]::ReadAllBytes((Join-Path $dpBinTo 'chatq-cli.exe')).Length -eq 3 -and (Test-Path -LiteralPath (Join-Path $dpTools "bin\current\$dpTriple\chatq-cli.exe"))) 'no chatq-cli'
    Check 'the desk device firmware goes beside them' ([IO.File]::ReadAllBytes((Join-Path $dpTools 'bin\9.9.9\esp32s3-175c\chatq-device.bin')).Length -eq 3) 'no firmware'
    $dpCur = Join-Path $dpTools "bin\current\$dpTriple\chatqd.exe"
    Check 'bin/current has the new chatqd.exe, the old one set aside' (
        [IO.File]::ReadAllBytes($dpCur).Length -eq 2 -and (Test-Path -LiteralPath (Join-Path $dpTools "bin\current\$dpTriple\chatqd.old-1.exe"))) 'current wrong'
    Check 'data/build.json is the payload''s, and the rest of data/ is as it was' (
        (Read-DpFile (Join-Path $dpTools 'data\build.json')) -eq (Read-DpFile (Join-Path $dpPayload 'build.json')) -and (Read-DpFile (Join-Path $dpTools 'data\config.json')) -eq '{"mine":true}' -and
        @(Get-ChildItem -LiteralPath (Join-Path $dpTools 'data') -File).Count -eq 2) 'data wrong'
    $dpTools2 = Join-Path $dp 'Tools-fresh'
    Install-Payload $dpPayload $dpTools2 '9.9.9' $dpLoader $dpTriple 6>$null
    Check 'a folder with no bin/current gets both names made there: the firewall rule''s one path, and the Start menu shortcut''s' (
        (Test-Path -LiteralPath (Join-Path $dpTools2 "bin\current\$dpTriple\chatqd.exe")) -and (Test-Path -LiteralPath (Join-Path $dpTools2 "bin\current\$dpTriple\chatq-overlay.exe")) -and
        (Test-Path -LiteralPath (Join-Path $dpTools2 $dpLoader))) 'current not made'
    # a VSIX with no exe, or one whose exe is the panel alone, is refused before anything is put
    $dpBare = Join-Path $dp 'bare-payload'
    $dpTools3 = Join-Path $dp 'Tools-bare'
    $null = New-Item -ItemType Directory -Path (Join-Path $dpBare "bin\9.9.9\$dpTriple") -Force
    $dpBareErr = ''
    try { Install-Payload $dpBare $dpTools3 '9.9.9' $dpLoader $dpTriple 6>$null } catch { $dpBareErr = $_.Exception.Message }
    Write-DpFile (Join-Path $dpBare "bin\9.9.9\$dpTriple\chatq-overlay.exe") ([byte[]](10, 11))
    Write-DpFile (Join-Path $dpBare "bin\9.9.9\$dpTriple\chatq-cli.exe") ([byte[]](12))
    Write-DpFile (Join-Path $dpBare 'build.json') '{"version":"9.9.9","watcher":false}'
    $dpPanelErr = ''
    try { Install-Payload $dpBare $dpTools3 '9.9.9' $dpLoader $dpTriple 6>$null } catch { $dpPanelErr = $_.Exception.Message }
    Check 'a VSIX with no exe, or whose build.json says its exe is no watcher, is refused, and nothing is put in the folder' (
        $dpBareErr -match 'no chatq-overlay\.exe' -and $dpPanelErr -match 'is the watcher too' -and -not (Test-Path -LiteralPath $dpTools3)) "err '$dpBareErr' / '$dpPanelErr'"

    # the prune: other versions go, the one in use, bin/current, a build of one's own and the kept one stay
    foreach ($d in '1.0.0', '1.1.0', '9.9.9', 'current', 'mine') { Write-DpFile (Join-Path $dpTools "bin\$d\$dpTriple\chatq-overlay.exe") ([byte[]](1)) }
    $dpBusy = Join-Path $dpTools "bin\1.1.0\$dpTriple\chatq-overlay.exe"
    Remove-OldBins $dpTools '9.9.9' @($dpBusy) 6>$null
    $dpBin = Join-Path $dpTools 'bin'
    Check 'the prune removes an old version, and keeps bin/current, the one in use, the new and a folder not named x.y.z' (
        -not (Test-Path -LiteralPath (Join-Path $dpBin '1.0.0')) -and -not (Test-Path -LiteralPath (Join-Path $dpBin '9.9.8')) -and (Test-Path -LiteralPath $dpBusy) -and
        (Test-Path -LiteralPath (Join-Path $dpBin "current\$dpTriple\chatq-overlay.exe")) -and (Test-Path -LiteralPath (Join-Path $dpBin "9.9.9\$dpTriple\chatq-overlay.exe")) -and (Test-Path -LiteralPath (Join-Path $dpBin 'mine'))) 'pruned wrongly'
    # one that will not delete is kept whole
    $dpHeld = Join-Path $dpBin "1.2.0\$dpTriple\held.exe"
    Write-DpFile $dpHeld ([byte[]](1))
    $dpHold = [IO.File]::Open($dpHeld, 'Open', 'ReadWrite', 'None')
    try { Remove-OldBins $dpTools '9.9.9' @() 6>$null } finally { $dpHold.Dispose() }
    Check 'the prune keeps a version whose file it cannot delete' (Test-Path -LiteralPath $dpHeld) 'removed'
    Check 'Test-Under matches under a folder, not a sibling of the same prefix' (
        (Test-Under 'C:\T\bin\1.0.0\x.exe' @('C:\T\bin\1.0.0')) -and -not (Test-Under 'C:\T\bin\1.0.01\x.exe' @('C:\T\bin\1.0.0')) -and -not (Test-Under 'C:\T\bin\1.0.0' @('C:\T\bin\1.0.0'))) 'prefix match'
    # a running overlay: this version's is fine, an old one of the folder's
    # fails the run, one from a cargo build or another folder is only said
    $dpOk = @('C:\T\bin\2.0.0', 'C:\T\bin\current')
    $dpFrom = @(
        (Get-OverlayFrom 'C:\T\bin\2.0.0\x64\chatq-overlay.exe' $dpOk 'C:\T'),
        (Get-OverlayFrom 'C:\T\bin\current\x64\chatq-overlay.exe' $dpOk 'C:\T'),
        (Get-OverlayFrom 'C:\T\bin\1.9.0\x64\chatq-overlay.exe' $dpOk 'C:\T'),
        (Get-OverlayFrom 'C:\repo\native\overlay\target\perfslow\release\chatq-overlay.exe' $dpOk 'C:\T'),
        (Get-OverlayFrom 'C:\T2\bin\2.0.0\x64\chatq-overlay.exe' $dpOk 'C:\T')) -join ','
    Check 'Get-OverlayFrom: this version ok, an old one of the folder''s old, a build elsewhere other' (
        $dpFrom -eq 'ok,ok,old,other,other') $dpFrom

    # extensions.json: the entry by id among several (5.1 nests the array
    # ConvertFrom-Json returns; a filter over the nest returned all of it)
    $dpExtJson = '[{"identifier":{"id":"ms-python.python"},"version":"1.0.0"},{"identifier":{"id":"Redaechan.Chat-Session-Agent-Mk5"},"version":"9.9.9","relativeLocation":"redaechan.chat-session-agent-mk5-9.9.9"},{"identifier":{"id":"other.ext"},"version":"2.0.0"}]'
    $dpListed = Get-ListedExtension $dpExtJson 'redaechan.chat-session-agent-mk5'
    Check 'Get-ListedExtension picks the one entry out of several, by id without case' (
        @($dpListed).Count -eq 1 -and $dpListed.version -eq '9.9.9' -and $dpListed.relativeLocation -eq 'redaechan.chat-session-agent-mk5-9.9.9') "got $(@($dpListed).Count): $($dpListed.version)"
    Check 'Get-ListedExtension finds a lone entry, and says nothing for an id not listed' (
        (Get-ListedExtension '[{"identifier":{"id":"a.b"},"version":"1.2.3"}]' 'a.b').version -eq '1.2.3' -and $null -eq (Get-ListedExtension $dpExtJson 'no.such') -and $null -eq (Get-ListedExtension '[]' 'a.b')) 'lone or missing wrong'

    # install.ps1's Mac parts: its two script blocks, taken by their
    # parameters (the prune's are the Windows one's too, so the Mac's by its
    # target name), run here against a release in a folder, with the download,
    # chmod and the version question stood in for. Never the script itself.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $dpAst = [System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'install.ps1'), [ref]$null, [ref]$null)
    function Get-DpBlock([string[]]$Params) {
        $found = @($dpAst.FindAll({ param($n) $n -is [System.Management.Automation.Language.ScriptBlockExpressionAst] -and $n.ScriptBlock.ParamBlock -and
                    (@($n.ScriptBlock.ParamBlock.Parameters | ForEach-Object { $_.Name.VariablePath.UserPath }) -join ',') -eq ($Params -join ',') -and
                    $n.ScriptBlock.Extent.Text.Contains('universal-apple-darwin') }, $true))
        if ($found.Count -ne 1) { throw "install.ps1 has $($found.Count) blocks of $($Params -join ',')" }
        $text = $found[0].ScriptBlock.Extent.Text
        [scriptblock]::Create($text.Substring(1, $text.Length - 2))
    }
    $dpMac = Get-DpBlock @('Root', 'From', 'Tmp', 'Releases', 'Chmod', 'Ask')
    $dpPrune = Get-DpBlock @('Bin', 'Loader')

    function New-DpFat([uint32[]]$Cpus, [string]$Mark) {
        $b = New-Object byte[] 256
        $w = { param($at, [long]$v) foreach ($i in 0..3) { $b[$at + $i] = [byte](($v -shr (24 - 8 * $i)) -band 255) } }
        & $w 0 3405691582
        & $w 4 $Cpus.Count
        for ($i = 0; $i -lt $Cpus.Count; $i++) { & $w (8 + 20 * $i) $Cpus[$i]; & $w (16 + 20 * $i) (128 + 32 * $i); & $w (20 + 20 * $i) 32 }
        $t = [Text.Encoding]::ASCII.GetBytes($Mark)
        [Array]::Copy($t, 0, $b, 200, $t.Length)
        , $b
    }
    $dpBoth = [uint32[]]@(16777223, 16777228)
    function New-DpRelease([string]$Name, [byte[]]$Exe, [string]$BuiltVer = '1.2.3', [string]$BuiltSha, [string]$ListedSum, [string]$CliSha) {
        $at = Join-Path $dp "rel-$Name"
        $in = Join-Path $at 'in'
        Write-DpFile (Join-Path $in 'chatq-overlay') $Exe
        Write-DpFile (Join-Path $in 'THIRD-PARTY-NOTICES.html') 'mac notices'
        Write-DpFile (Join-Path $in 'chatq-cli') (New-DpFat $dpBoth 'cli')
        if (-not $CliSha) { $CliSha = (Get-FileHash -LiteralPath (Join-Path $in 'chatq-cli') -Algorithm SHA256).Hash.ToLowerInvariant() }
        if (-not $BuiltSha) { $BuiltSha = (Get-FileHash -LiteralPath (Join-Path $in 'chatq-overlay') -Algorithm SHA256).Hash.ToLowerInvariant() }
        Write-DpFile (Join-Path $in 'build.json') ('{"version":"' + $BuiltVer + '","tree":"' + ('a' * 40) + '","sha256":"' + $BuiltSha + '","cliSha256":"' + $CliSha + '"}')
        $zip = Join-Path $at 'chatq-overlay-1.2.3-universal-apple-darwin.zip'
        Compress-Archive -Path (Join-Path $in '*') -DestinationPath $zip
        if (-not $ListedSum) { $ListedSum = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant() }
        Write-DpFile (Join-Path $at 'SHA256SUMS') "$ListedSum  chatq-overlay-1.2.3-universal-apple-darwin.zip`n"
        $at
    }
    # $Says: what the overlay says of its version, and $CliSays the console program
    function Invoke-DpMac([string]$Name, [string]$Release, [string]$Says = 'chatq-overlay 1.2.3', [string]$CliSays = 'chatq-cli 1.2.3') {
        $top = Join-Path $dp "mac-$Name"
        $from = Join-Path $top 'from'
        $tmp = Join-Path $top 'tmp'
        $tool = Join-Path $top 'tool'
        Write-DpFile (Join-Path $from $dpLoader) (New-DpLoader '1.2.3')
        $null = New-Item -ItemType Directory -Path $tmp -Force
        # not $chmod: the block's own $Chmod would hide it
        $asked = New-Object System.Collections.Generic.List[string]
        $said = @(& {
                function Invoke-WebRequest($Uri, [string]$OutFile, [switch]$UseBasicParsing) { Copy-Item -LiteralPath (Join-Path $Release ($Uri -replace '^.*/', '')) -Destination $OutFile -ErrorAction Stop }
                & $dpMac $tool $from $tmp 'https://example.invalid/releases/download' { param($f) $asked.Add($f) } { param($f) if ((Split-Path $f -Leaf) -eq 'chatq-cli') { $CliSays } else { $Says } }
            } *>&1 | ForEach-Object { "$_" }) -join "`n"
        [pscustomobject]@{ Tool = $tool; Said = $said; Chmod = $asked; Bin = (Join-Path $tool 'bin') }
    }
    $dpT = 'universal-apple-darwin'
    $dpExe1 = New-DpFat $dpBoth 'new'
    $dpRel = New-DpRelease 'good' $dpExe1
    # one already there, as a running one would be: replaced
    Write-DpFile (Join-Path $dp "mac-good\tool\bin\current\$dpT\chatqd") 'old'
    $dpM = Invoke-DpMac 'good' $dpRel
    $dpNames = @("1.2.3\$dpT\chatqd", "1.2.3\$dpT\chatq-overlay", "current\$dpT\chatqd", "current\$dpT\chatq-overlay")
    $dpCliWant = [Convert]::ToBase64String((New-DpFat $dpBoth 'cli'))
    $dpCliHave = @(foreach ($p in "1.2.3\$dpT\chatq-cli", "current\$dpT\chatq-cli") { $p = Join-Path $dpM.Bin $p; if ((Test-Path -LiteralPath $p) -and [Convert]::ToBase64String([IO.File]::ReadAllBytes($p)) -eq $dpCliWant) { $p } })
    Check 'and chatq-cli beside them, in both folders' ($dpCliHave.Count -eq 2 -and @($dpM.Chmod | Where-Object { $_ -match '/chatq-cli\.new$' }).Count -eq 2) "have $($dpCliHave.Count); chmod $($dpM.Chmod -join ', ')"
    $dpWant = [Convert]::ToBase64String($dpExe1)
    $dpHave = @($dpNames | Where-Object { $p = Join-Path $dpM.Bin $_; (Test-Path -LiteralPath $p) -and [Convert]::ToBase64String([IO.File]::ReadAllBytes($p)) -eq $dpWant })
    Check 'install.ps1 on a Mac puts the one exe under both names, in the version''s folder and in bin/current, each chmodded before it is moved over its target, with the notices and no .new left' (
        $dpHave.Count -eq 4 -and @($dpM.Chmod | Where-Object { $_ -match '/chatq(d|-overlay)\.new$' }).Count -eq 4 -and (Read-DpFile (Join-Path $dpM.Bin "1.2.3\$dpT\THIRD-PARTY-NOTICES.html")) -eq 'mac notices' -and
        -not @(Get-ChildItem -LiteralPath $dpM.Bin -Recurse -Filter '*.new').Count) "have $($dpHave.Count); chmod $($dpM.Chmod -join ', '); said $($dpM.Said)"
    $dpBadCases = @(
        @('sum', (New-DpRelease 'sum' $dpExe1 -ListedSum ('0' * 64)), 'chatq-overlay 1.2.3', 'not what SHA256SUMS says'),
        @('ver', (New-DpRelease 'ver' $dpExe1 -BuiltVer '1.2.2'), 'chatq-overlay 1.2.3', 'holds version 1\.2\.2'),
        @('sha', (New-DpRelease 'sha' $dpExe1 -BuiltSha ('0' * 64)), 'chatq-overlay 1.2.3', 'another chatq-overlay than its build\.json'),
        @('slice', (New-DpRelease 'slice' (New-DpFat ([uint32[]]@(16777228)) 'arm')), 'chatq-overlay 1.2.3', 'arm64 and x86_64'),
        @('run', $dpRel, 'zsh: killed', 'macOS did not run'),
        @('clisha', (New-DpRelease 'clisha' $dpExe1 -CliSha ('0' * 64)), 'chatq-overlay 1.2.3', 'another chatq-cli than its build\.json'))
    $dpBad = @(foreach ($c in $dpBadCases) {
            Write-DpFile (Join-Path $dp "mac-$($c[0])\tool\bin\1.2.3\$dpT\chatq-overlay") 'there before'
            $r = Invoke-DpMac $c[0] $c[1] $c[2]
            $kept = (Read-DpFile (Join-Path $r.Bin "1.2.3\$dpT\chatq-overlay")) -eq 'there before'
            if (-not $kept -or (Test-Path -LiteralPath (Join-Path $r.Bin 'current')) -or $r.Said -notmatch $c[3] -or $r.Said -notmatch 'the one already here stays') { "$($c[0]): kept $kept, said $($r.Said)" }
        })
    $dpNone = Invoke-DpMac 'none' (Join-Path $dp 'no-release')
    Check 'install.ps1 on a Mac refuses a download whose sum, version, sha256 or slices are wrong, or that does not run as this version, and keeps what is there; with no release it says there is no watcher' (
        -not $dpBad.Count -and $dpNone.Said -match 'nothing queued is sent' -and -not (Test-Path -LiteralPath $dpNone.Bin)) "$($dpBad -join ' / ') / none $($dpNone.Said)"
    $dpPb = Join-Path $dp 'prune'
    foreach ($v in '1.0.0', '1.2.3', '1.1.0.prune', 'mine', 'current') { Write-DpFile (Join-Path $dpPb "bin\$v\$dpT\chatq-overlay") 'x' }
    Write-DpFile (Join-Path $dpPb $dpLoader) (New-DpLoader '1.2.4')
    & $dpPrune (Join-Path $dpPb 'bin') (Join-Path $dpPb $dpLoader)
    $dpKept = @(Get-ChildItem -LiteralPath (Join-Path $dpPb 'bin') -Name | Sort-Object) -join ','
    Write-DpFile (Join-Path $dpPb $dpLoader) (New-DpLoader '1.2.3')
    & $dpPrune (Join-Path $dpPb 'bin') (Join-Path $dpPb $dpLoader)
    $dpLeft = @(Get-ChildItem -LiteralPath (Join-Path $dpPb 'bin') -Name | Sort-Object) -join ','
    Check 'install.ps1 on a Mac prunes other versions only once this version''s exe is in; current and other names stay' (
        $dpKept -eq '1.0.0,1.1.0.prune,1.2.3,current,mine' -and $dpLeft -eq '1.2.3,current,mine') "before $dpKept / after $dpLeft"

    # install.ps1's Windows exes, its version choice and the gate that keeps a
    # working version: each a block, taken by its parameters. The download and
    # the version question are stood in for. Never the script itself.
    if ($env:OS -eq 'Windows_NT') {
        function Get-DpPart([string[]]$Params) {
            $found = @($dpAst.FindAll({ param($n) $n -is [System.Management.Automation.Language.ScriptBlockExpressionAst] -and $n.ScriptBlock.ParamBlock -and
                        (@($n.ScriptBlock.ParamBlock.Parameters | ForEach-Object { $_.Name.VariablePath.UserPath }) -join ',') -eq ($Params -join ',') }, $true))
            if ($found.Count -ne 1) { throw "install.ps1 has $($found.Count) blocks of $($Params -join ',')" }
            $text = $found[0].ScriptBlock.Extent.Text
            [scriptblock]::Create($text.Substring(1, $text.Length - 2))
        }
        $dpWin = Get-DpPart @('Root', 'From', 'Tmp', 'Releases', 'Ask')
        $dpGate = Get-DpPart @('Root', 'From', 'Target', 'Suffix')
        $dpPick = Get-DpPart @('Url', 'Version')
        $dpW = 'x86_64-pc-windows-msvc'
        $dpWinRel = Join-Path $dp 'win-rel'
        foreach ($f in 'chatq-overlay.exe', 'chatq-cli.exe', 'THIRD-PARTY-NOTICES.html') { Write-DpFile (Join-Path $dpWinRel "in\$f") "new $f" }
        $dpWinZip = Join-Path $dpWinRel "chatq-overlay-1.2.3-$dpW.zip"
        Compress-Archive -Path (Join-Path $dpWinRel 'in\*') -DestinationPath $dpWinZip
        Write-DpFile (Join-Path $dpWinRel 'SHA256SUMS') "$((Get-FileHash -LiteralPath $dpWinZip -Algorithm SHA256).Hash.ToLowerInvariant())  chatq-overlay-1.2.3-$dpW.zip`n"
        # $Blocked: the program whose version question fails; $Hold: a file held
        # open for half a second while the block runs, as a scanner holds one
        function Invoke-DpWin([string]$Name, [string]$Blocked, [string]$Hold) {
            $top = Join-Path $dp "win-$Name"
            $from = Join-Path $top 'from'
            $tmp = Join-Path $top 'tmp'
            $tool = Join-Path $top 'tool'
            Write-DpFile (Join-Path $from $dpLoader) (New-DpLoader '1.2.3')
            $null = New-Item -ItemType Directory -Path $tmp -Force
            $release = $dpWinRel
            $later = $null
            if ($Hold) {
                $held = [IO.File]::Open((Join-Path $tool $Hold), 'Open', 'Read', 'Read')
                $later = [powershell]::Create().AddScript('param($h) Start-Sleep -Milliseconds 700; $h.Dispose()').AddArgument($held)
                $null = $later.BeginInvoke()
            }
            $said = @(& {
                    function Invoke-WebRequest($Uri, [string]$OutFile, [switch]$UseBasicParsing) { Copy-Item -LiteralPath (Join-Path $release ($Uri -replace '^.*/', '')) -Destination $OutFile -ErrorAction Stop }
                    & $dpWin $tool $from $tmp 'https://example.invalid/releases/download' {
                        param($f)
                        $leaf = [IO.Path]::GetFileNameWithoutExtension($f)
                        if ($leaf -eq $Blocked) { throw 'Access is denied' }
                        "$leaf 1.2.3"
                    }
                } *>&1 | ForEach-Object { "$_" }) -join "`n"
            if ($later) { $later.Dispose() }
            [pscustomobject]@{ Said = $said; Bin = (Join-Path $tool "bin") }
        }
        Write-DpFile (Join-Path $dp "win-blocked\tool\bin\1.2.3\$dpW\chatq-overlay.exe") 'there before'
        $dpWb = Invoke-DpWin 'blocked' 'chatq-overlay'
        Check 'install.ps1 asks each downloaded exe its version before it replaces anything: one that does not run keeps the one there, and the other is put' (
            (Read-DpFile (Join-Path $dpWb.Bin "1.2.3\$dpW\chatq-overlay.exe")) -eq 'there before' -and (Read-DpFile (Join-Path $dpWb.Bin "1.2.3\$dpW\chatq-cli.exe")) -eq 'new chatq-cli.exe' -and
            -not (Test-Path -LiteralPath (Join-Path $dpWb.Bin "1.2.3\$dpW\chatqd.exe")) -and $dpWb.Said -match 'Windows did not run the downloaded chatq-overlay\.exe') $dpWb.Said
        Write-DpFile (Join-Path $dp "win-held\tool\bin\1.2.3\$dpW\chatq-cli.exe") 'there before'
        $dpWh = Invoke-DpWin 'held' '' "bin\1.2.3\$dpW\chatq-cli.exe"
        Check 'install.ps1 tries a rename a scanner holds again, until it goes' (
            (Read-DpFile (Join-Path $dpWh.Bin "1.2.3\$dpW\chatq-cli.exe")) -eq 'new chatq-cli.exe' -and $dpWh.Said -notmatch 'not downloaded again') $dpWh.Said

        $dpK = Join-Path $dp 'kept'
        Write-DpFile (Join-Path $dpK "from\$dpLoader") (New-DpLoader '1.2.4')
        Write-DpFile (Join-Path $dpK "tool\$dpLoader") (New-DpLoader '1.2.3')
        $dpGated = { @(& $dpGate (Join-Path $dpK 'tool') (Join-Path $dpK 'from') $dpW '.exe' 6>&1 | ForEach-Object { "$_" }) -join '|' }
        # a version from before chatq-cli, which has none, is kept too
        $dpNoCli = & $dpGated
        Write-DpFile (Join-Path $dpK "tool\bin\1.2.3\$dpW\chatq-cli.exe") 'x'
        $dpNoNew = & $dpGated
        Write-DpFile (Join-Path $dpK "tool\bin\1.2.4\$dpW\chatq-cli.exe") 'x'
        $dpHalf = & $dpGated
        Write-DpFile (Join-Path $dpK "tool\bin\1.2.4\$dpW\chatqd.exe") 'x'
        $dpBothNew = & $dpGated
        Check 'install.ps1 keeps the scripts that work when the new version''s programs could not be put' (
            $dpNoCli -eq $dpNoNew -and $dpNoNew -match 'could not be put - 1\.2\.3 stays.*True$' -and $dpHalf -match 'chatqd\.exe could not be put.*True$' -and $dpBothNew -eq '') "$dpNoCli / $dpNoNew / $dpHalf / $dpBothNew"
        $dpUrl = 'https://example.invalid/r/archive/refs/heads/main.zip'
        Check 'install.ps1 takes a chosen version from its tag, and nothing that is not a version' (
            (& $dpPick $dpUrl '1.2.3') -eq 'https://example.invalid/r/archive/refs/tags/v1.2.3.zip' -and (& $dpPick $dpUrl 'v1.2.3') -eq 'https://example.invalid/r/archive/refs/tags/v1.2.3.zip' -and
            $null -eq (& $dpPick $dpUrl 'latest') -and $null -eq (& $dpPick $dpUrl '1.2.3; x')) "$(& $dpPick $dpUrl '1.2.3')"
    }
    else { Write-Host '  skip install.ps1''s Windows parts: Windows only' -ForegroundColor DarkGray }

    # pack.ps1's Mac part (Get-HeadMacExe -> Get-MacPart in publish.ps1), gh
    # stood in for: the run list, each run's native/ tree, and the artifact
    $dpTree = 'c' * 40
    $dpGhRan = New-Object System.Collections.Generic.List[string]
    $dpArt = New-DpRelease 'art' $dpExe1
    $dpGot = & {
        . (Join-Path $root 'tools\publish.ps1')
        function gh {
            $global:LASTEXITCODE = 0
            $line = "$($args -join ' ')"
            $dpGhRan.Add($line)
            if ($line -like 'run list*') { return '[{"databaseId":5,"headSha":"mine","event":"pull_request","headBranch":"main"},{"databaseId":6,"headSha":"mine","event":"push","headBranch":"x"},{"databaseId":7,"headSha":"other","event":"push","headBranch":"main"},{"databaseId":8,"headSha":"mine","event":"push","headBranch":"main"},{"databaseId":9,"headSha":"mine","event":"push","headBranch":"main"}]' }
            if ($line -like 'api *') { return '{"tree":[{"path":"native","sha":"' + $(if ($line -like '*/mine') { $dpTree } else { 'd' * 40 }) + '"}]}' }
            $to = $args[[Array]::IndexOf($args, '-D') + 1]
            foreach ($f in 'chatq-overlay', 'chatq-cli', 'THIRD-PARTY-NOTICES.html') { Copy-Item -LiteralPath (Join-Path $dpArt "in\$f") -Destination $to }
            $sha = (Get-FileHash -LiteralPath (Join-Path $to 'chatq-overlay') -Algorithm SHA256).Hash.ToLowerInvariant()
            # run 8's artifact is of another version
            $v = if ($args[2] -eq '8') { '1.2.2' } else { '1.2.3' }
            $cliSha = (Get-FileHash -LiteralPath (Join-Path $to 'chatq-cli') -Algorithm SHA256).Hash.ToLowerInvariant()
            [IO.File]::WriteAllText((Join-Path $to 'build.json'), ('{"version":"' + $v + '","tree":"' + $dpTree + '","sha256":"' + $sha + '","cliSha256":"' + $cliSha + '"}'))
        }
        @{
            Good = Get-MacPart '1.2.3' $dpTree (Join-Path $dp 'got')
            Ran  = @($dpGhRan)
            Tree = Get-MacPart '1.2.3' ('e' * 40) (Join-Path $dp 'got-e')
            None = Get-MacPart '1.2.3' $null (Join-Path $dp 'got-n')
        }
    }
    Check 'the Mac part comes from the newest green run of the test repo that built this native/ and holds this version; nothing is downloaded from another tree''s run' (
        $dpGot.Good.Exe -eq (Join-Path $dp 'got\9\chatq-overlay') -and @($dpGot.Ran | Where-Object { $_ -like 'run download*' }).Count -eq 2 -and -not @($dpGot.Ran | Where-Object { $_ -like 'run download 7 *' }).Count -and
        -not @($dpGot.Ran | Where-Object { $_ -notmatch 'cyberdeck-mk5-mac-test' }).Count) "exe $($dpGot.Good.Exe) why $($dpGot.Good.Why); ran $($dpGot.Ran -join ' | ')"
    Check 'with no run of this native/, or no tree to ask for, there is no Mac part and the reason is said' (
        -not $dpGot.Tree.Exe -and $dpGot.Tree.Why -match 'no green run' -and -not $dpGot.None.Exe -and $dpGot.None.Why -match 'native/ tree') "$($dpGot.Tree.Why) / $($dpGot.None.Why)"
    Remove-Item -LiteralPath $dp -Recurse -Force -EA SilentlyContinue
}
