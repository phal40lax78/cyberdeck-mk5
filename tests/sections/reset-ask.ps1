# tests/sections/reset-ask.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set,
# the overlay section's Set-OvSession, $sessDir and $projO among them.
#
# The reset ask (config autoContinue): once the usage limit is over, the
# overlay says how many chats it cut off, and continues them if you say so.
# The pure parts are driven with -Now; the collector with chats made here,
# every cut-off the sandbox had before them marked answered so that only
# these count. Config, seams, jobs, markers, the registry and the chats made
# here are put back at the end.

Section 'reset ask'
$raCfgWas = Read-TestFile $script:ChatqConfigPath
$raWas = @{ Usage = $script:ChatOverlayUsageSeam; Alive = $script:ChatqAliveSeam; Spawn = $script:ChatqSpawn; Send = $script:ChatqLiveSendSeam; Idle = $script:ChatqIdleSeam }
$raJobsBefore = @(Get-ChatqJobs | ForEach-Object { [string]$_.id })
$script:RaSpawns = 0
$script:ChatqSpawn = { $script:RaSpawns++; $true }
$script:ChatqAliveSeam = { param($e) $true }
Remove-Item -LiteralPath $script:ChatqAutoDir -Recurse -Force -EA SilentlyContinue
$raInv = [System.Globalization.CultureInfo]::InvariantCulture
# a time as the ask words it: HH:mm today, with the day otherwise
$raAt = { param([datetime]$d) if ($d.Date -eq (Get-Date).Date) { $d.ToString('HH:mm', $raInv) } else { $d.ToString('ddd HH:mm', $raInv) } }
$raMs = { param([datetime]$d) [DateTimeOffset]::new($d).ToUnixTimeMilliseconds() }
$raDot = [string][char]0x00B7
$raLog = { $p = Join-Path $script:ChatqLogDir 'overlay.log'; if (Test-Path -LiteralPath $p) { @([System.IO.File]::ReadAllLines($p, $utf8)) } else { @() } }
$raPaths = [System.Collections.Generic.List[string]]::new()

# --- the setting ----------------------------------------------------------------
$acOf = { param($v) Get-ChatqAutoContinue ([pscustomobject]@{ autoContinue = $v }) }
Check 'autoContinue: ask unless off or on - false and "false" read as off, "on" as the automatic mode; missing, true and anything else as ask' (
    (Get-ChatqAutoContinue ([pscustomobject]@{ other = 1 })) -eq 'ask' -and (& $acOf 'off') -eq 'off' -and (& $acOf ' OFF ') -eq 'off' -and (& $acOf $false) -eq 'off' -and
    (& $acOf 'false') -eq 'off' -and (& $acOf $true) -eq 'ask' -and (& $acOf 'on') -eq 'on' -and (& $acOf 'sideways') -eq 'ask' -and (& $acOf 'ask') -eq 'ask') "$(& $acOf $false) $(& $acOf 'on')"
$acSaid = @(Set-ChatqAutoContinue -Value off 6>&1 | ForEach-Object { "$_" })
$acTop = (Get-ChatqConfig).autoContinue
$acOv = (Get-ChatOverlayConfig).autoContinue
Set-ChatOverlayConfig @{ width = (Get-ChatOverlayConfig).width }
$acCfg = Get-ChatqConfig
$acUnder = [bool]($acCfg.PSObject.Properties['overlay'] -and $acCfg.overlay -and $acCfg.overlay.PSObject.Properties['autoContinue'])
$null = Set-ChatqAutoContinue -Value ask
Check 'Set-ChatqAutoContinue: config.json''s top level, never under overlay; the overlay''s config reads it from there, and its own saves leave it; it prints nothing' (
    ($acSaid -join '|') -eq 'off' -and $acTop -eq 'off' -and $acOv -eq 'off' -and $acCfg.autoContinue -eq 'off' -and -not $acUnder -and (Get-ChatOverlayConfig).autoContinue -eq 'ask') "$($acSaid -join '|') $acTop $acOv $($acCfg.autoContinue) $acUnder"

# --- one cut-off, one key ------------------------------------------------------------
$ckAt = [datetime]::new(2026, 9, 27, 12, 0, 0, [DateTimeKind]::Local)
$ckT = $ckAt.ToUniversalTime().Ticks
$ck1 = Get-ChatqCutKey ([pscustomobject]@{ Id = 'a5a5-1'; LimitUuid = 'u-1'; At = $ckAt })
$ck2 = Get-ChatqCutKey ([pscustomobject]@{ Id = 'a5a5-1'; At = $ckAt })
$ck3 = Get-ChatqCutKey ([pscustomobject]@{ Id = 'a5a5-1'; LimitUuid = $null; At = $ckAt.ToUniversalTime().ToString('o') })
$ck4 = Get-ChatqCutKey ([pscustomobject]@{ Id = 'a5a5-1' })
$ck5 = Get-ChatqCutKey ([pscustomobject]@{ Title = 'no id'; LimitUuid = 'u-1' })
$ck6 = Get-ChatqCutKey ([pscustomobject]@{ Id = 'a5a5-1'; LimitUuid = '..\x' })
$ck7 = Get-ChatqCutKey ([pscustomobject]@{ Id = 'a5 a5'; LimitUuid = 'u-1' })
Check 'a cut-off''s key: the chat and its limit record''s uuid; with none, the record''s time; none when there is neither, no id, or it would not make a file name' (
    $ck1 -eq 'a5a5-1_u-1' -and $ck2 -eq "a5a5-1_$ckT" -and $ck3 -eq $ck2 -and $null -eq $ck4 -and $null -eq $ck5 -and $null -eq $ck6 -and $null -eq $ck7) "$ck1 $ck2 $ck3 $ck4 $ck5 $ck6 $ck7"
$raIdU = 'a5a50000-0000-4000-8000-00000000000a'
$raUuidU = 'c5c50000-0000-4000-8000-00000000000a'
$raPaths.Add((New-FakeChat $projA $raIdU 'Uuid carrier' 3 @('carry it') -CutOff -ResetsAt ([DateTimeOffset]::UtcNow.AddHours(-2).ToUnixTimeSeconds()) -LimitUuid $raUuidU))
$raScanU = @(Get-ChatqCutOffChats @() -Hours 168 | Where-Object { $_.Id -eq $raIdU })
Check 'the cut-off scan''s rows carry the limit record''s uuid' ($raScanU.Count -eq 1 -and $raScanU[0].LimitUuid -eq $raUuidU -and (Get-ChatqCutKey $raScanU[0]) -eq "${raIdU}_$raUuidU") "$($raScanU.Count) $($raScanU[0].LimitUuid)"

