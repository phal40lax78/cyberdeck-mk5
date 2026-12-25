<#
Tier 1: do the live overlay's timers run while its menu is open (docs/testing-by-hand.md
"The overlay's own cost", "Timers with the menu open")? Opens the menu
through the tray window's own message - chatq-overlay-tray is posted
WM_APP + 1 with a right button's up as lParam, as a right click on the
icon sends it - so no real mouse or key is used. A menu opened that way can
shut at once ("focus went to ... (another app's)": a posted message gives
no right to the foreground); then it is posted again, up to -Tries times.
The menu is held -HoldSec seconds and shut by the same message ("opened
again"). Then it waits for overlay-panel.log's "ui 60s" lines that cover
the hold and checks each: the 1 s tick ran (some timer n >= 58), and no
repeated timer (n >= 50) had a gap of a second or more. The exit code is
the number of failed checks; it changes nothing but the menu.
#>
param([int]$HoldSec = 10, [int]$Tries = 3)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class MenuTimers {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
}
'@
$WM_TRAY = 0x8001       # WM_APP + 1 (trayicon.rs)
$RIGHT_UP = 0x0205      # the right button's up, as the tray's lParam
$tray = [MenuTimers]::FindWindow('chatq-overlay-tray', [NullString]::Value)
if ($tray -eq [IntPtr]::Zero) { Write-Host '  FAIL  no overlay running: no chatq-overlay-tray window'; exit 1 }
[uint32]$trayPid = 0; $null = [MenuTimers]::GetWindowThreadProcessId($tray, [ref]$trayPid)
# <tool>\bin\<version>\<target>\chatq-overlay.exe -> <tool>\data\logs
$exe = (Get-Process -Id $trayPid).Path
$log = Join-Path (Split-Path (Split-Path (Split-Path (Split-Path $exe)))) 'data\logs\overlay-panel.log'
Write-Host "  overlay $exe (pid $trayPid), log $log"

function Tail-From([long]$From) {
    $fs = [System.IO.File]::Open($log, 'Open', 'Read', 'ReadWrite')
    try { $null = $fs.Seek($From, 'Begin'); return (New-Object System.IO.StreamReader $fs).ReadToEnd() } finally { $fs.Dispose() }
}
function Post { $null = [MenuTimers]::PostMessage($tray, $WM_TRAY, [IntPtr]::Zero, [IntPtr]$RIGHT_UP) }

$from = (Get-Item -LiteralPath $log).Length
$opened = $null
for ($t = 1; $t -le $Tries -and -not $opened; $t++) {
    $mark = (Get-Item -LiteralPath $log).Length
    Post
    Start-Sleep -Milliseconds 1500
    $said = Tail-From $mark
    if ($said -match 'ui: menu open' -and $said -notmatch 'ui: menu shut') { $opened = Get-Date }
    elseif ($said -match 'ui: menu open') { Write-Host "  try $t : opened and shut at once, posting again" }
}
$script:fail = 0
function Check($name, [bool]$ok, $detail) {
    if ($ok) { Write-Host "  ok    $name" } else { $script:fail++; Write-Host "  FAIL  $name  $detail" }
}
if (-not $opened) {
    Check "the menu opened and stayed (tries: $Tries)" $false (Tail-From $from)
    exit $script:fail
}
Start-Sleep -Seconds $HoldSec
$mark = (Get-Item -LiteralPath $log).Length
Post
Start-Sleep -Milliseconds 1500
$shut = Tail-From $mark
$closed = Get-Date
Check "the menu stayed open $HoldSec s and shut on the second post" ($shut -match 'ui: menu shut: opened again') $shut

# the "ui 60s" lines from the open until one written after the shut
$deadline = (Get-Date).AddSeconds(75)
do {
    $lines = @((Tail-From $from) -split "`r?`n" | Where-Object { $_ -match ' ui 60s: ' })
    $after = @($lines | Where-Object { $_ -match ' (\d\d:\d\d:\d\d) ui 60s' -and [datetime]::ParseExact($Matches[1], 'HH:mm:ss', $null) -ge $closed.Date.Add($closed.TimeOfDay) })
    if ($after.Count) { break }
    Start-Sleep -Seconds 2
} while ((Get-Date) -lt $deadline)
Check 'a "ui 60s" line written after the shut' ($after.Count -gt 0) ''
foreach ($l in $lines) {
    $parts = [regex]::Matches($l, '(\S+:\d+) n(\d+) sum \S+ max \S+ gap (\d+)')
    $tick = @($parts | Where-Object { [int]$_.Groups[2].Value -ge 58 }).Count -gt 0
    $stalls = @($parts | Where-Object { [int]$_.Groups[2].Value -ge 50 -and [int]$_.Groups[3].Value -ge 1000 } | ForEach-Object { "$($_.Groups[1].Value) gap $($_.Groups[3].Value)" })
    $at = if ($l -match ' (\d\d:\d\d:\d\d) ui 60s') { $Matches[1] } else { '?' }
    Check "minute to $at : the 1 s tick ran, no repeated timer stood still" ($tick -and -not $stalls.Count) "$($stalls -join ', ') / $l"
}
exit $script:fail
