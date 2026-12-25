<#
Proves tests/live/overlay-kit.ps1 on a real overlay: the kit's own smoke, and
the pattern for every overlay-<topic>.ps1 beside it. Stands in for the by-hand
"look at the panel" of docs/testing-by-hand.md's panel steps (Panel view,
Character view, back) with checks that need no eyes on the screen.

Run:   pwsh -File tests/live/overlay-smoke.ps1 [-Only smoke.1] [-List] [-Exe <chatq-overlay.exe>]
       powershell -File tests/live/overlay-smoke.ps1
The exe is the live target dir's (built first when older than the sources,
native/overlay/target/live); -Exe names another.

smoke.1  a cloaked overlay on a sandbox (data/live/overlay-smoke/smoke/),
         Panel view, into Character view (the bar up on the character) and
         back: after each step every window of the overlay is cloaked or off
         screen, the foreground window is the one it was before the run, and
         a PrintWindow capture of the stage (and the bar) is not blank; the
         two views' captures differ. The captures stay in shots\ for a look.

Stays by hand: how any of it looks (art, colours, fade); a person's real
pointer and the real tray. Only the overlay this script starts is stopped.
Exit code = the number of FAIL lines.
#>
param([string[]]$Only, [switch]$List, [string]$Exe)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')

# one look at the run: every window of ours unseen, the foreground not moved, and
# the stage window (and the bar, when asked) captured to shots\<name>.png and not blank
function Test-SmokeStep {
    param($Ov, [string]$Name, [int64]$Foreground, [switch]$Bar)
    $out = @{}
    $u = Get-LiveUi $Ov
    $wins = @(Get-LiveWindows $Ov -Visible)
    $seen = @($wins | Where-Object { -not (Test-LiveWindowUnseen $_) })
    Check 'smoke.1' ($wins.Count -gt 0 -and $seen.Count -eq 0) "$Name : $($wins.Count) windows, $($seen.Count) on screen - $(($wins | ForEach-Object { Format-LiveWindow $_ }) -join ' | ')"
    $fg = Get-LiveForeground
    $fgPid = Get-LiveWindowPid $fg
    Check 'smoke.1' ($fg -eq $Foreground -and $fgPid -ne $Ov.Pid) "$Name : foreground 0x$('{0:x}' -f $fg) (was 0x$('{0:x}' -f $Foreground), ours: $($fgPid -eq $Ov.Pid))"
    $at = @($u.drawn.pos[0])
    $stage = @($wins | Where-Object { $_.X -eq $at[0] -and $_.Y -eq $at[1] } | Sort-Object { $_.W * $_.H } -Descending | Select-Object -First 1)
    if (-not $stage) { Check 'smoke.1' $false "$Name : no window at the stage's place $($at -join ',')"; return $out }
    $bm = Save-LiveCapture $stage[0].Hwnd (Join-Path $Ov.Sandbox.Shots "$Name.png")
    $st = Get-LivePixelStats $bm
    Check 'smoke.1' (-not (Test-LiveBlank $bm)) "$Name : stage $($stage[0].W)x$($stage[0].H) captured, $($st.Visible) of $($st.Total) pixels drawn, $($st.Distinct) colours"
    $out.Stage = $bm
    if ($Bar) {
        $b = @($u.drawn.pos[2])
        $bw = @($wins | Where-Object { $_.X -eq $b[0] -and $_.Y -eq $b[1] } | Select-Object -First 1)
        if (-not $bw) { Check 'smoke.1' $false "$Name : no bar window at $($b -join ',')" }
        else {
            $bb = Save-LiveCapture $bw[0].Hwnd (Join-Path $Ov.Sandbox.Shots "$Name-bar.png")
            $bs = Get-LivePixelStats $bb
            Check 'smoke.1' (-not (Test-LiveBlank $bb)) "$Name : bar $($bw[0].W)x$($bw[0].H) captured, $($bs.Visible) pixels drawn, $($bs.Distinct) colours"
            $bb.Dispose()
        }
    }
    $out
}

$sc = [ordered]@{}
$sc['smoke.1'] = @{ What = 'a cloaked overlay: Panel view, Character view and back - windows unseen, foreground unmoved, captures not blank'; Run = {
        $fg0 = Get-LiveForeground
        $sb = New-LiveSandbox 'smoke'
        $rows = @(
            (New-LiveRow -Title 'smoke idle' -Status 'idle' -Project 'alpha'),
            (New-LiveRow -Title 'smoke busy' -Status 'busy' -Project 'beta' -Prompt 'building the thing'),
            (New-LiveRow -Title 'smoke waiting' -Status 'waiting' -Project 'gamma'),
            (New-LiveRow -Title 'smoke cutoff' -Status 'cutoff' -Project 'delta'))
        Write-LiveSnap $sb -Rows $rows -Config @{ characterSize = 100 }
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe
        Check 'smoke.1' (-not $ov.Process.HasExited) "started: pid $($ov.Pid), drawn, ui $($ov.UiFile)"
        $u = Get-LiveUi $ov
        # to a known start: unfolded, Panel view
        if ($u.drawn.collapsed) { $null = Send-LiveDrive $ov 'click collapse' -SettleMs 800 }
        if ($u.drawn.hud) { $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500 }
        $u = Wait-LiveUi $ov { param($u) $u.drawn -and -not $u.drawn.hud -and -not $u.drawn.collapsed } -Timeout 5000
        Check 'smoke.1' ([bool]$u) "Panel view: hud=$($u.drawn.hud) collapsed=$($u.drawn.collapsed) rows=$($u.drawn.rows)"
        $panel = Test-SmokeStep $ov 'panel-view' $fg0
        $null = Send-LiveDrive $ov 'menu character-view' -SettleMs 2500
        $u = Wait-LiveUi $ov { param($u) $u.drawn.hud } -Timeout 5000
        Check 'smoke.1' ([bool]$u) 'Character view entered: drawn.hud'
        $null = Send-LiveDrive $ov 'hover hud' -SettleMs 1200
        $char = Test-SmokeStep $ov 'character-view' $fg0 -Bar
        if ($panel.Stage -and $char.Stage) {
            $d = Get-LiveDiff $panel.Stage $char.Stage
            Check 'smoke.1' ($d.Count -gt 0) "the two views' captures differ in $($d.Count) pixels"
        }
        $null = Send-LiveDrive $ov 'hover -'
        $null = Send-LiveDrive $ov 'menu panel-view' -SettleMs 2500
        $u = Wait-LiveUi $ov { param($u) $u.drawn -and -not $u.drawn.hud } -Timeout 5000
        Check 'smoke.1' ([bool]$u) 'back to Panel view: drawn.hud gone'
        $back = Test-SmokeStep $ov 'panel-view-again' $fg0
        foreach ($b in $panel.Stage, $char.Stage, $back.Stage) { if ($b) { $b.Dispose() } }
        $r = Stop-LiveOverlay $ov
        Check 'smoke.1' ($r.Exited -and -not $r.Killed) "stdin closed: the overlay quit (exit $($r.ExitCode), killed $($r.Killed))"
        Check 'smoke.1' ((Get-LiveForeground) -eq $fg0) 'foreground unchanged across the whole run'
    } }
$script:Exe = $Exe
exit (Invoke-LiveScenarios -Script 'overlay-smoke' -Scenarios $sc -Only $Only -List:$List)
