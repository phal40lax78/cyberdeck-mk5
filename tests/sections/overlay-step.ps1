# tests/sections/overlay-step.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# --- the overlay's steps (src/overlay-step.ps1, native/SPEC.md 3.9) ----------
Section 'overlay steps'

# Each step a child as the collector starts one, on a copy of the tool with
# data and a Claude home of its own: In written, the step run with no window
# and its exit code, Out and the time it took read back. -Exe: the edition
# to run it under; -Script: the step script in the root's src.
$osPs = (Get-Process -Id $PID).Path
# pwsh 7: this one, else one on the PATH, else the one this PC keeps off the
# PATH at C:\pwsh7; none, and the editions check is skipped
$osPw7 = if ($PSVersionTable.PSEdition -eq 'Core') { $osPs } else {
    $c = Get-Command pwsh -CommandType Application -EA SilentlyContinue | Select-Object -First 1
    if ($c) { $c.Source } elseif (Test-Path -LiteralPath 'C:\pwsh7\pwsh.exe') { 'C:\pwsh7\pwsh.exe' } else { $null }
}
$osPs51 = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$osStart = (Get-Process -Id $PID).StartTime.ToUniversalTime()
$osN = 0
function Invoke-OsStep([string]$Root, $Q, [string]$Exe = $osPs, [int]$Watcher = $PID, [int64]$Start = $osStart.Ticks, [string]$Script = 'overlay-step.ps1') {
    $script:osN++
    $in = Join-Path $Root "data\native\ostep-$PID-$($script:osN).in.json"
    $out = Join-Path $Root "data\native\ostep-$PID-$($script:osN).out.json"
    $text = if ($Q -is [string]) { $Q } else { $Q | ConvertTo-Json -Depth 8 }
    [System.IO.File]::WriteAllText($in, $text, $utf8)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$(Join-Path (Join-Path $Root 'src') $Script)`" -In `"$in`" -Out `"$out`" -Watcher $Watcher -WatcherStart $Start"
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.EnvironmentVariables['CLAUDE_CONFIG_DIR'] = Join-Path $Root 'claude'
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $p = [System.Diagnostics.Process]::Start($psi)
    $done = $p.WaitForExit(120000)
    if (-not $done) { $p.Kill(); $null = $p.WaitForExit(10000) }
    $ms = $sw.ElapsedMilliseconds
    $t = Read-TestFile $out
    Remove-Item -LiteralPath $in, $out -Force -EA SilentlyContinue
    [pscustomobject]@{ Exit = $(if ($done) { $p.ExitCode } else { 'hung' }); Text = $t; Out = $(if ($t) { $t | ConvertFrom-Json } else { $null }); Ms = $ms }
}
function New-OsIn([string]$Op, $A, [string]$Version = $script:ChatVersion) {
    [ordered]@{ v = 1; op = $Op; version = $Version; hostPid = $PID; args = $(if ($null -ne $A) { $A } else { [ordered]@{} }) }
}
# every file and folder under a root, by path: its length and write time -
# what a step that writes nothing leaves as it found it
function Get-OsTree([string]$Root, [string[]]$Skip) {
    $t = @{}
    foreach ($i in @(Get-ChildItem -LiteralPath $Root -Recurse -Force -EA SilentlyContinue)) {
        if ($Skip | Where-Object { $i.FullName -like $_ }) { continue }
        $t[$i.FullName] = if ($i.PSIsContainer) { 'dir' } else { "$($i.Length)|$($i.LastWriteTimeUtc.Ticks)" }
    }
    $t
}
function Compare-OsTree($A, $B) {
    @(foreach ($k in @($A.Keys) + @($B.Keys) | Sort-Object -Unique) { if ($A[$k] -ne $B[$k]) { "$k $($A[$k]) -> $($B[$k])" } })
}

