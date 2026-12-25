# tests/sections/reload-ask.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

Section 'a reload asked for, on the overlay too'
# the files a VS Code window keeps while its reload notice is up
# (extension.js askReload), as this process's: a pid that is alive
$rpDir = $script:ChatReloadPendingDir
$null = New-Item -ItemType Directory -Path $rpDir -Force
$meStart = [DateTimeOffset]::new((Get-Process -Id $PID).StartTime).ToUnixTimeMilliseconds()
function Write-RpFile([int]$HostPid, [int64]$Started, [object[]]$Asks, [string]$Window = 'Hospital beds') {
    $o = [ordered]@{ v = 1; pid = $HostPid; started = $Started; window = $Window; asks = @($Asks) }
    [System.IO.File]::WriteAllText((Join-Path $rpDir "$HostPid.json"), ($o | ConvertTo-Json -Compress -Depth 5), [System.Text.UTF8Encoding]::new($true))
}
$askA = [ordered]@{ id = "$PID-1-a"; state = 'offered'; say = '"Old chat" deleted - the chat list still shows it'; text = 'Reload to drop it.'; at = 1 }
$askB = [ordered]@{ id = "$PID-2-b"; state = 'anyway'; say = 'it would stop 2 working chats'; text = 'Reload anyway? Two chats work here.'; at = 2 }
Write-RpFile $PID $meStart @($askA, $askB)
# a window gone: a multiple of 4 - Windows drops a pid's low two bits as it
# opens one - that no running process has
$pidsNow = @(Get-Process | ForEach-Object Id)
$gonePid = 4000
while ($pidsNow -contains $gonePid) { $gonePid += 4 }
Write-RpFile $gonePid $meStart @($askA)
[System.IO.File]::WriteAllText((Join-Path $rpDir 'notes.json'), '{}', $utf8)
$rp = @(Read-ChatReloadPending)
Check 'the reloads windows ask about: one entry a window, its newest ask, and a gone window''s file removed' ($rp.Count -eq 1 -and $rp[0].pid -eq $PID -and
    $rp[0].id -eq "$PID-2-b" -and $rp[0].state -eq 'anyway' -and $rp[0].count -eq 2 -and $rp[0].window -eq 'Hospital beds' -and
    -not (Test-Path -LiteralPath (Join-Path $rpDir "$gonePid.json"))) ($rp | ConvertTo-Json -Compress)
# a pid alive but started days after the file says: reused, not that window
Write-RpFile $PID ($meStart - 3 * 86400000) @($askA)
$rpReused = @(Read-ChatReloadPending)
Check 'a file whose pid now names a process started long after it is removed as a reused pid' ($rpReused.Count -eq 0 -and -not (Test-Path -LiteralPath (Join-Path $rpDir "$PID.json"))) "$($rpReused.Count)"
Write-RpFile $PID $meStart @()
Check 'a window with no ask left open shows nothing' (@(Read-ChatReloadPending).Count -eq 0) ''
Check 'no pending folder at all: nothing, and no error' (@(Read-ChatReloadPending -Dir (Join-Path $sb 'no-such-pending')).Count -eq 0) ''

# the answer the window reads (extension.js onReloadAnswer): no BOM, which
# JSON.parse would take for a character, and an at Date.parse reads
Write-ChatReloadAnswer -HostPid $PID -Id "$PID-2-b" -Answer later
$ansFile = Join-Path $script:ChatReloadAnswerDir "$PID.json"
$ansBytes = [System.IO.File]::ReadAllBytes($ansFile)
$ansText = [System.IO.File]::ReadAllText($ansFile)
$ans = $ansText | ConvertFrom-Json
# at matched in the text: pwsh 7's ConvertFrom-Json turns an ISO time into a DateTime
Check 'the overlay''s answer: reload-answer/<pid>.json with the ask''s id, the answer and a UTC at, without a BOM' ($ansBytes[0] -eq [byte][char]'{' -and
    $ans.id -eq "$PID-2-b" -and $ans.answer -eq 'later' -and $ansText -match '"at":"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z"') ([System.Text.Encoding]::UTF8.GetString($ansBytes))
Remove-Item -LiteralPath $ansFile -Force

# the collector: the snapshot's header.reload, its note, the tooltip; one
# answered here is left out until the window has taken it
Write-RpFile $PID $meStart @($askA, $askB)
$ctxR = New-ChatOverlayContext
$snapR = Invoke-ChatOverlayCycle $ctxR -Peek
$hdR = @($snapR.header.reload)
$noteR = @($snapR.header.notes | Where-Object { (Get-ChatField $_ 'kind') -eq 'reload' })
Check 'a pass puts the ask in header.reload, and a note of kind reload for -Print and the macOS panel' ($hdR.Count -eq 1 -and $hdR[0].id -eq "$PID-2-b" -and
    $noteR.Count -eq 1 -and $noteR[0].text -eq 'Hospital beds needs a reload - it would stop 2 working chats' -and $noteR[0].tone -eq 'warn') ($snapR.header | ConvertTo-Json -Compress -Depth 4)
