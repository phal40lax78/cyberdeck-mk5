<#
Headless stand-in for the two steps of docs/testing-by-hand.md that say "write the goldens
with CHATQ_GOLDENS=write and look at them before keeping": the dark look's
goldens ("A new palette, by eye") and
the redrawn card and speech goldens, looked at beside
design/cp-ui/ref/quest/png_trk.png ("Redrawn card goldens"). Built on
tests/live/overlay-kit.ps1 (dot-sourced; only its check lines and runner).

The write path of [golden.check](native/overlay/src/scene.rs) is fixed to
native/overlay/goldens (CARGO_MANIFEST_DIR), so this script cannot aim it
elsewhere. It copies the folder aside, runs the overlay crate's `cargo test`
with CHATQ_GOLDENS=write in a target dir of its own
(native/overlay/target/live), collects the fresh PNGs into
data/live/goldens-look/<stamp>/new/, then restores every kept file byte for
byte (in a finally, so a failed run restores too). Crash safety: before
the first overwrite the folder is copied to data/live/goldens-look/aside with a
marker (restore.marker); a run that finds a marker from a killed run restores
from the aside copy first and says so. The unchanged check compares hashes taken
before anything was touched and `git diff --quiet` / `git status --porcelain` for
the goldens folder before vs after (not against HEAD). cargo gets -CargoMinutes
(default 40) and is killed, goldens restored, on a timeout. It
builds data/live/goldens-look/<stamp>/index.html: each golden kept beside
new beside the design reference (png_trk.png for the card-* and hud-say-*
goldens) with a pixel-difference count per pair (a pair of different sizes is
printed as sizes, not counted). Nothing under native/overlay/goldens is left
changed. No window is opened, nothing is driven, no process but cargo runs.

Run:   powershell -NoProfile -ExecutionPolicy Bypass -File tests/live/goldens-look.ps1 [-Only goldens-look.1] [-List]
       pwsh -NoProfile -File tests/live/goldens-look.ps1
-Skip leaves the cargo run out and builds the sheet from the newest earlier
stamp's files (for a quick look at the sheet code); a normal run writes anew.

goldens-look.1  the dark goldens written, the kept ones unchanged
goldens-look.2  the card-* and hud-say-* goldens written beside the reference
goldens-look.3  the sheet index.html built, every pair counted

The 'written' checks prove the write ran and made every golden, nothing about the
look. Stays by hand: the look itself. Open index.html, look at each new render
(dark look: colours, red and green marks; card and speech: crisp strokes, a
thin dark rim, beside png_trk.png), and only then `mv` the ones you keep over
native/overlay/goldens (or run the write by hand). Exit code = FAIL lines.
#>
param([string[]]$Only, [switch]$List, [switch]$Skip, [double]$CargoMinutes = 40)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')

$script:Root = Get-LiveRoot
$script:GoldDir = Join-Path $script:Root 'native\overlay\goldens'
$script:RefPng = Join-Path $script:Root 'design\cp-ui\ref\quest\png_trk.png'
$script:Out = Join-Path $script:Root 'data\live\goldens-look'
$script:Aside = Join-Path $script:Out 'aside'          # the tracked goldens, copied aside before the write
$script:Marker = Join-Path $script:Out 'restore.marker' # present only while the goldens may be overwritten
$script:Look = $null   # the one write run, shared by the scenarios
$script:Recovered = $null

# Crash safety: the write overwrites the tracked goldens in place. Before it, the
# aside copy and a marker (stamp + a hash per file) go under data/live/goldens-look;
# a run that finds a marker left by a killed run restores from the aside copy first.
function Restore-Goldens {
    param([string]$From)
    $gd = $script:GoldDir
    $names = @(Get-ChildItem -LiteralPath $From -Filter '*.png' -File | ForEach-Object { $_.Name })
    foreach ($n in $names) { Copy-Item -LiteralPath (Join-Path $From $n) -Destination (Join-Path $gd $n) -Force }
    foreach ($f in Get-ChildItem -LiteralPath $gd -Filter '*.png' -File) {
        if ($names -notcontains $f.Name -and $f.Name -notlike '*.actual.png') { Remove-Item -LiteralPath $f.FullName -Force }
    }
}