# --- the pure decision ---------------------------------------------------------------
$N = [datetime]::new(2026, 9, 27, 14, 0, 0, [DateTimeKind]::Local)
$rr = {
    param([string]$Id, $ResetMin, [double]$AtMin = -120, [string]$Why = 'limit', $Uuid = 'u')
    [pscustomobject]@{ Id = $Id; Title = "title $Id"; Why = $Why; ResetsAt = $(if ($null -ne $ResetMin) { $N.AddMinutes($ResetMin) } else { $null })
        At = $N.AddMinutes($AtMin); LimitUuid = $(if ($Uuid) { "u-$Id" } else { $null }); Path = $null; Cwd = $projA }
}
$raRows = @(
    (& $rr 'p1' -30 -100), (& $rr 'p2' -5 -50), (& $rr 'p3' (-299 / 60.0) -40), (& $rr 'p4' 10 -30), (& $rr 'p5' -720 -900), (& $rr 'p6' -719 -800),
    (& $rr 'p7' $null -20 'overloaded'), (& $rr 'p8' $null -20), (& $rr 'p9' -30 -60), (& $rr 'p10' -30 -60), (& $rr 'p11' -30 -60), (& $rr 'p12' -30 -120),
    (& $rr 'p13' -30 -60), (& $rr 'p14' -30 -10 'limit' $null)
)
$raJ = @([pscustomobject]@{ sessionId = 'p10'; state = 'queued' }, [pscustomobject]@{ sessionId = 'p11'; state = 'running' }, [pscustomobject]@{ sessionId = 'p12'; state = 'done' })
$pa = Get-ChatqResetAsk -CutOff $raRows -Held @{ p9 = $true } -Asked @{ 'p13_u-p13' = $true } -Jobs $raJ -Now $N
$p14Key = "p14_$($N.AddMinutes(-10).ToUniversalTime().Ticks)"
$paWant = "$p14Key,p2_u-p2,p1_u-p1,p12_u-p12,p6_u-p6"
Check 'the ask: limit rows whose reset is 5 minutes or more and under 12 hours behind, newest first - not a 529, one with no reset, one reset 4:59 ago, one still ahead, one 12 hours over' (
    $pa -and (@($pa.Keys) -join ',') -eq $paWant -and (@($pa.Items | ForEach-Object { $_.Id }) -join ',') -eq 'p14,p2,p1,p12,p6' -and $pa.Count -eq 5 -and $pa.ResetsAt -eq $N.AddMinutes(-5)) "$(@($pa.Keys) -join ',') $($pa.ResetsAt)"
Check 'and not a chat with a job queued or running (a done one is no matter), one answered already, or one open in a terminal - that one named in Left' (
    @($pa.Left).Count -eq 1 -and $pa.Left[0].Title -eq 'title p9' -and $pa.Left[0].Why -eq 'terminal' -and (@($pa.Items.Id) -notcontains 'p10') -and (@($pa.Items.Id) -notcontains 'p11') -and (@($pa.Items.Id) -notcontains 'p13')) "$(@($pa.Left | ForEach-Object { "$($_.Title)/$($_.Why)" }) -join ',')"
$paL = Get-ChatqResetAsk -CutOff $raRows -Held @{} -Asked @{} -Jobs @() -Limited $true -Now $N
$paN = Get-ChatqResetAsk -CutOff @((& $rr 'p4' 10), (& $rr 'p9' -30)) -Held @{ p9 = $true } -Asked @{} -Jobs @() -Now $N
$paE = Get-ChatqResetAsk -CutOff @() -Held @{} -Asked @{} -Now $N
Check 'no ask while a window is at its limit with its reset ahead, or when no row is in - one left to a terminal alone makes none' ($null -eq $paL -and $null -eq $paN -and $null -eq $paE)

# --- the markers -----------------------------------------------------------------------
$mk1 = @(Save-ChatqAskAnswer -Keys @('m1_a', 'm2_b', 'bad/key', '') -Answer leave -Source test)
$mk2 = @(Save-ChatqAskAnswer -Keys @('m1_a') -Answer continue -Source console)
$mk3 = @(Save-ChatqAskAnswer -Keys @('m3_c') -Answer continue -Source overlay -Seqs @{ 'm3_c' = @(12, 13) })
$mj1 = Read-ChatqJson (Join-Path $script:ChatqAutoDir 'm1_a.json')
$mj3 = Read-ChatqJson (Join-Path $script:ChatqAutoDir 'm3_c.json')
Check 'an answer: one data/auto/<key>.json each - when, what, where, the jobs; one answered already is left as it was and counted; a bad key skipped' (
    ($mk1 -join ',') -eq 'm1_a,m2_b' -and ($mk2 -join ',') -eq 'm1_a' -and ($mk3 -join ',') -eq 'm3_c' -and $mj1.answer -eq 'leave' -and $mj1.source -eq 'test' -and
    @($mj1.seq).Count -eq 0 -and (ConvertTo-ChatqDate $mj1.at) -and $mj3.answer -eq 'continue' -and (@($mj3.seq) -join ',') -eq '12,13' -and
    -not @(Get-ChildItem -LiteralPath $script:ChatqAutoDir -File | Where-Object { $_.Name -like 'bad*' }).Count) "$($mk1 -join ',') / $($mk2 -join ',') / $($mj1 | ConvertTo-Json -Compress)"
$old = (Get-Date).ToUniversalTime().AddDays(-9)
foreach ($n in 'm9_old.json', 'm9_old.shown') {
    $p = Join-Path $script:ChatqAutoDir $n
    [System.IO.File]::WriteAllText($p, '{}', $utf8)
    [System.IO.File]::SetLastWriteTimeUtc($p, $old)
}
Add-ChatqAskShown -Keys @('m1_a', 'm4_d', 'bad/key')
Add-ChatqAskShown -Keys @('m4_d')
$ms1 = Read-ChatqAskState
$ms2 = Read-ChatqAskShown
$msKeys = { param($h) (@($h.Keys) | Sort-Object) -join ',' }
$dirWas = $script:ChatqAutoDir
$script:ChatqAutoDir = Join-Path $sb 'no-such-auto'
$msNone = Read-ChatqAskState
$msNone2 = Read-ChatqAskShown
$script:ChatqAutoDir = $dirWas
Check 'read back: the answered and the announced apart; markers over 8 days old deleted on the way; no folder is nothing, and made by no read' (
    (& $msKeys $ms1) -eq 'm1_a,m2_b,m3_c' -and (& $msKeys $ms2) -eq 'm1_a,m4_d' -and -not (Test-Path -LiteralPath (Join-Path $dirWas 'm9_old.json')) -and
    -not (Test-Path -LiteralPath (Join-Path $dirWas 'm9_old.shown')) -and $msNone.Count -eq 0 -and $msNone2.Count -eq 0 -and -not (Test-Path -LiteralPath (Join-Path $sb 'no-such-auto'))) "$(& $msKeys $ms1) / $(& $msKeys $ms2)"
Remove-Item -LiteralPath $script:ChatqAutoDir -Recurse -Force -EA SilentlyContinue

# --- chatq -AutoContinue ---------------------------------------------------------------
Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
$acOffSaid = @(chatq -AutoContinue off 6>&1 | ForEach-Object { "$_" })
$acOffCfg = (Get-ChatqConfig).autoContinue
$acAskSaid = @(chatq -AutoContinue ask 6>&1 | ForEach-Object { "$_" })
$acAskCfg = (Get-ChatqConfig).autoContinue
$acOffLine = "  auto-continue: off - chats the limit cuts off are only marked; chatq '<title>' -Continue queues one"
$acAskLine = '  auto-continue: ask - once the limit is over, the overlay says how many chats it cut off, and continues them if you say so'
Check 'chatq -AutoContinue off, then ask: kept and said; ask with no overlay running says nothing asks until one does' (
    $acOffCfg -eq 'off' -and ($acOffSaid -join '|') -eq $acOffLine -and $acAskCfg -eq 'ask' -and
    ($acAskSaid -join '|') -eq "$acAskLine|    nothing asks while no overlay runs - cyberdeck starts it") "$($acOffSaid -join '|') / $($acAskSaid -join '|')"