$seenR = [int64]$hdR[0].seenAt
$nowMsR = [DateTimeOffset]::new((Get-Date)).ToUnixTimeMilliseconds()
Check 'header.reload carries seenAt, the epoch ms the ask was first seen (the panel status box counts its 30 s from it)' (
    $seenR -gt 0 -and [Math]::Abs($nowMsR - $seenR) -lt 60000 -and $seenR -eq (ConvertTo-ChatOverlayMs $ctxR.ReloadSeen["${PID}:$PID-2-b"])) "$seenR $nowMsR"
# two windows asking at once: one entry each, and the pass takes both
$other = Get-Process | Where-Object { $_.Id -ne $PID -and $_.Id -gt 4 } | ForEach-Object { try { if ($_.StartTime) { $_ } } catch {} } | Select-Object -First 1
if ($other) {
    Write-RpFile $other.Id ([DateTimeOffset]::new($other.StartTime).ToUnixTimeMilliseconds()) @([ordered]@{ id = "$($other.Id)-1-c"; state = 'offered'; say = 'x'; text = 't'; at = 3 }) 'Second window'
    $ctxT = New-ChatOverlayContext
    $snapT = Invoke-ChatOverlayCycle $ctxT -Peek
    $hdT = @($snapT.header.reload)
    Remove-Item -LiteralPath (Join-Path $rpDir "$($other.Id).json") -Force -EA SilentlyContinue
    Check 'two windows asking at once: an entry each, in header.reload and the notes' ($hdT.Count -eq 2 -and
        @($hdT | ForEach-Object { $_.window } | Sort-Object) -join ',' -eq 'Hospital beds,Second window' -and
        @($snapT.header.notes | Where-Object { (Get-ChatField $_ 'kind') -eq 'reload' }).Count -eq 2) ($snapT.header | ConvertTo-Json -Compress -Depth 4)
}
else { Check 'two windows asking at once (no second process with a start time readable here - skipped)' $true '' }
$ctxR.ReloadAnswered["${PID}:$PID-2-b"] = Get-Date
$snapR2 = Invoke-ChatOverlayCycle $ctxR -Peek
$ctxR.ReloadAnswered["${PID}:$PID-2-b"] = (Get-Date).AddSeconds(-31)
$snapR3 = Invoke-ChatOverlayCycle $ctxR -Peek
Check 'answered here, it is left out for 30 s - then shown again, the window never having taken it' (@($snapR2.header.reload).Count -eq 0 -and
    @($snapR3.header.reload).Count -eq 1 -and -not $ctxR.ReloadAnswered.Count) "$(@($snapR2.header.reload).Count) $(@($snapR3.header.reload).Count)"
# unanswered, it goes by itself 30 s after a pass first had it; a newer
# ask in the window is another, shown its own 30 s
$seenR = $ctxR.ReloadSeen["${PID}:$PID-2-b"]
$ctxR.ReloadSeen["${PID}:$PID-2-b"] = (Get-Date).AddSeconds(-29)
$snapR4 = Invoke-ChatOverlayCycle $ctxR -Peek
$ctxR.ReloadSeen["${PID}:$PID-2-b"] = (Get-Date).AddSeconds(-31)
$snapR5 = Invoke-ChatOverlayCycle $ctxR -Peek
$ctxR.ReloadSeen['1:gone'] = (Get-Date).AddSeconds(-5)
$askC = [ordered]@{ id = "$PID-3-c"; state = 'offered'; say = 'x'; text = 't'; at = 3 }
Write-RpFile $PID $meStart @($askA, $askB, $askC)
$ctxR.ReloadsAt = [datetime]::MinValue
$snapR6 = Invoke-ChatOverlayCycle $ctxR -Peek
Check 'unanswered, a reload ask leaves the overlay 30 s after it was first seen; a newer one shows; a gone one''s time is dropped' ($seenR -is [datetime] -and
    @($snapR4.header.reload).Count -eq 1 -and @($snapR5.header.reload).Count -eq 0 -and
    @($snapR6.header.reload).Count -eq 1 -and @($snapR6.header.reload)[0].id -eq "$PID-3-c" -and -not $ctxR.ReloadSeen.ContainsKey('1:gone') -and
    -not $ctxR.ReloadSeen.ContainsKey("${PID}:$PID-2-b")) "$(@($snapR4.header.reload).Count) $(@($snapR5.header.reload).Count) $(@($snapR6.header.reload).Count) $($ctxR.ReloadSeen.Keys -join ',')"
Write-RpFile $PID $meStart @($askA, $askB)
$ctxR.ReloadsAt = [datetime]::MinValue
$ctxR.ReloadSeen.Clear()
Check 'the reload file is read every 2 s, not every pass' ((Get-Command Invoke-ChatOverlayCycle).Definition.Contains('($now - $Ctx.ReloadsAt).TotalSeconds -ge 2')) ''
Check 'Format-ChatOverlayReloadText: a window with no name, and no why' ((Format-ChatOverlayReloadText ([pscustomobject]@{ window = ''; say = '' })) -eq 'a VS Code window needs a reload') ''

Remove-Item -LiteralPath $ansFile, (Join-Path $rpDir "$PID.json"), (Join-Path $rpDir 'notes.json') -Force -EA SilentlyContinue