function Test-MarkerRestored {
    # the marker's hashes against the folder now; $true when every one matches and no png is extra
    $lines = @(Get-Content -LiteralPath $script:Marker | Select-Object -Skip 1 | Where-Object { $_ })
    $want = @{}
    foreach ($l in $lines) { $p = $l -split '\|'; $want[$p[0]] = $p[1] }
    $now = Get-FileHashes $script:GoldDir
    foreach ($n in $want.Keys) { if ($now[$n] -ne $want[$n]) { return $false } }
    foreach ($n in $now.Keys) { if (-not $want.ContainsKey($n)) { return $false } }
    $true
}

function Invoke-MarkerRecovery {
    if (-not (Test-Path -LiteralPath $script:Marker)) { return }
    $stampWas = (Get-Content -LiteralPath $script:Marker -TotalCount 1)
    Write-Host "NOTE a marker from a killed run ($stampWas) was left: restoring native/overlay/goldens from $script:Aside first"
    if (-not (Test-Path -LiteralPath $script:Aside)) { throw "marker $script:Marker left but its aside copy $script:Aside is gone: restore native/overlay/goldens by hand (git checkout, or your own copy)" }
    Restore-Goldens $script:Aside
    if (-not (Test-MarkerRestored)) { throw "the restore from $script:Aside did not match the marker's hashes: marker kept, look at native/overlay/goldens" }
    Remove-Item -LiteralPath $script:Marker -Force
    $script:Recovered = $stampWas
    Write-Host "NOTE restored from the aside copy of $stampWas and verified by hash"
}

function Get-GitState {
    if (-not (Get-Command git -ErrorAction SilentlyContinue)) { throw 'git is not on PATH: the before/after tree comparison cannot be made' }
    $was = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & git -C $script:Root diff --quiet -- native/overlay/goldens 2>$null
        $q = $LASTEXITCODE
        $st = (@(& git -C $script:Root status --porcelain -- native/overlay/goldens 2>$null) -join "`n")
    } finally { $ErrorActionPreference = $was }
    [pscustomobject]@{ Quiet = $q; Status = $st }
}

function Get-FileHashes {
    param([string]$Dir)
    $h = @{}
    foreach ($f in Get-ChildItem -LiteralPath $Dir -Filter '*.png' -File | Where-Object { $_.Name -notlike '*.actual.png' }) {
        $h[$f.Name] = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash
    }
    $h
}

# a PNG read whole and cloned into its own 32bpp bitmap (no file lock, no resample)
function Read-Bmp {
    param([string]$Path)
    $ms = New-Object IO.MemoryStream(, [IO.File]::ReadAllBytes($Path))
    try {
        $t = New-Object Drawing.Bitmap($ms)
        try { $t.Clone((New-Object Drawing.Rectangle(0, 0, $t.Width, $t.Height)), [Drawing.Imaging.PixelFormat]::Format32bppArgb) } finally { $t.Dispose() }
    } finally { $ms.Dispose() }
}

# pixels differing in any channel; or a string saying the sizes differ
function Get-PairDiff {
    param([string]$A, [string]$B)
    $x = Read-Bmp $A; $y = Read-Bmp $B
    try {
        if ($x.Width -ne $y.Width -or $x.Height -ne $y.Height) {
            return [pscustomobject]@{ Same = $false; Count = -1; Total = 0; Text = ('sizes differ: {0}x{1} vs {2}x{3}' -f $x.Width, $x.Height, $y.Width, $y.Height) }
        }
        $d = Get-LiveDiff $x $y -Tolerance 0
        $tot = $x.Width * $x.Height
        [pscustomobject]@{ Same = $true; Count = $d.Count; Total = $tot; Text = ('{0} of {1} px differ' -f $d.Count, $tot) }
    } finally { $x.Dispose(); $y.Dispose() }
}

function Test-IsDark { param([string]$Name) $b = $Name -replace '\.png$', ''; $b -match 'dark' -or $b -eq 'panel-light-said' }
function Test-IsCardSpeech { param([string]$Name) $Name -match '^(card-|hud-say-)' }

# under -Skip nothing is written, so a check that only re-counts an earlier stamp's files or an untouched folder is a HAND
function Check-Written {
    param([string]$Id, [bool]$Ok, [string]$Text)
    if ($Skip) { Hand $Id "-Skip: nothing written this run (not a PASS): $Text" } else { Check $Id $Ok $Text }
}