$osRoot = Join-Path $sb 'overlay-step'
Remove-Item -LiteralPath $osRoot -Recurse -Force -EA SilentlyContinue
foreach ($d in 'data\native', 'data\auto', 'data\host-work', 'claude\sessions') { $null = New-Item -ItemType Directory -Path (Join-Path $osRoot $d) -Force }
Copy-Item -LiteralPath (Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1') -Destination $osRoot -Force
Copy-Item -LiteralPath (Join-Path $sb 'tool\src') -Destination $osRoot -Recurse -Force
Copy-SuiteBin $osRoot
$osHome = Join-Path $osRoot 'claude'
$osProj = Join-Path $work 'projA'
# A: cut off 2 h ago, its reset 1 h ahead - a row. B: cut off too, but its
# session at work in the registry, by a process the step is fed - no row.
# C: cut off 30 h ago, its reset 29 h behind - past the 12 h keep, no row.
$osReset = [DateTimeOffset]::UtcNow.AddHours(1).ToUnixTimeSeconds()
$osIdA = [guid]::NewGuid().ToString(); $osIdB = [guid]::NewGuid().ToString(); $osIdC = [guid]::NewGuid().ToString()
$osPathA = New-FakeChat $osProj $osIdA 'Step chat A' 2 @('carry on') -CutOff -ResetsAt $osReset -HomeDir $osHome
$null = New-FakeChat $osProj $osIdB 'Step chat B' 2 @('carry on') -CutOff -ResetsAt $osReset -HomeDir $osHome
$null = New-FakeChat $osProj $osIdC 'Step chat C' 30 @('carry on') -CutOff -ResetsAt ([DateTimeOffset]::UtcNow.AddHours(-29).ToUnixTimeSeconds()) -HomeDir $osHome
# B's process is this one, named claude in what the step is fed: no
# Get-Process would find it so
$osMe = Get-Process -Id $PID
$osFt = $osMe.StartTime.ToFileTimeUtc()
[System.IO.File]::WriteAllText((Join-Path $osHome "sessions\$PID.json"), ([ordered]@{ pid = $PID; sessionId = $osIdB; cwd = $osProj; status = 'busy'; kind = 'interactive'
            procStart = "$osFt"; startedAt = [DateTimeOffset]::new($osMe.StartTime).ToUnixTimeMilliseconds() + 1000 } | ConvertTo-Json), $utf8)
$osProcs = @([ordered]@{ pid = $PID; parent = 0; name = 'claude'; start = $osMe.StartTime.ToUniversalTime().ToString('o') })
# what a look must leave: an answered marker 9 days old, which a look that
# prunes deletes, and a restart's note whose host is gone with no goneAt
# yet, which one that keeps notes writes
$osOldMark = Join-Path $osRoot 'data\auto\aaaa_bbbb.json'
[System.IO.File]::WriteAllText($osOldMark, '{"answer":"leave"}', $utf8)
[System.IO.File]::SetLastWriteTimeUtc($osOldMark, [datetime]::UtcNow.AddDays(-9))
$osNote = Join-Path $osRoot 'data\host-work\999999.json'
[System.IO.File]::WriteAllText($osNote, ([ordered]@{ at = (Get-Date).AddHours(-1).ToUniversalTime().ToString('o'); hostPid = 999999; hostStart = '2020-01-01T00:00:00.0000000Z'; chats = @() } | ConvertTo-Json), $utf8)
$osCarry = Join-Path $osRoot 'data\native\overlay-carry-look.clixml'
$osSkip = @((Join-Path $osRoot 'data\native\ostep-*'), $osCarry)
$osLookIn = New-OsIn 'look' ([ordered]@{ peek = $true; procs = $osProcs; idleSeconds = 12.5 })
# an Out's time as epoch ms: pwsh 7's ConvertFrom-Json has made a date of it
$osMs = {
    param($v)
    if (-not $v) { return $null }
    if ($v -is [datetime]) { return [DateTimeOffset]::new($v.ToUniversalTime()).ToUnixTimeMilliseconds() }
    [DateTimeOffset]::Parse([string]$v, [System.Globalization.CultureInfo]::InvariantCulture).ToUnixTimeMilliseconds()
}

# --- bad input, the version, a ping ------------------------------------------
$osBad = @()
$r = Invoke-OsStep $osRoot '{"v":1,"op":"nope","version":"x","args":{}}'
if ($r.Exit -ne 0 -or $r.Out.ok -ne $false -or $r.Out.error -ne 'bad step input' -or $null -ne $r.Out.result) { $osBad += "op not known: exit $($r.Exit) / $($r.Text)" }
$r = Invoke-OsStep $osRoot '{"v":2,"op":"ping","args":{}}'
if ($r.Exit -ne 0 -or $r.Out.error -ne 'bad step input') { $osBad += "v 2: exit $($r.Exit) / $($r.Text)" }
$r = Invoke-OsStep $osRoot 'not json'
if ($r.Exit -ne 0 -or $r.Out.error -ne 'bad step input') { $osBad += "not JSON: exit $($r.Exit) / $($r.Text)" }
Check 'an overlay step given In it cannot take - an op not known, another v, no JSON - exits 0 with Out saying bad step input, nothing run' (-not $osBad) ($osBad -join ' || ')

$r = Invoke-OsStep $osRoot (New-OsIn 'look' $null '0.0.1')
Check 'an overlay step of another version says so in Out and runs nothing: no look, no carry' (
    $r.Exit -eq 0 -and $r.Out.ok -eq $false -and $r.Out.error -ceq "version $script:ChatVersion is not 0.0.1" -and -not (Test-Path -LiteralPath $osCarry)) "exit $($r.Exit) / $($r.Text)"

$r = Invoke-OsStep $osRoot (New-OsIn 'ping' $null)
Check 'a ping: exit 0, ok, the version' ($r.Exit -eq 0 -and $r.Out.ok -eq $true -and $r.Out.result.version -ceq $script:ChatVersion -and $null -eq $r.Out.error) "exit $($r.Exit) / $($r.Text)"

# --- the peek look writes nothing --------------------------------------------
$osBefore = Get-OsTree $osRoot $osSkip
$osLook = Invoke-OsStep $osRoot $osLookIn
$osAfter = Get-OsTree $osRoot $osSkip
$osRows = @($osLook.Out.result.cutOff)
$osBad = @()
if ($osLook.Exit -ne 0 -or $osLook.Out.ok -ne $true) { $osBad += "exit $($osLook.Exit) / $($osLook.Text)" }
elseif ((@($osRows | ForEach-Object { $_.id }) -join ',') -ne $osIdA) { $osBad += "rows $(@($osRows | ForEach-Object { $_.id }) -join ',') for A $osIdA (B $osIdB, C $osIdC)" }
else {
    $a = $osRows[0]
    if ($a.why -cne 'limit' -or $a.title -cne 'Step chat A' -or $a.path -ne $osPathA -or $a.cwd -ne $osProj -or $a.cause -ne '') { $osBad += "row $($a | ConvertTo-Json -Compress)" }
    if ((& $osMs $a.resetsAt) -ne $osReset * 1000) { $osBad += "resetsAt $($a.resetsAt)" }
    if (-not (& $osMs $a.at) -or [math]::Abs((& $osMs $a.at) - [DateTimeOffset]::UtcNow.AddHours(-2).ToUnixTimeMilliseconds()) -gt 120000) { $osBad += "at $($a.at)" }
}
if ($osLook.Out.result.compiles -ne 0 -or $osLook.Out.result.wmi -ne 0) { $osBad += "compiles $($osLook.Out.result.compiles), wmi $($osLook.Out.result.wmi)" }
$osDiff = Compare-OsTree $osBefore $osAfter
if ($osDiff) { $osBad += "written: $($osDiff -join '; ')" }
# fed no process, B's session is no one's: its row is there
$r = Invoke-OsStep $osRoot (New-OsIn 'look' ([ordered]@{ peek = $true; procs = @() }))
if ((@($r.Out.result.cutOff | ForEach-Object { $_.id } | Sort-Object) -join ',') -ne (@($osIdA, $osIdB | Sort-Object) -join ',')) { $osBad += "fed none: $($r.Text)" }
# and the marker -NoPrune left is one a look that prunes deletes
$osAutoWas = $script:ChatqAutoDir
try {
    $script:ChatqAutoDir = Join-Path $osRoot 'data\auto'
    $null = Read-ChatqAskState -NoPrune
    if (-not (Test-Path -LiteralPath $osOldMark)) { $osBad += '-NoPrune deleted the old marker' }
    $null = Read-ChatqAskState
    if (Test-Path -LiteralPath $osOldMark) { $osBad += 'a pruning read left the old marker' }
}
finally { $script:ChatqAutoDir = $osAutoWas }
Check 'a peek look as a step: the cut-off rows the overlay would show (one at work, by the process table it is fed, and one past the 12 h left out), no compile, no WMI query, and nothing written - the old marker a pruning read deletes, the gone host''s note, the logs as they were' (
    -not $osBad) ($osBad -join ' || ')

# --- the carry ----------------------------------------------------------------
# The look's caches kept for the next, tagged with the version: a title
# changed in the carry is the one the next look gives - it read the
# transcript from the carry, not again - and under another version the
# carry is dropped and the transcript read anew.
$osBad = @()
$c = try { Import-Clixml -LiteralPath $osCarry } catch { $null }
if ($c -isnot [hashtable] -or $c['Version'] -cne $script:ChatVersion -or -not $c['Caches']['CutCache'] -or -not $c['Caches']['CutCache'].ContainsKey($osPathA)) { $osBad += "carry: $(if ($c) { "version $($c['Version']), caches $(@($c['Caches'].Keys) -join ',')" } else { 'none' })" }
else {
    $c['Caches']['CutCache'][$osPathA].Row.Title = 'from the carry'
    Export-Clixml -LiteralPath $osCarry -InputObject $c -Depth 64
    $r = Invoke-OsStep $osRoot $osLookIn
    if (@($r.Out.result.cutOff).Count -ne 1 -or $r.Out.result.cutOff[0].title -cne 'from the carry') { $osBad += "kept: $($r.Text)" }
    $c = Import-Clixml -LiteralPath $osCarry
    $c['Version'] = '0.0.1'
    $c['Caches']['CutCache'][$osPathA].Row.Title = 'from an old carry'
    Export-Clixml -LiteralPath $osCarry -InputObject $c -Depth 64
    $r = Invoke-OsStep $osRoot $osLookIn
    if (@($r.Out.result.cutOff).Count -ne 1 -or $r.Out.result.cutOff[0].title -cne 'Step chat A') { $osBad += "another version's: $($r.Text)" }
    $c = Import-Clixml -LiteralPath $osCarry
    if ($c['Version'] -cne $script:ChatVersion) { $osBad += "kept again as $($c['Version'])" }
}
Check 'the look''s carry: kept in data/native with the version, read by the next look, and dropped when another version kept it' (-not $osBad) ($osBad -join ' || ')

# --- dates under both editions ------------------------------------------------
# The same look under Windows PowerShell 5.1 and pwsh 7: the same rows, the
# times the same ISO strings - pwsh 7's ConvertFrom-Json reads the fed
# process starts and the transcript's stamps as dates, 5.1's as strings,
# and both find B's at work. The carry goes before each, so each edition
# reads the transcript itself rather than the other's cached row.
if ($osPw7) {
    $osBad = @()
    $osEd = @(foreach ($e in $osPs51, $osPw7) {
            Remove-Item -LiteralPath $osCarry -Force -EA SilentlyContinue
            Invoke-OsStep $osRoot $osLookIn $e
        })
    foreach ($r in $osEd) { if ($r.Exit -ne 0 -or $r.Out.ok -ne $true -or @($r.Out.result.cutOff).Count -ne 1) { $osBad += "exit $($r.Exit) / $($r.Text)" } }
    if ($osEd.Count -ge 2 -and -not $osBad) {
        $x = $osEd[0].Text | ConvertFrom-Json; $y = $osEd[1].Text | ConvertFrom-Json
        # read here as text: this edition's ConvertFrom-Json may make dates of them
        $sx = [regex]::Matches($osEd[0].Text, '"(resetsAt|at)":\s*"([^"]+)"') | ForEach-Object { $_.Groups[1].Value + '=' + $_.Groups[2].Value }
        $sy = [regex]::Matches($osEd[1].Text, '"(resetsAt|at)":\s*"([^"]+)"') | ForEach-Object { $_.Groups[1].Value + '=' + $_.Groups[2].Value }
        if (($sx -join ',') -cne ($sy -join ',') -or @($sx).Count -ne 2) { $osBad += "times $($sx -join ',') / $($sy -join ',')" }
        if (@($sx | Where-Object { $_ -notmatch '=\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}0000Z$' }).Count) { $osBad += "not ISO UTC: $($sx -join ',')" }
        if ($x.result.cutOff[0].id -ne $y.result.cutOff[0].id) { $osBad += 'rows differ' }
    }
    Check 'a look under Windows PowerShell 5.1 and under pwsh 7, each from no carry: the same row, its times the same ISO UTC strings, B at work in both by the process table fed' (-not $osBad) ($osBad -join ' || ')
}
else { Write-Host '    (no pwsh 7 here - the 5.1 and pwsh 7 look skipped)' -ForegroundColor DarkGray }

# --- the parent, and a load that fails -----------------------------------------
# With a live pid whose start is 2 s off, as a reused pid's is, the step ends
# itself before the op: no Out, no carry written
Remove-Item -LiteralPath $osCarry -Force -EA SilentlyContinue
$r = Invoke-OsStep $osRoot $osLookIn $osPs $PID ($osStart.Ticks + 20000000)
Check 'an overlay step whose collector is gone - its pid alive, its start 2 s off - ends itself: no Out, no carry' (
    $r.Exit -in -1, 137 -and $null -eq $r.Text -and -not (Test-Path -LiteralPath $osCarry)) "exit $($r.Exit) / $($r.Text)"

# The collector gone while the op ran: a copy of the step whose parent test
# says alive the first time and gone after, each asking noted in a file. The
# look runs and its carry is ready, but the step ends itself at the check
# after the op, before the carry is kept or Out written.
$osTwice = Join-Path $osRoot 'src\overlay-step-twice.ps1'
$osAsked = Join-Path $osRoot 'asked.txt'
$osStepText = [System.IO.File]::ReadAllText((Join-Path $osRoot 'src\overlay-step.ps1'))
$osRun = 'Invoke-ChatOverlayStep -In $In -Out $Out'
$osSeam = "`$script:ChatqStepParent = { [System.IO.File]::AppendAllText('$osAsked', 'x'); [System.IO.File]::ReadAllText('$osAsked').Length -lt 2 }`n"
[System.IO.File]::WriteAllText($osTwice, $osStepText.Replace($osRun, $osSeam + $osRun), $utf8)
Remove-Item -LiteralPath $osCarry, $osAsked -Force -EA SilentlyContinue
$r = Invoke-OsStep $osRoot $osLookIn -Script 'overlay-step-twice.ps1'
$osN2 = if (Test-Path -LiteralPath $osAsked) { [System.IO.File]::ReadAllText($osAsked).Length } else { 0 }
Check 'an overlay step whose collector goes while its look runs ends itself at the check after the op: asked twice, no Out, no carry' (
    $osStepText.Contains($osRun) -and $osN2 -eq 2 -and $r.Exit -in -1, 137 -and $null -eq $r.Text -and -not (Test-Path -LiteralPath $osCarry)) "asked $osN2, exit $($r.Exit) / $($r.Text)"

$osBrRoot = Join-Path $sb 'overlay-step-broken'
Remove-Item -LiteralPath $osBrRoot -Recurse -Force -EA SilentlyContinue
foreach ($d in (Join-Path $osBrRoot 'src'), (Join-Path $osBrRoot 'data\native')) { $null = New-Item -ItemType Directory -Path $d -Force }
Copy-Item -LiteralPath (Join-Path $sb 'tool\src\overlay-step.ps1') -Destination (Join-Path $osBrRoot 'src') -Force
[System.IO.File]::WriteAllText((Join-Path $osBrRoot 'Chat-Session-Agent-Mk5.ps1'), "throw 'a part that will not load'`n", $utf8)
$r = Invoke-OsStep $osBrRoot (New-OsIn 'ping' $null)
Check 'an overlay step whose loader throws exits 3 and writes no Out' ($r.Exit -eq 3 -and $null -eq $r.Text) "exit $($r.Exit) / $($r.Text)"

Remove-Item -LiteralPath $osRoot, $osBrRoot -Recurse -Force -EA SilentlyContinue
