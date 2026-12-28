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
    . ([scriptblock]::Create((Get-DpFunctions $dpPack @('Read-VsixText', 'Enter-PackLock', 'Copy-DeviceImage'))))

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
    Write-DpFile (Join-Path $dpImg 'chatq-device.bin') ([byte[]](1, 2, 4))
    $dpImgErr = ''
    try { Copy-DeviceImage $dpImg $dpImgTo 'aa' 6>$null } catch { $dpImgErr = $_.Exception.Message }
    Check 'an image that is not the one its json describes fails the package' ($dpImgErr -match 'image\.py again') "err '$dpImgErr'"

    # the folder it goes into: an older install with a running chatqd's copies, and the user's live data
    $dpTools = Join-Path $dp 'Tools'
    Write-DpFile (Join-Path $dpTools $dpLoader) (New-DpLoader '9.9.8')
    Write-DpFile (Join-Path $dpTools 'src\a.ps1') '# old a'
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
    $dpBinTo = Join-Path $dpTools "bin\9.9.9\$dpTriple"
    Check 'the VSIX''s one exe goes in as the overlay and as chatqd.exe, byte for byte, with the notices' (
        [IO.File]::ReadAllBytes((Join-Path $dpBinTo 'chatq-overlay.exe')).Length -eq 2 -and (Test-Path -LiteralPath (Join-Path $dpBinTo 'THIRD-PARTY-NOTICES.html')) -and
        (Test-Same (Join-Path $dpBinTo 'chatqd.exe') (Join-Path $dpBinTo 'chatq-overlay.exe'))) 'bin wrong'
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
    Remove-Item -LiteralPath $dp -Recurse -Force -EA SilentlyContinue
}