function Invoke-GoldenWrite {
    if ($script:Look) { return $script:Look }
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $run = Join-Path $script:Out $stamp
    $kept = Join-Path $run 'kept'; $new = Join-Path $run 'new'; $ref = Join-Path $run 'ref'
    foreach ($d in $kept, $new, $ref) { New-Item -ItemType Directory -Force $d | Out-Null }
    $look = [ordered]@{ Stamp = $stamp; Run = $run; Kept = $kept; New = $new; Ref = $ref; Before = $null; After = $null
        NewNames = @(); CargoExit = $null; TimedOut = $false; Passed = 0; Failed = 0; Log = (Join-Path $run 'cargo-test.log'); Skipped = [bool]$Skip
        GitBefore = $null; StrayBefore = @(); StrayRemoved = @(); Restored = $null }
    $script:Look = $look
    $gd = $script:GoldDir
    Invoke-MarkerRecovery   # a no-op unless a killed run left its marker (the start-of-run call has run already)
    # everything below is taken BEFORE anything is touched, after any recovery
    $look.Before = Get-FileHashes $gd
    $look.GitBefore = Get-GitState
    $look.StrayBefore = @(Get-ChildItem -LiteralPath $gd -Filter '*.actual.png' -File | ForEach-Object { $_.Name })
    # the kept files, aside: the sheet's "kept" column
    foreach ($n in $look.Before.Keys) { Copy-Item -LiteralPath (Join-Path $gd $n) -Destination (Join-Path $kept $n) }
    if (Test-Path -LiteralPath $script:RefPng) { Copy-Item -LiteralPath $script:RefPng -Destination (Join-Path $ref 'png_trk.png') }
    if ($Skip) {
        # no cargo: the newest earlier stamp's new\ stands in
        $prev = Get-ChildItem -LiteralPath $script:Out -Directory | Where-Object { $_.Name -ne $stamp -and (Test-Path (Join-Path $_.FullName 'new')) } | Sort-Object Name | Select-Object -Last 1
        if ($prev) { foreach ($f in Get-ChildItem -LiteralPath (Join-Path $prev.FullName 'new') -Filter '*.png') { Copy-Item -LiteralPath $f.FullName -Destination $new } }
        $look.NewNames = @(Get-ChildItem -LiteralPath $new -Filter '*.png' | ForEach-Object { $_.Name })
        $look.After = Get-FileHashes $gd
        return $look
    }
    # the aside copy and the marker, before the first overwrite
    if (Test-Path -LiteralPath $script:Aside) { Remove-Item -LiteralPath $script:Aside -Recurse -Force }
    New-Item -ItemType Directory -Force $script:Aside | Out-Null
    foreach ($n in $look.Before.Keys) { Copy-Item -LiteralPath (Join-Path $gd $n) -Destination (Join-Path $script:Aside $n) }
    $mk = @($stamp) + @($look.Before.Keys | Sort-Object | ForEach-Object { "$_|$($look.Before[$_])" })
    Set-Content -LiteralPath $script:Marker -Value $mk -Encoding ASCII
    $began = Get-Date
    $was = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $envWas = $env:CHATQ_GOLDENS
    $cargoProc = $null
    try {
        $env:CHATQ_GOLDENS = 'write'
        $cargo = (Get-Command cargo -ErrorAction Stop).Source
        $r = $script:Root
        # --test-threads=4: a few pointer tests time a hold by the wall
        # clock and fail under the full parallel run (TESTING.md, "Overlay
        # card"); they pass at 4 threads
        $argLine = 'test --manifest-path "{0}" --config "{1}" --target-dir "{2}" -p chatq-overlay -j 4 -- --test-threads=4' -f (Join-Path $r 'native\overlay\Cargo.toml'), (Join-Path $r 'native\.cargo\config.toml'), (Join-Path $r 'native\overlay\target\live')
        $so = Join-Path $run 'cargo-stdout.txt'; $se = Join-Path $run 'cargo-stderr.txt'
        $cargoProc = Start-Process -FilePath $cargo -ArgumentList $argLine -NoNewWindow -PassThru -RedirectStandardOutput $so -RedirectStandardError $se
        $null = $cargoProc.Handle   # keeps the exit code readable on 5.1
        if ($cargoProc.WaitForExit([int]($CargoMinutes * 60000))) {
            $cargoProc.WaitForExit()
            $look.CargoExit = $cargoProc.ExitCode
        } else {
            $look.TimedOut = $true
            $look.CargoExit = 'timeout'
            # only the cargo this script started, and its own children
            & taskkill /PID $cargoProc.Id /T /F 2>&1 | Out-Null
            Start-Sleep -Milliseconds 500
        }
        Set-Content -LiteralPath $look.Log -Value ((Read-LiveFile $so) + "`r`n" + (Read-LiveFile $se)) -Encoding ASCII
    } catch {
        $look.CargoExit = "error: $($_.Exception.Message)"
        Write-Host "     the cargo step failed to run: $($_.Exception.Message)"
    } finally {
        $ErrorActionPreference = $was
        if ($null -eq $envWas) { Remove-Item Env:\CHATQ_GOLDENS -ErrorAction SilentlyContinue } else { $env:CHATQ_GOLDENS = $envWas }
        # collect what was written (changed or new since the start), then put the kept files back
        foreach ($f in Get-ChildItem -LiteralPath $gd -Filter '*.png' -File) {
            if ($f.Name -like '*.actual.png') { continue }
            if ($f.LastWriteTime -ge $began.AddSeconds(-1)) { Copy-Item -LiteralPath $f.FullName -Destination (Join-Path $new $f.Name) -Force }
        }
        Restore-Goldens $script:Aside
        # a .actual.png this run made (a golden that did not match) is the run's own mess
        foreach ($f in Get-ChildItem -LiteralPath $gd -Filter '*.actual.png' -File) {
            if ($look.StrayBefore -notcontains $f.Name) { Remove-Item -LiteralPath $f.FullName -Force; $look.StrayRemoved += $f.Name }
        }
        $look.After = Get-FileHashes $gd
        $look.Restored = Test-MarkerRestored
        if ($look.Restored) { Remove-Item -LiteralPath $script:Marker -Force } else { Write-Host "     the restore did not match the hashes taken before: marker kept at $script:Marker" }
    }
    $look.NewNames = @(Get-ChildItem -LiteralPath $new -Filter '*.png' | ForEach-Object { $_.Name })
    $txt = Read-LiveFile $look.Log
    foreach ($x in [regex]::Matches($txt, 'test result: (\w+)\. (\d+) passed; (\d+) failed')) { $look.Passed += [int]$x.Groups[2].Value; $look.Failed += [int]$x.Groups[3].Value }
    $look
}