$ovLock = [System.IO.File]::Open($script:ChatOverlayLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
try { $acRunSaid = @(chatq -AutoContinue off 6>&1 | ForEach-Object { "$_" }); $acCmds = [System.IO.File]::ReadAllText($script:ChatOverlayCmdPath) } finally { $ovLock.Dispose() }
Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
Check 'with an overlay running it is told to reload' (($acRunSaid -join '|') -eq $acOffLine -and $acCmds -match ' reload\n') "$($acRunSaid -join '|') / $acCmds"
$acJobs = @(Get-ChatqJobs).Count
$acT = @(chatq 'Parser rewrite' -AutoContinue ask 6>&1 | ForEach-Object { "$_" })
$acP = @(chatq -AutoContinue ask -First 6>&1 | ForEach-Object { "$_" })
$acRef = '  -AutoContinue sets a switch and queues nothing - run it on its own'
$acRefT = '  -AutoContinue on|ask|off is the switch for every chat - for this one, always|never|default'
$acW = @(chatq -AutoContinue ask -WhatIf 6>&1 | ForEach-Object { "$_" })
Check 'refused with a title or another parameter - nothing saved, nothing queued; -WhatIf says what it would set and saves nothing' (
    ($acT -join '|') -eq $acRefT -and ($acP -join '|') -eq $acRef -and (Get-ChatqConfig).autoContinue -eq 'off' -and @(Get-ChatqJobs).Count -eq $acJobs -and
    ($acW -join '|') -eq "  -WhatIf: $($acAskLine.TrimStart())") "$($acT -join '|') / $($acP -join '|') / $($acW -join '|')"
$null = Set-ChatqAutoContinue -Value ask
$acCheat = @(Write-ChatqCheatSheet 6>&1 | ForEach-Object { "$_" })
Check 'the cheat sheet names it' (@($acCheat | Where-Object { $_ -like '*-AutoContinue ask|on|off*' }).Count -eq 1)

# --- the words ---------------------------------------------------------------------------
$fN = [datetime]::new(2026, 9, 27, 10, 0, 0, [DateTimeKind]::Local)
$fTom = $fN.Date.AddDays(1).AddHours(1.5)
$tomSays = $fTom.ToString('ddd HH:mm', $raInv)
Check 'Format-ChatOverlayResetAt: HH:mm today, with the day past midnight; nothing once passed, or with none' (
    (Format-ChatOverlayResetAt (& $raMs $fN.Date.AddHours(13)) $fN) -eq '13:00' -and (Format-ChatOverlayResetAt (& $raMs $fTom) $fN) -eq $tomSays -and
    (Format-ChatOverlayResetAt (& $raMs $fN.AddMinutes(-1)) $fN) -eq '' -and (Format-ChatOverlayResetAt (& $raMs $fN) $fN) -eq '' -and (Format-ChatOverlayResetAt $null $fN) -eq '') "$(Format-ChatOverlayResetAt (& $raMs $fTom) $fN)"
$fw = { param([string]$l, [int]$pct, $min, [bool]$lim = $false) [pscustomobject]@{ label = $l; percent = $pct; resetsAt = $(if ($null -ne $min) { & $raMs $fN.AddMinutes($min) } else { $null }); limited = $lim } }
$rw1 = Get-ChatOverlayResetWindow @((& $fw '5h' 42 90), (& $fw 'week' 50 4000)) $fN
$rw2 = Get-ChatOverlayResetWindow @((& $fw '5h' 100 60 $true), (& $fw 'week' 100 3000 $true)) $fN
$rw3 = Get-ChatOverlayResetWindow @((& $fw '5h' 10 $null), (& $fw 'week' 50 4000)) $fN
$rw4 = Get-ChatOverlayResetWindow @((& $fw '5h' 42 90), (& $fw 'Fable week' 100 3000 $true)) $fN
$rw5 = Get-ChatOverlayResetWindow @((& $fw '5h' 42 -5), (& $fw 'week' 100 -1 $true)) $fN
$rw6 = Get-ChatOverlayResetWindow @() $fN
Check 'the reset a usage line shows: the latest of the windows at their limit, else 5h''s while it is ahead, else none' (
    $rw1 -eq '5h' -and $rw2 -eq 'week' -and $null -eq $rw3 -and $rw4 -eq 'Fable week' -and $null -eq $rw5 -and $null -eq $rw6) "$rw1 $rw2 $rw3 $rw4 $rw5 $rw6"
$fco = { param($why, $r) Format-ChatOverlayCutOff ([pscustomobject]@{ Why = $why; ResetsAt = $r }) $fN }
Check 'a cut-off row still says when it resets, the day too past midnight; over, or a 529, as before' (
    (& $fco 'limit' $fN.Date.AddHours(13)) -eq 'cut off - resets 13:00' -and (& $fco 'limit' $fTom) -eq "cut off - resets $tomSays" -and
    (& $fco 'limit' $fN.AddMinutes(-5)) -eq 'cut off - limit over' -and (& $fco 'limit' $null) -eq 'cut off - limit over' -and (& $fco 'overloaded' $null) -eq '529 - waits for Claude') "$(& $fco 'limit' $fTom)"
# The delete chip's outcome said on the panel's line, not only in a tray
# balloon Focus Assist may hide. A chat not on disk: kept, and why.
$dsOk = Get-ChatOverlayDeleteSay $true 'Deleted "x".'
$dsNo = Get-ChatOverlayDeleteSay $false '"x" is working - delete it once it finishes.'
Check 'delete: the outcome said on the panel''s line - deleted quietly for 5 s, kept and why in warn''s tone for 20 s' (
    $dsOk.Tone -eq 'dim' -and $dsOk.Keep -eq 5 -and $dsNo.Tone -eq 'warn' -and $dsNo.Keep -eq 20 -and $dsNo.Text -like '*working*') "$($dsOk.Tone) $($dsNo.Tone)"

# --- continuing them -----------------------------------------------------------------------
$raC1 = 'a5a50001-0000-4000-8000-000000000001'
$raC2 = 'a5a50002-0000-4000-8000-000000000002'
$raC3 = 'a5a50003-0000-4000-8000-000000000003'
$raGh = 'a5a5dead-0000-4000-8000-00000000dead'
$rs30 = [DateTimeOffset]::UtcNow.AddMinutes(-30).ToUnixTimeSeconds()
$raPaths.Add((New-FakeChat $projA $raC1 'Reset ask one' 1 @('first') -CutOff -ResetsAt $rs30 -LimitUuid 'c5c50001-0000-4000-8000-000000000001'))
$raPaths.Add((New-FakeChat $projA $raC2 'Reset ask two' 1.2 @('second') -CutOff -ResetsAt $rs30 -LimitUuid 'c5c50002-0000-4000-8000-000000000002'))
$raPaths.Add((New-FakeChat $projA $raC3 'Reset ask three' 1.3 @('third') -CutOff -ResetsAt $rs30 -LimitUuid 'c5c50003-0000-4000-8000-000000000003'))
$raScan = @(Get-ChatqCutOffChats @() -Hours 168)
$rc1 = @($raScan | Where-Object { $_.Id -eq $raC1 })[0]
$rc2 = @($raScan | Where-Object { $_.Id -eq $raC2 })[0]
$rc3 = @($raScan | Where-Object { $_.Id -eq $raC3 })[0]
$rGh = [pscustomobject]@{ Id = $raGh; Title = 'Ghost chat'; Why = 'limit'; ResetsAt = $rc1.ResetsAt; At = (Get-Date).AddHours(-1.5); Path = $null; Cwd = $projA; LimitUuid = 'c5c5dead-0000-4000-8000-00000000dead' }
$script:RaSpawns = 0
# older than the continues: a prompt waiting in turn for another chat, and
# one put first
$raRow3 = Get-ChatqRowById $raC3 'claude' $rc3.Path $rc3.Cwd
$raWait = (New-ChatqJob -Row $raRow3 -Prompt 'waiting in turn').Job
$raFirst = (New-ChatqJob -Row $raRow3 -Prompt 'put first' -First).Job
$ic1 = Invoke-ChatqContinueChats -Items @($rc1, $rc2, $rGh)
$raIds = @($raWait.id, $raFirst.id) + @($ic1.Queued | ForEach-Object { $_.id })
$raOrder = @(Get-ChatqJobs | Where-Object { $_.id -in $raIds } | ForEach-Object { [int]$_.seq }) -join ','
$raWant = "$($raFirst.seq),$(@($ic1.Queued | ForEach-Object { $_.seq }) -join ','),$($raWait.seq)"
Check 'continues go ahead of a prompt waiting for another chat, in the order Continue all named them; a job put first stays ahead of them' ($raWait -and $raFirst -and $raOrder -eq $raWant) "$raOrder, want $raWant"
foreach ($j in @($raWait, $raFirst)) { if ($j) { $null = Remove-ChatqJob (Find-ChatqJob $j.id) 'test' } }
$ic2 = Invoke-ChatqContinueChats -Items @($rc1, $rc2)
Check 'Invoke-ChatqContinueChats: a continue job a chat, one not found named in Fails; again, the chats that have one in Had and none queued - and the watcher left to the caller' (
    @($ic1.Queued).Count -eq 2 -and (@($ic1.Queued | ForEach-Object { $_.kind }) -join ',') -eq 'continue,continue' -and (@($ic1.Queued | ForEach-Object { $_.sessionId }) -join ',') -eq "$raC1,$raC2" -and
    (@($ic1.Fails) -join '|') -eq 'Ghost chat: not found' -and -not @($ic1.Had).Count -and -not @($ic2.Queued).Count -and (@($ic2.Had) -join ',') -eq "$raC1,$raC2" -and
    -not @($ic2.Fails).Count -and $script:RaSpawns -eq 0) "$(@($ic1.Queued).Count) $(@($ic1.Fails) -join '|') / $(@($ic2.Had) -join ',') / $($script:RaSpawns)"
foreach ($j in @($ic1.Queued)) { $null = Remove-ChatqJob (Find-ChatqJob $j.id) 'test' }
$raMarks = @(Get-ChildItem -LiteralPath $script:ChatqAutoDir -Filter '*.json' -EA SilentlyContinue | ForEach-Object { Read-ChatqJson $_.FullName })
Check 'a waiting continue removed marks its cut-off answered, whoever queued it: auto-continue does not queue it again' (
    $raMarks.Count -eq 2 -and (@($raMarks | ForEach-Object { $_.sessionId } | Sort-Object) -join ',') -eq (@($raC1, $raC2 | Sort-Object) -join ',') -and
    -not @($raMarks | Where-Object { $_.answer -ne 'continue' -or $_.source -ne 'test' }).Count) "$($raMarks | ConvertTo-Json -Compress)"
# gone again: the ask below starts with nothing answered
Remove-Item -LiteralPath $script:ChatqAutoDir -Recurse -Force -EA SilentlyContinue
# the answer, UI-free, as the chip, the tray, the console and the macOS menu give it
$ctxC = New-ChatOverlayContext
$ctxC.Ask = Get-ChatqResetAsk -CutOff @($rc1, $rc2, $rGh) -Held @{} -Asked @{} -Jobs @()
$askK = @($ctxC.Ask.Keys)
$stale = Complete-ChatqResetAsk $ctxC 'continue' @('a5a5ffff-0000-4000-8000-00000000ffff_zz')
$staleOk = $stale.Stale -and $ctxC.Ask -and -not @(Get-ChatqJobs | Where-Object { $_.sessionId -in $raC1, $raC2 }).Count -and $script:RaSpawns -eq 0 -and
    -not (Test-Path -LiteralPath $script:ChatqAutoDir)
$ctxC.CutAt = Get-Date
$ctxC.JobsSig = 'x'
$cr = Complete-ChatqResetAsk $ctxC 'continue' $askK
$crState = Read-ChatqAskState
$crM1 = Read-ChatqJson (Join-Path $script:ChatqAutoDir "$($askK[0]).json")
$crJobs = @(Get-ChatqJobs | Where-Object { $_.kind -eq 'continue' -and $_.state -eq 'queued' -and $_.sessionId -in $raC1, $raC2 })
$crSeq1 = @($cr.Queued | Where-Object { $_.sessionId -eq $raC1 })[0].seq
$crSeq2 = @($cr.Queued | Where-Object { $_.sessionId -eq $raC2 })[0].seq
Check 'Complete-ChatqResetAsk: keys no longer in the ask do nothing at all' $staleOk "$($stale.Stale) $($script:RaSpawns)"
Check 'continue: a continue for each, the watcher asked once; marked continued with its job - one that failed is not, and is asked about again' (
    @($cr.Queued).Count -eq 2 -and $crJobs.Count -eq 2 -and $cr.Request -and $script:RaSpawns -eq 1 -and -not $cr.Stale -and $null -eq $ctxC.Ask -and
    $crState[$askK[0]] -and $crState[$askK[1]] -and -not $crState[$askK[2]] -and $ctxC.AskState[$askK[0]] -and $ctxC.AskState[$askK[1]] -and -not $ctxC.AskState[$askK[2]] -and
    $crM1.answer -eq 'continue' -and $crM1.source -eq 'overlay' -and (@($crM1.seq) -join ',') -eq "$crSeq1" -and $ctxC.CutAt -eq [datetime]::MinValue -and $null -eq $ctxC.JobsSig) "$(@($cr.Queued).Count) $($crJobs.Count) $($script:RaSpawns) $(& $msKeys $crState)"
$crLog = @(& $raLog | Where-Object { $_ -like '*ask: continued*' })
Check 'and says so in the console''s words, the failure too - in AskSaid for the host, and in overlay.log' (
    $cr.Text -eq 'queued 2 continues ahead of the prompts waiting - one at a time, each when its limit is over; Ghost chat: not found' -and $ctxC.AskSaid -eq $cr.Text -and
    $crLog.Count -ge 1 -and $crLog[-1].EndsWith("ask: continued 2 - #$crSeq1 #$crSeq2; failed: Ghost chat: not found")) "$($cr.Text) / $($crLog -join ' | ')"
$cr2 = Complete-ChatqResetAsk $ctxC 'continue' $askK
Check 'a second answer finds nothing to answer' ($cr2.Stale -and @(Get-ChatqJobs | Where-Object { $_.sessionId -in $raC1, $raC2 }).Count -eq 2 -and $script:RaSpawns -eq 1)
$ctxC.Ask = Get-ChatqResetAsk -CutOff @($rc1) -Held @{} -Asked @{} -Jobs @()
$crHad = Complete-ChatqResetAsk $ctxC 'continue' @($ctxC.Ask.Keys)
Check 'one that has a continue already is counted as had, and queued no second' (
    $crHad.Text -eq 'queued 0 continues; 1 had one already' -and -not @($crHad.Queued).Count -and -not $crHad.Request -and
    @(Get-ChatqJobs | Where-Object { $_.sessionId -eq $raC1 }).Count -eq 1) "$($crHad.Text)"
$ctxC.Ask = Get-ChatqResetAsk -CutOff @($rc3) -Held @{} -Asked @{} -Jobs @()
$k3 = @($ctxC.Ask.Keys)[0]
$crL = Complete-ChatqResetAsk $ctxC 'leave' @($ctxC.Ask.Keys) -Source console
$crM3 = Read-ChatqJson (Join-Path $script:ChatqAutoDir "$k3.json")
Check 'leave: marked left, nothing queued, nothing said; overlay.log has it' (
    $crM3.answer -eq 'leave' -and $crM3.source -eq 'console' -and -not @(Get-ChatqJobs | Where-Object { $_.sessionId -eq $raC3 }).Count -and $null -eq $crL.Text -and
    $null -eq $ctxC.AskSaid -and $ctxC.AskState[$k3] -and @(& $raLog | Where-Object { $_.EndsWith('ask: left 1 as they are') }).Count -ge 1) "$($crM3 | ConvertTo-Json -Compress)"
foreach ($j in @(Get-ChatqJobs | Where-Object { $_.sessionId -in $raC1, $raC2, $raC3 })) { $null = Remove-ChatqJob $j 'test' }
Remove-Item -LiteralPath $script:ChatqAutoDir -Recurse -Force -EA SilentlyContinue

# --- the collector -----------------------------------------------------------------------
# every cut-off already in the sandbox answered, so only the ones made here count
$raPre = @(Get-ChatqCutOffChats @() -Hours 168)
$null = Save-ChatqAskAnswer -Keys @($raPre | ForEach-Object { Get-ChatqCutKey $_ } | Where-Object { $_ }) -Answer leave -Source test
$null = New-Item -ItemType Directory -Path $sessDir -Force
Remove-Item -Path (Join-Path $sessDir '*') -Force -EA SilentlyContinue
$raK1 = 'a5a50011-0000-4000-8000-000000000011'
$raK2 = 'a5a50012-0000-4000-8000-000000000012'
$raKT = 'a5a50013-0000-4000-8000-000000000013'
$raKV = 'a5a50014-0000-4000-8000-000000000014'
$raKN = 'a5a50015-0000-4000-8000-000000000015'
$raKW = 'a5a50016-0000-4000-8000-000000000016'
$raKO = 'a5a50017-0000-4000-8000-000000000017'
$raK5 = 'a5a50018-0000-4000-8000-000000000018'
$raK6 = 'a5a50019-0000-4000-8000-000000000019'
$raUu = { param($id) 'c5c5' + $id.Substring(4) }
$rs20 = [DateTimeOffset]::UtcNow.AddMinutes(-20).ToUnixTimeSeconds()
$raHm = & $raAt ([DateTimeOffset]::FromUnixTimeSeconds($rs20).LocalDateTime)
$rk = { param($Id, $Title, $HoursAgo, $ResetsAt) $raPaths.Add((New-FakeChat $projA $Id $Title $HoursAgo @('work on it') -CutOff -ResetsAt $ResetsAt -LimitUuid (& $raUu $Id))) }
& $rk $raK1 'Ask one' 0.5 $rs20
& $rk $raK2 'Not yet' 0.4 ([DateTimeOffset]::UtcNow.AddMinutes(-1).ToUnixTimeSeconds())
& $rk $raKT 'In a terminal' 0.6 $rs20
& $rk $raKV 'In VS Code' 0.7 $rs20
& $rk $raKN 'No entrypoint' 0.8 $rs20
& $rk $raKW 'Overnight' 14 ([DateTimeOffset]::UtcNow.AddHours(-11).ToUnixTimeSeconds())
& $rk $raKO 'Long over' 14.5 ([DateTimeOffset]::UtcNow.AddHours(-13).ToUnixTimeSeconds())
Set-OvSession 901 $raKT 'idle' 5 $null 'x' 'interactive' 'cli'
Set-OvSession 902 $raKV 'idle' 5 $null 'x' 'interactive' 'claude-vscode'
Set-OvSession 903 $raKN 'idle' 5 $null 'x' 'interactive' ''
$raUse5h = (Get-Date).AddMinutes(90)
$script:RaUsage = @([pscustomobject]@{ Label = '5h'; Percent = 42; ResetsAt = $raUse5h; Severity = 'normal' }, [pscustomobject]@{ Label = 'week'; Percent = 50; ResetsAt = (Get-Date).AddDays(3); Severity = 'normal' })
$script:ChatOverlayUsageSeam = { @{ Ok = $true; Status = 200; Windows = @($script:RaUsage) } }
$kOf = { param($id) "${id}_$(& $raUu $id)" }
$raWant = @($raK1, $raKV, $raKN, $raKW | ForEach-Object { & $kOf $_ })
$shownOf = { @(Get-ChildItem -LiteralPath $script:ChatqAutoDir -Filter '*.shown' -File -EA SilentlyContinue | ForEach-Object { $_.BaseName } | Sort-Object) }
Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
function New-RaAskContext { $c = New-ChatOverlayContext; $c.WantAsk = $true; $c }
$cxA = New-RaAskContext
$snA = Invoke-ChatOverlayCycle $cxA
$haA = $snA.header.ask
Check 'the collector asks once the reset is 5 minutes behind: the chats it cut off, newest first - not one reset a minute ago, nor one reset 13 hours ago' (
    $cxA.Ask -and (@($cxA.Ask.Keys) -join ',') -eq ($raWant -join ',') -and $cxA.Ask.Count -eq 4) "$(@($cxA.Ask.Keys) -join ',')"
Check 'a chat open in a terminal is left to its own claude and named; one open in a VS Code panel, or with no entrypoint, is asked about' (
    @($cxA.Ask.Left).Count -eq 1 -and $cxA.Ask.Left[0].Title -eq 'In a terminal' -and (@($haA.left) -join '|') -eq 'In a terminal - open in a terminal; its own claude continues it') "$(@($haA.left) -join '|')"
$noteA = @($snA.header.notes | Where-Object { $_.PSObject.Properties['kind'] -and $_.kind -eq 'ask' })
Check 'the snapshot carries it - count, the reset in ms, keys, titles - and a note saying so' (
    $haA.count -eq 4 -and [int64]$haA.resetsAt -eq $rs20 * 1000 -and (@($haA.keys) -join ',') -eq ($raWant -join ',') -and
    (@($haA.titles) -join '|') -eq 'Ask one|In VS Code|No entrypoint|Overnight' -and $noteA.Count -eq 1 -and $noteA[0].text -eq "limit over at $raHm - 4 chats it cut off can continue" -and
    $noteA[0].tone -eq 'warn' -and -not @($snA.header.notes | Where-Object { $_.PSObject.Properties['kind'] -and $_.kind -ne 'ask' }).Count) "$($haA | ConvertTo-Json -Compress) / $($noteA.text)"
$logA = @(& $raLog | Where-Object { $_ -like '*ask: 4 cut-off chats can continue*' })
Check 'announced to the host that shows it: AskNews, each marked shown, and overlay.log' (
    $cxA.AskNews -and (@($cxA.AskNews.Keys) -join ',') -eq ($raWant -join ',') -and ((& $shownOf) -join ',') -eq (($raWant | Sort-Object) -join ',') -and
    $logA.Count -eq 1 -and $logA[0].EndsWith("ask: 4 cut-off chats can continue after the $raHm reset - a5a50011 a5a50014 a5a50015 a5a50016")) "$((& $shownOf) -join ',') / $($logA -join ' | ')"
Check 'a magenta row stays while its reset is under 12 hours behind, the cut-off itself older than that; one over 12 hours ago has none' (
    @($cxA.CutOff | Where-Object { $_.Id -eq $raKW }).Count -eq 1 -and -not @($cxA.CutOff | Where-Object { $_.Id -eq $raKO }).Count -and
    @($snA.rows | Where-Object { $_.key -eq "c:$raKW" }).Count -eq 1 -and -not @($snA.rows | Where-Object { $_.key -eq "c:$raKO" }).Count) "$(@($cxA.CutOff | ForEach-Object { $_.Title }) -join ',')"
Check 'the snapshot saved, the keys it named are kept - what the macOS menu''s answer is about' ((@($cxA.AskSavedKeys) -join ',') -eq ($raWant -join ','))
# the one reset a minute ago is answered, so the minutes the checks below
# take never bring it in
$null = Save-ChatqAskAnswer -Keys @(& $kOf $raK2) -Answer leave -Source test
$cxA.AskNews = $null
$null = Invoke-ChatOverlayCycle $cxA
$cxB = New-RaAskContext
$null = Invoke-ChatOverlayCycle $cxB
Check 'announced once: not again on the next pass, nor by an overlay started again - the .shown markers' (
    $null -eq $cxA.AskNews -and $cxB.Ask.Count -eq 4 -and $null -eq $cxB.AskNews -and @(& $raLog | Where-Object { $_ -like '*ask: 4 cut-off chats can continue*' }).Count -eq 1)
$shownN = (& $shownOf).Count
$prOut = (@(Write-ChatOverlayPrint 6>&1 | ForEach-Object { "$_" }) -join '')
Check 'cyberdeck -Print shows the ask''s note, and when 5h resets after its percent - and announces nothing' (
    $prOut -like "*limit over at $raHm - 4 chats it cut off can continue*" -and $prOut -like "*5h 42% resets $(& $raAt $raUse5h)*" -and (& $shownOf).Count -eq $shownN) $prOut
Get-ChildItem -LiteralPath $script:ChatqAutoDir -Filter '*.shown' -File | Remove-Item -Force
$cxP = New-RaAskContext
$snP = Invoke-ChatOverlayCycle $cxP -Peek
$cxN = New-ChatOverlayContext
Send-ChatOverlayCommand 'ask-go'
$null = Invoke-ChatOverlayCycle $cxN
Check 'a -Peek pass, or a context that does not show it (cyberdeck -Print''s), finds the ask but never announces it, marks it shown, or acts on an answer' (
    $cxP.Ask.Count -eq 4 -and $snP.header.ask.count -eq 4 -and $null -eq $cxP.AskNews -and $cxN.Ask.Count -eq 4 -and $null -eq $cxN.AskNews -and (& $shownOf).Count -eq 0 -and
    -not @(Get-ChatqJobs | Where-Object { $_.sessionId -in $raK1, $raKV, $raKN, $raKW }).Count -and -not @($cxN.Commands | Where-Object { $_.verb -like 'ask-*' }).Count) "$($cxP.AskNews) $($cxN.AskNews) $((& $shownOf).Count)"
$cxR = New-RaAskContext
$null = Invoke-ChatOverlayCycle $cxR
Check 'with its markers gone, the next overlay announces it again' ($cxR.AskNews -and @($cxR.AskNews.Keys).Count -eq 4)
$null = Set-ChatqAutoContinue -Value off
$cxO = New-RaAskContext
$snO = Invoke-ChatOverlayCycle $cxO -Peek
$null = Set-ChatqAutoContinue -Value ask
Check 'autoContinue off: no ask, no note - the magenta rows stay' (
    $null -eq $cxO.Ask -and $null -eq $snO.header.ask -and -not @($snO.header.notes | Where-Object { $_.PSObject.Properties['kind'] }).Count -and
    @($cxO.CutOff | Where-Object { $_.Id -eq $raK1 }).Count -eq 1) "$($cxO.Ask) $(@($cxO.CutOff).Count)"
$cxF = New-RaAskContext
$cxF.Config.cutOff = $false
$snF = Invoke-ChatOverlayCycle $cxF -Peek
Check 'the magenta rows off (cutOff false): still asked, no row drawn for it' (
    $cxF.Ask.Count -eq 4 -and -not @($cxF.CutOff).Count -and -not @($snF.rows | Where-Object { $_.status -eq 'cutoff' }).Count) "$($cxF.Ask.Count) $(@($cxF.CutOff).Count)"
$script:RaUsage = @([pscustomobject]@{ Label = '5h'; Percent = 100; ResetsAt = (Get-Date).AddMinutes(60); Severity = 'critical' })
$cxL = New-RaAskContext
$snL = Invoke-ChatOverlayCycle $cxL -Peek
$script:RaUsage = @([pscustomobject]@{ Label = '5h'; Percent = 42; ResetsAt = $raUse5h; Severity = 'normal' }, [pscustomobject]@{ Label = 'week'; Percent = 50; ResetsAt = (Get-Date).AddDays(3); Severity = 'normal' })
Check 'at the limit again, its reset ahead: nothing asked until then' ($null -eq $cxL.Ask -and $null -eq $snL.header.ask) "$($cxL.Ask)"
# the macOS menu's answers, as verbs in overlay-cmd
Remove-Item -LiteralPath $script:ChatOverlayCmdPath -Force -EA SilentlyContinue
$cxV = New-RaAskContext
$null = Invoke-ChatOverlayCycle $cxV
$savedV = @($cxV.AskSavedKeys)
Send-ChatOverlayCommand 'ask-leave'
$null = Invoke-ChatOverlayCycle $cxV
$stV = Read-ChatqAskState
$mV = Read-ChatqJson (Join-Path $script:ChatqAutoDir "$($raWant[0]).json")
Check 'the macOS menu''s Leave them (ask-leave): the chats the saved snapshot named, marked left from mac; no command passed on; nothing asked after' (
    ($savedV -join ',') -eq ($raWant -join ',') -and -not @($raWant | Where-Object { -not $stV[$_] }).Count -and $mV.answer -eq 'leave' -and $mV.source -eq 'mac' -and
    $null -eq $cxV.Ask -and -not @($cxV.Commands | Where-Object { $_.verb -like 'ask-*' }).Count -and -not @(Get-ChatqJobs | Where-Object { $_.sessionId -in $raK1, $raKV, $raKN, $raKW }).Count) "$($savedV -join ',') $($mV | ConvertTo-Json -Compress)"
& $rk $raK5 'Ask five' 0.3 $rs20
$cxV.CutAt = [datetime]::MinValue
$null = Invoke-ChatOverlayCycle $cxV
$k5 = & $kOf $raK5
$savedV5 = @($cxV.AskSavedKeys)
$script:RaSpawns = 0
Send-ChatOverlayCommand 'ask-go'
$null = Invoke-ChatOverlayCycle $cxV
$m5 = Read-ChatqJson (Join-Path $script:ChatqAutoDir "$k5.json")
$j5 = @(Get-ChatqJobs | Where-Object { $_.sessionId -eq $raK5 -and $_.kind -eq 'continue' -and $_.state -eq 'queued' })
Check 'the macOS menu''s Continue (ask-go): a continue queued for the chat it showed, the watcher asked, marked continued from mac' (
    ($savedV5 -join ',') -eq $k5 -and $j5.Count -eq 1 -and $m5.answer -eq 'continue' -and $m5.source -eq 'mac' -and (@($m5.seq) -join ',') -eq "$($j5[0].seq)" -and
    $script:RaSpawns -eq 1 -and $null -eq $cxV.Ask) "$($savedV5 -join ',') $($j5.Count) $($m5 | ConvertTo-Json -Compress)"
# config overlay.askAutoSeconds: the ask continued by itself at its deadline
$atOf = { param($v) (Get-ChatOverlayConfig ([pscustomobject]@{ overlay = [pscustomobject]@{ askAutoSeconds = $v } })).askAutoSeconds }
$atNow = Get-Date
$atCx = @{ Ask = [pscustomobject]@{ Keys = @('a_1'); Restart = 1 }; Config = [pscustomobject]@{ askAutoSeconds = 30 }; AskDue = $null }
$atR = Update-ChatOverlayAskTimer $atCx $atNow
$atCx.Ask.Restart = 0
$atL = Update-ChatOverlayAskTimer $atCx $atNow
$atL2 = Update-ChatOverlayAskTimer $atCx $atNow.AddSeconds(10)
$atCx.Ask.Keys = @('a_1', 'a_2')
$atJ = Update-ChatOverlayAskTimer $atCx $atNow.AddSeconds(10)
$atCx.Config.askAutoSeconds = 0
$at0 = Update-ChatOverlayAskTimer $atCx $atNow
Check 'askAutoSeconds: 0 unless set, 0-3600; the deadline from when the ask was first had as it is, a chat joining starting it again; none for an ask with a restart''s chat in it, or at 0' (
    (Get-ChatOverlayConfig ([pscustomobject]@{})).askAutoSeconds -eq 0 -and (& $atOf 99999) -eq 3600 -and (& $atOf -5) -eq 0 -and (& $atOf 45) -eq 45 -and
    $null -eq $atR -and $atL -eq $atNow.AddSeconds(30) -and $atL2 -eq $atL -and $atJ -eq $atNow.AddSeconds(40) -and $null -eq $at0 -and $null -eq $atCx.AskDue) "$atR / $atL / $atL2 / $atJ / $at0"
$raK7 = 'a5a50021-0000-4000-8000-000000000021'
$raK8 = 'a5a50022-0000-4000-8000-000000000022'
& $rk $raK7 'Ask seven' 0.15 $rs20
$k7 = & $kOf $raK7
$k8 = & $kOf $raK8
$cxT = New-RaAskContext
$cxT.Config.askAutoSeconds = 30
$tT0 = & $raMs (Get-Date)
$snT1 = Invoke-ChatOverlayCycle $cxT
$dT1 = Get-ChatField $snT1.header.ask 'deadline'
$jT1 = @(Get-ChatqJobs | Where-Object { $_.sessionId -eq $raK7 }).Count
# a chat joining starts the wait again: its deadline from this pass on
$cxT.AskDue.At = (Get-Date).AddSeconds(-1)
& $rk $raK8 'Ask eight' 0.12 $rs20
$cxT.CutAt = [datetime]::MinValue
$tT2 = & $raMs (Get-Date)
$snT2 = Invoke-ChatOverlayCycle $cxT
$dT2 = Get-ChatField $snT2.header.ask 'deadline'
Check 'the snapshot''s ask carries the deadline in epoch ms - 30 s on from when this host first had it - and nothing is continued before it; a chat joining starts it again' (
    $null -ne $dT1 -and [int64]$dT1 -ge $tT0 + 30000 -and [int64]$dT1 -le $tT0 + 32000 -and $jT1 -eq 0 -and
    (@($snT2.header.ask.keys) -join ',') -eq "$k8,$k7" -and [int64]$dT2 -ge $tT2 + 30000 -and @($snT2.header.ask.PSObject.Properties.Name) -contains 'deadline') "$tT0 $dT1 $jT1 / $tT2 $dT2"
$cxT.AskDue.At = (Get-Date).AddSeconds(-1)
$snTP = Invoke-ChatOverlayCycle $cxT -Peek
$jTP = @(Get-ChatqJobs | Where-Object { $_.sessionId -in $raK7, $raK8 }).Count
$cxU = New-RaAskContext
$snU = Invoke-ChatOverlayCycle $cxU -Peek
Check 'a -Peek pass carries the deadline and continues nothing; with askAutoSeconds 0 the ask has none' (
    $null -ne (Get-ChatField $snTP.header.ask 'deadline') -and $jTP -eq 0 -and $snU.header.ask.count -eq 2 -and $null -eq $snU.header.ask.PSObject.Properties['deadline']) "$jTP $($snU.header.ask | ConvertTo-Json -Compress)"
$script:RaSpawns = 0
$snT3 = Invoke-ChatOverlayCycle $cxT
$jT3 = @(Get-ChatqJobs | Where-Object { $_.sessionId -in $raK7, $raK8 -and $_.kind -eq 'continue' -and $_.state -eq 'queued' })
$m7 = Read-ChatqJson (Join-Path $script:ChatqAutoDir "$k7.json")
$logT = @(& $raLog | Where-Object { $_ -like '*ask: no answer in 30 s - continuing them (overlay.askAutoSeconds)*' })
Check 'at the deadline: a continue queued for each, the watcher asked once, marked continued from timer, said in overlay.log - and the ask gone, its answer left for the host to follow' (
    $jT3.Count -eq 2 -and $m7.answer -eq 'continue' -and $m7.source -eq 'timer' -and $script:RaSpawns -eq 1 -and $logT.Count -eq 1 -and
    $null -eq $cxT.Ask -and $null -eq $snT3.header.ask -and $cxT.AskAnswer -and -not $cxT.AskAnswer.Stale -and $null -eq $cxT.AskDue) "$($jT3.Count) $($m7 | ConvertTo-Json -Compress) $($script:RaSpawns) $($logT.Count)"
# the phone: one alert for the ask, once you are away
$script:RaSent = [System.Collections.Generic.List[object]]::new()
$script:ChatqLiveSendSeam = { param($a) $script:RaSent.Add($a) }
$cfgP = Get-ChatqConfig
foreach ($n in 'join', 'ntfy', 'phoneEvents') { $cfgP.PSObject.Properties.Remove($n) }
Save-ChatqJson $script:ChatqConfigPath $cfgP
$fakeAsk = [pscustomobject]@{ ResetsAt = (Get-Date).AddMinutes(-20); Count = 2; Items = @(); Keys = @('k_1', 'k_2'); Left = @() }
$pOff = Send-ChatqResetAskAlert (New-ChatOverlayContext) $fakeAsk @('k_1')
Set-ChatqProp $cfgP 'ntfy' 'chatq-reset-ask-test'
Save-ChatqJson $script:ChatqConfigPath $cfgP
$script:ChatqIdleSeam = 0
$pWait = Send-ChatqResetAskAlert (New-ChatOverlayContext) $fakeAsk @('k_1')
$script:ChatqIdleSeam = 99999
$pSent = Send-ChatqResetAskAlert (New-ChatOverlayContext) $fakeAsk @('k_1')
Set-ChatqProp $cfgP 'phoneEvents' @('done')
Save-ChatqJson $script:ChatqConfigPath $cfgP
$pEv = Send-ChatqResetAskAlert (New-ChatOverlayContext) $fakeAsk @('k_1')
$cfgP.PSObject.Properties.Remove('phoneEvents')
Save-ChatqJson $script:ChatqConfigPath $cfgP
Check 'Send-ChatqResetAskAlert: off with no phone, or limited not let through; wait at the PC; sent once you are away' (
    $pOff -eq 'off' -and $pWait -eq 'wait' -and $pSent -eq 'sent' -and $pEv -eq 'off' -and $script:RaSent.Count -eq 1) "$pOff $pWait $pSent $pEv $($script:RaSent.Count)"
$script:RaSent.Clear()
& $rk $raK6 'Ask six' 0.2 $rs20
$cxPh = New-RaAskContext
$cxPh.WantPhone = $true
$script:ChatqIdleSeam = 0
$null = Invoke-ChatOverlayCycle $cxPh
$lim1 = @($script:RaSent | Where-Object { $_.event -eq 'limited' })
$kept = @($cxPh.AskPhone.Keys)
$script:ChatqIdleSeam = 99999
$null = Invoke-ChatOverlayCycle $cxPh
$lim2 = @($script:RaSent | Where-Object { $_.event -eq 'limited' })
$null = Invoke-ChatOverlayCycle $cxPh
$lim3 = @($script:RaSent | Where-Object { $_.event -eq 'limited' })
$k6 = & $kOf $raK6
Check 'the phone: the ask''s alert waits while you are at the PC, goes once you are away - event limited, priority 0, about no one chat - and only once' (
    $lim1.Count -eq 0 -and ($kept -join ',') -eq $k6 -and $lim2.Count -eq 1 -and $lim3.Count -eq 1 -and
    $lim2[0].text -eq "limit over at $raHm $raDot 1 chat it cut off can continue - answer on the PC" -and $lim2[0].priority -eq 0 -and -not $lim2[0].sessionId -and
    $cxPh.AskPhone.Count -eq 0 -and @(& $raLog | Where-Object { $_.EndsWith('phone: reset alert for 1 chat handed to the outbox') }).Count -eq 1) "$($lim1.Count) $($kept -join ',') $($lim2.Count) $($lim3.Count) $($lim2[0].text) / $(@(& $raLog)[-1])"
$script:ChatqLiveSendSeam = $raWas.Send
$script:ChatqIdleSeam = $raWas.Idle
if ($null -ne $raCfgWas) { [System.IO.File]::WriteAllText($script:ChatqConfigPath, $raCfgWas, $utf8) }
$null = Set-ChatqAutoContinue -Value ask
# the macOS menu's answer names the cut-offs its items showed: its title is
# set on a timer that stops while the menu is open, so a snapshot saved
# meanwhile can name one it never showed - that one is not answered
$raNo = 'a5a5ffff-0000-4000-8000-00000000ffff_zz'
Send-ChatOverlayCommand "ask-leave $raNo"
$null = Invoke-ChatOverlayCycle $cxPh
$k6Kept = -not (Read-ChatqAskState)[$k6] -and $cxPh.Ask -and (@($cxPh.Ask.Keys) -contains $k6)
Send-ChatOverlayCommand "ask-leave $k6,$raNo"
$null = Invoke-ChatOverlayCycle $cxPh
$m6 = Read-ChatqJson (Join-Path $script:ChatqAutoDir "$k6.json")
Check 'the macOS menu names what it showed (ask-leave k1,k2): a cut-off it did not show answers nothing; its own are answered, from mac, no command passed on' (
    $k6Kept -and $m6.answer -eq 'leave' -and $m6.source -eq 'mac' -and -not (Test-Path -LiteralPath (Join-Path $script:ChatqAutoDir "$raNo.json")) -and
    -not @($cxPh.Commands | Where-Object { $_.verb -like 'ask-*' }).Count) "$k6Kept $($m6 | ConvertTo-Json -Compress)"

# --- the macOS host's notifications, through the seam in osascript's place ----------
$script:RaNotes = [System.Collections.Generic.List[object]]::new()
$script:ChatOverlayMacNotifySeam = { param($n) $script:RaNotes.Add($n) }
$macAt = (Get-Date).AddMinutes(-20)
$macItems = @('Say "hi" \ there', 'Beta chat', 'Gamma chat', 'Delta chat') | ForEach-Object { [pscustomobject]@{ Id = 'x'; Title = $_ } }
$macCtx = [pscustomobject]@{ AskNews = [pscustomobject]@{ Ask = [pscustomobject]@{ Count = 4; ResetsAt = $macAt; Items = @($macItems); Keys = @() }; Keys = @() }
    AskSaid = 'queued 4 continues ahead of the prompts waiting - one at a time, each when its limit is over' }
Update-ChatOverlayMacAsk $macCtx
Update-ChatOverlayMacAsk $macCtx
$script:ChatOverlayMacNotifySeam = $null
$macText = "limit over at $(& $raAt $macAt) - 4 chats it cut off can continue: Say `"hi`" \ there, Beta chat, Gamma chat and 1 more. Continue or leave them from the CQ menu."
Check 'macOS: a new ask said once as a notification - three titles and the rest counted, pointing at the CQ menu, escaped for AppleScript - then what an answer did' (
    $script:RaNotes.Count -eq 2 -and $script:RaNotes[0].Text -eq $macText -and $script:RaNotes[0].Title -eq 'Mk.5' -and
    $script:RaNotes[0].Script -eq ('display notification "' + ($macText -replace '\\', '\\' -replace '"', '\"') + '" with title "Mk.5"') -and
    $script:RaNotes[1].Text -eq 'queued 4 continues ahead of the prompts waiting - one at a time, each when its limit is over' -and $null -eq $macCtx.AskNews -and $null -eq $macCtx.AskSaid) "$(@($script:RaNotes | ForEach-Object { $_.Script }) -join ' // ')"

# --- put it all back ------------------------------------------------------------------
foreach ($j in @(Get-ChatqJobs | Where-Object { [string]$_.id -notin $raJobsBefore })) { $null = Remove-ChatqJob $j 'test' }
foreach ($p in $raPaths) { Remove-Item -LiteralPath $p -Force -EA SilentlyContinue }
Remove-Item -LiteralPath $script:ChatqAutoDir -Recurse -Force -EA SilentlyContinue
Remove-Item -LiteralPath $sessDir -Recurse -Force -EA SilentlyContinue
Remove-Item -Path (Join-Path $script:ChatqOutboxDir '*') -Force -EA SilentlyContinue
foreach ($p in $script:ChatOverlayCmdPath, $script:ChatOverlayPath, $script:ChatqWakePath) { Remove-Item -LiteralPath $p -Force -EA SilentlyContinue }
Restore-TestFile $script:ChatqConfigPath $raCfgWas
$script:ChatOverlayUsageSeam = $raWas.Usage
$script:ChatqAliveSeam = $raWas.Alive
$script:ChatqSpawn = $raWas.Spawn
$script:ChatqLiveSendSeam = $raWas.Send
$script:ChatqIdleSeam = $raWas.Idle