# The tree as it was before the run, measured again now: the hashes taken before
# anything was touched, and `git diff --quiet` + `git status --porcelain` for the
# goldens folder before vs now (the user's tree may already carry golden changes,
# so not against HEAD). Taken live, after the restore, so it fails if the restore
# left a byte or a file different.
function Test-KeptUnchanged {
    param($Look)
    $now = Get-FileHashes $script:GoldDir
    $bad = @()
    foreach ($n in $Look.Before.Keys) { if ($now[$n] -ne $Look.Before[$n]) { $bad += $n } }
    foreach ($n in $now.Keys) { if (-not $Look.Before.ContainsKey($n)) { $bad += "+$n" } }
    $g = Get-GitState
    $gitSame = ($g.Quiet -eq $Look.GitBefore.Quiet -and $g.Status -eq $Look.GitBefore.Status -and @(0, 1) -contains $g.Quiet)
    $stray = @(Get-ChildItem -LiteralPath $script:GoldDir -Filter '*.actual.png' -File -ErrorAction SilentlyContinue | Where-Object { $Look.StrayBefore -notcontains $_.Name })
    $ok = ($bad.Count -eq 0 -and $gitSame -and $stray.Count -eq 0 -and $Look.Before.Count -gt 100)
    [pscustomobject]@{ Ok = $ok; Bad = $bad; Count = $Look.Before.Count; Stray = $stray.Count; Git = "git diff --quiet exit $($Look.GitBefore.Quiet) before, $($g.Quiet) now; git status --porcelain $(if ($g.Status -eq $Look.GitBefore.Status) { 'same' } else { 'DIFFERS' }) ($(@($g.Status -split "`n" | Where-Object { $_ }).Count) lines)" }
}

function Test-WriteRan {
    param($Look, [string]$Id)
    if ($Look.Skipped) { Hand $Id '-Skip: the cargo write was not run, the sheet uses the last stamp'; return }
    if ($Look.TimedOut) { Check $Id $false "cargo test timed out after $CargoMinutes min and was killed (goldens restored: $($Look.Restored)); log $($Look.Log)"; return }
    Check $Id ($Look.CargoExit -eq 0 -and $Look.Failed -eq 0 -and $Look.Passed -gt 100) "cargo test with CHATQ_GOLDENS=write: exit $($Look.CargoExit), $($Look.Passed) passed, $($Look.Failed) failed (log $($Look.Log))"
}

$sc = [ordered]@{}

$sc['goldens-look.1'] = @{ What = 'the dark goldens written fresh (CHATQ_GOLDENS=write, target/live), the kept PNGs restored byte for byte'; Run = {
        $id = 'goldens-look.1'
        $look = Invoke-GoldenWrite
        Test-WriteRan $look $id
        $dark = @($look.Before.Keys | Where-Object { Test-IsDark $_ })
        $got = @($look.NewNames | Where-Object { Test-IsDark $_ })
        $miss = @($dark | Where-Object { $got -notcontains $_ })
        Check-Written $id ($dark.Count -gt 20 -and $miss.Count -eq 0) "the write ran and produced every dark golden (the set is the tracked goldens' own names; this proves the write, not the look): $($got.Count) of $($dark.Count) in $($look.New); missing: $($miss -join ', ')"
        $bad = @($got | Where-Object { try { $b = Read-Bmp (Join-Path $look.New $_); $r = ($b.Width -lt 8 -or $b.Height -lt 8); $b.Dispose(); $r } catch { $true } })
        Check-Written $id ($got.Count -gt 0 -and $bad.Count -eq 0) "each new dark file is a readable PNG of at least 8x8 (the write made a real image, not that it looks right): bad $($bad -join ', ')"
        $k = Test-KeptUnchanged $look
        Check-Written $id $k.Ok "kept files unchanged after the restore: $($k.Count) hashes taken before anything was touched, changed or added: $($k.Bad -join ', '); $($k.Git); stray .actual.png made by the run: $($k.Stray) (removed by the run: $($look.StrayRemoved.Count)); restored from aside copy: $($look.Restored)"
        $moved = @($got | Where-Object { (Get-FileHash -LiteralPath (Join-Path $look.New $_) -Algorithm SHA256).Hash -ne $look.Before[$_] })
        Write-Host "     $($moved.Count) of $($got.Count) dark renders differ from the kept file (the sheet counts the pixels)"
        Hand $id "look at $($look.Run)\index.html: the dark look's colours, the red and green marks, cut-off red, the cyan and gold, on each new dark render, before any is kept"
    } }

$sc['goldens-look.2'] = @{ What = 'the card-* and hud-say-* goldens written fresh, beside design/cp-ui/ref/quest/png_trk.png'; Run = {
        $id = 'goldens-look.2'
        $look = Invoke-GoldenWrite
        Test-WriteRan $look $id
        $cs = @($look.Before.Keys | Where-Object { Test-IsCardSpeech $_ })
        $got = @($look.NewNames | Where-Object { Test-IsCardSpeech $_ })
        $miss = @($cs | Where-Object { $got -notcontains $_ })
        Check-Written $id ($cs.Count -gt 20 -and $miss.Count -eq 0) "the write ran and produced every card and speech golden (the set is the tracked goldens' own names; this proves the write, not the look): $($got.Count) of $($cs.Count); missing: $($miss -join ', ')"
        $ref = Join-Path $look.Ref 'png_trk.png'
        $rb = $null
        try { $rb = Read-Bmp $ref } catch { }
        Check $id ($rb -and $rb.Width -gt 100 -and $rb.Height -gt 100) "the design reference png_trk.png was copied into the run folder and reads as an image over 100x100 (a check of the copy, not of the look): $(if ($rb) { "$($rb.Width)x$($rb.Height)" } else { 'unreadable' })"
        if ($rb) { $rb.Dispose() }
        $k = Test-KeptUnchanged $look
        Check-Written $id $k.Ok "kept files unchanged after the restore: $($k.Count) hashes taken before, changed or added: $($k.Bad -join ', '); $($k.Git)"
        Hand $id "look at $($look.Run)\index.html: each card-* and hud-say-* beside png_trk.png - crisp strokes, a thin dark rim, looked at 6x; the reference is a 1200x660 design still, so no pixel count is meaningful against it"
    } }

$sc['goldens-look.3'] = @{ What = 'index.html built, each golden kept vs new (and the reference) with a pixel count per pair'; Run = {
        $id = 'goldens-look.3'
        $look = Invoke-GoldenWrite
        $esc = { param($s) [Net.WebUtility]::HtmlEncode([string]$s) }
        $names = @($look.Before.Keys | Sort-Object)
        $rows = New-Object Text.StringBuilder
        $script:pngMetaOnly = 0; $nPairs = 0; $nSame = 0; $nDiffer = 0; $nSize = 0; $imgs = 0; $hashEqBad = 0; $diffBad = 0
        foreach ($sect in @(
                @{ T = 'The dark look'; F = { param($n) Test-IsDark $n } },
                @{ T = 'Card and speech goldens, beside png_trk.png'; F = { param($n) (Test-IsCardSpeech $n) -and -not (Test-IsDark $n) } },
                @{ T = 'The other goldens'; F = { param($n) -not (Test-IsDark $n) -and -not (Test-IsCardSpeech $n) } })) {
            [void]$rows.AppendLine("<h2>$(& $esc $sect.T)</h2><table>")
            [void]$rows.AppendLine('<tr><th>golden</th><th>kept</th><th>new</th><th>design reference</th></tr>')
            foreach ($n in $names) {
                $base = $n -replace '\.png$', ''
                if (-not (& $sect.F $base)) { continue }
                $kp = Join-Path $look.Kept $n; $np = Join-Path $look.New $n
                $cell = 'not written this run'
                $count = ''
                if (Test-Path -LiteralPath $np) {
                    $d = Get-PairDiff $kp $np
                    $nPairs++
                    $hEq = ((Get-FileHash -LiteralPath $kp -Algorithm SHA256).Hash -eq (Get-FileHash -LiteralPath $np -Algorithm SHA256).Hash)
                    if ($hEq -and $d.Same -and $d.Count -ne 0) { $hashEqBad++ }
                    if (-not $hEq -and $d.Same -and $d.Count -eq 0) { $script:pngMetaOnly++ }
                    if (-not $d.Same) { $nSize++ } elseif ($d.Count -eq 0) { $nSame++ } else { $nDiffer++ }
                    $count = & $esc "kept vs new: $($d.Text)"
                    $cell = "<img src=`"new/$n`" loading=`"lazy`">"
                    $imgs++
                }
                $refCell = ''
                if ((Test-IsCardSpeech $base) -and (Test-Path -LiteralPath (Join-Path $look.Ref 'png_trk.png'))) {
                    $rd = if (Test-Path -LiteralPath $np) { Get-PairDiff $np (Join-Path $look.Ref 'png_trk.png') } else { $null }
                    $refCell = '<img src="ref/png_trk.png" loading="lazy">' + $(if ($rd) { '<br>new vs reference: ' + (& $esc $rd.Text) } else { '' })
                }
                $imgs++
                [void]$rows.AppendLine("<tr><td class=n>$(& $esc $base)<br><span>$count</span></td><td><img src=`"kept/$n`" loading=`"lazy`"></td><td>$cell</td><td>$refCell</td></tr>")
            }
            [void]$rows.AppendLine('</table>')
        }
        $head = "<!doctype html><html><head><meta charset=`"utf-8`"><title>goldens-look $($look.Stamp)</title><style>body{font:14px Segoe UI,sans-serif;background:#222;color:#ddd;margin:16px}table{border-collapse:collapse;margin-bottom:24px}td,th{border:1px solid #444;padding:6px;vertical-align:top}td.n{min-width:200px}td.n span{color:#9ab}img{image-rendering:pixelated;max-width:560px;background:#808}</style></head><body><h1>goldens-look $($look.Stamp)</h1><p>Written with CHATQ_GOLDENS=write into a copy; the kept files in native/overlay/goldens were put back byte for byte. $nPairs written, $nSame identical, $nDiffer differ, $nSize of another size. The look itself is for a person: nothing here decides whether a render is right.</p>"
        $html = Join-Path $look.Run 'index.html'
        [IO.File]::WriteAllText($html, $head + $rows.ToString() + '</body></html>', (New-Object Text.UTF8Encoding($false)))
        Check $id ((Test-Path -LiteralPath $html) -and (Get-Item -LiteralPath $html).Length -gt 2000 -and $nPairs -gt 100) "the sheet built: $html - $nPairs pairs counted, $nSame identical, $nDiffer differ, $nSize of another size"
        # the counts come from a compare that can say "differs": a self-test on tiny images this script draws (not goldens), and the counts against the byte hashes
        $st = Join-Path $script:Out 'selftest'
        if (Test-Path -LiteralPath $st) { Remove-Item -LiteralPath $st -Recurse -Force }
        New-Item -ItemType Directory -Force $st | Out-Null
        $mk = { param($path, $w, $h, $dot) $b = New-Object Drawing.Bitmap($w, $h); for ($i = 0; $i -lt $w; $i++) { for ($j = 0; $j -lt $h; $j++) { $b.SetPixel($i, $j, [Drawing.Color]::FromArgb(255, 10, 20, 30)) } }; if ($dot) { $b.SetPixel(2, 1, [Drawing.Color]::FromArgb(255, 200, 20, 30)) }; $b.Save($path, [Drawing.Imaging.ImageFormat]::Png); $b.Dispose() }
        & $mk (Join-Path $st 'a.png') 4 4 $false; & $mk (Join-Path $st 'a2.png') 4 4 $false; & $mk (Join-Path $st 'b.png') 4 4 $true; & $mk (Join-Path $st 'c.png') 5 4 $false
        $s1 = Get-PairDiff (Join-Path $st 'a.png') (Join-Path $st 'a2.png')
        $s2 = Get-PairDiff (Join-Path $st 'a.png') (Join-Path $st 'b.png')
        $s3 = Get-PairDiff (Join-Path $st 'a.png') (Join-Path $st 'c.png')
        Check $id ($s1.Same -and $s1.Count -eq 0 -and $s2.Same -and $s2.Count -eq 1 -and -not $s3.Same) "self-test of the pixel compare on tiny images this script draws (not the goldens): identical pair counts $($s1.Count), a one-pixel-different pair counts $($s2.Count), a different-size pair says '$($s3.Text)'"
        Check $id ($hashEqBad -eq 0 -and ($nSame + $nDiffer + $nSize) -eq $nPairs) "the sheet's counts agree with the byte hashes: pairs with equal bytes counted as differing: $hashEqBad; identical $nSame + differ $nDiffer + other size $nSize = $($nSame + $nDiffer + $nSize) of $nPairs pairs ($($script:pngMetaOnly) pairs differ in bytes only, same pixels)"
        # every image the sheet points at is a file there
        $text = [IO.File]::ReadAllText($html)
        $srcs = @([regex]::Matches($text, 'src="([^"]+)"') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
        $gone = @($srcs | Where-Object { -not (Test-Path -LiteralPath (Join-Path $look.Run $_)) })
        Check $id ($srcs.Count -gt 100 -and $gone.Count -eq 0) "every image the sheet names is there: $($srcs.Count) files, missing: $($gone -join ', ')"
        $k = Test-KeptUnchanged $look
        Check-Written $id $k.Ok "kept files still unchanged at the end: $($k.Count) hashes taken before, changed or added: $($k.Bad -join ', '); $($k.Git)"
        Hand $id "the look itself: open $html; a new golden is kept only after a person has looked (mv it over native/overlay/goldens)"
    } }

# one run at a time: run.lock is held open (FileShare None) for the whole run, before the marker or the goldens are touched
$script:LockFs = $null
if (-not $List) {
    New-Item -ItemType Directory -Force $script:Out | Out-Null
    $lockPath = Join-Path $script:Out 'run.lock'
    try { $script:LockFs = New-Object IO.FileStream($lockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None) }
    catch {
        Write-Host "FAIL goldens-look : another run holds $lockPath (could not open it exclusively): stopping before the marker or the goldens are touched"
        exit 1
    }
    Invoke-MarkerRecovery   # the start of every run
}
try { $rc = Invoke-LiveScenarios -Script 'goldens-look' -Scenarios $sc -Only $Only -List:$List }
finally { if ($script:LockFs) { $script:LockFs.Dispose() } }
exit $rc
