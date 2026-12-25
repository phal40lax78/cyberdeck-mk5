<#
Character view's bar after a skin change, on a real panel (TESTING.md
"Overlay panel"). Builds chatq-overlay.exe in
release into native/overlay/target/m9/ (its own target dir: the launcher
never takes it for the live overlay), unless -Exe names one. Starts it on a
data folder of its own (data/m9-bar by default), hidden (CHATQ_CLOAK), with
no tray (CHATQ_NOTRAY) and never in front (CHATQ_NOFRONT), Character size
100; drives it through CHATQ_PANEL_DRIVE (App::drive_line) into Character
view and through skin picks from both views. After each step it reads the
windows as Windows has them, never changing them, and checks:
- the stage's window stands where the panel says (overlay-ui.json
  drawn.pos[0]): App::rescale and App::stage_onto_screen once moved only
  that place, so the bar, box and hover went off the character till a drag;
- with the pointer on the character, the bar's window lies inside the
  stage's window.
The packs worn are copied from -Skins (data/skins by default); none there
picks the default only. -X/-Y start the panel at a place of its own (the
left edge exercises stage_onto_screen). The exit code is the number of
failed checks. It stops only the process it started.
A build whose App::stage_to_pos moves only that place fails 8 of its 9
checks, the stage's window 198 px left of its place.
#>
param([string]$Exe, [string]$Data, [string]$Skins, [int]$X = -1, [int]$Y = -1)
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot)
if (-not $Data) { $Data = Join-Path $root 'data\m9-bar' }
if (-not $Skins) { $Skins = Join-Path $root 'data\skins' }
if (-not $Exe) {
    $t = Join-Path $root 'native\overlay\target\m9'
    cargo build --release --manifest-path (Join-Path $root 'native\overlay\Cargo.toml') --config (Join-Path $root 'native\.cargo\config.toml') --target-dir $t -p chatq-overlay -j 4
    if ($LASTEXITCODE) { exit 1 }
    $Exe = Join-Path $t 'release\chatq-overlay.exe'
}
if (Test-Path -LiteralPath $Data) { Remove-Item -LiteralPath $Data -Recurse -Force }
New-Item -ItemType Directory -Force $Data | Out-Null
$packs = @()
if (Test-Path -LiteralPath $Skins) {
    $packs = @(Get-ChildItem -LiteralPath $Skins -Directory | Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'skin.json') } | Select-Object -First 3)
    if ($packs) { New-Item -ItemType Directory -Force (Join-Path $Data 'skins') | Out-Null }
    foreach ($p in $packs) { Copy-Item -Recurse -LiteralPath $p.FullName (Join-Path $Data 'skins') }
}
# the picks in turn: each pack, and the default where fewer than three
$ids = @($packs | ForEach-Object { $_.Name }) + @('default', 'default', 'default')
if ($X -ge 0) { Set-Content -LiteralPath (Join-Path $Data 'overlay-state.json') -Value (ConvertTo-Json @{ x = $X; y = $Y }) }
$drive = Join-Path $Data 'drive'
$uiFile = Join-Path $Data 'overlay-ui.json'
$since = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
$sid = [guid]::NewGuid().ToString()
function Write-Snap {
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    $row = [ordered]@{ key = "s:$sid"; kind = 'session'; status = 'idle'; where = 'here'; sessionId = $sid; title = 'bar drive'; cwd = 'C:\nowhere\bar' }
    $snap = [ordered]@{ schema = 1; version = '0.0.0'; pid = $PID; at = $now; header = @{}; counts = @{}; config = @{ characterSize = 100 }
        commands = @(); rows = @($row); recent = @(); recentMore = @(); events = @()
        ui = [ordered]@{ spin = $false; console = $false; closing = $false; claudeHome = (Join-Path $Data 'claude'); tabs = @() } }
    $tmp = Join-Path $Data 'overlay.json.tmp'
    [IO.File]::WriteAllText($tmp, (ConvertTo-Json $snap -Depth 8 -Compress))
    Move-Item -LiteralPath $tmp (Join-Path $Data 'overlay.json') -Force
}
function Get-Ui { try { Get-Content -LiteralPath $uiFile -Raw | ConvertFrom-Json } catch { $null } }
# a drive line, taken once its file is gone, then 2.5 s: past a cross-fade
function Send-Drive([string]$Line) {
    Write-Snap
    [IO.File]::WriteAllText($drive, $Line)
    $t = [Diagnostics.Stopwatch]::StartNew()
    while ((Test-Path -LiteralPath $drive) -and $t.ElapsedMilliseconds -lt 5000) { Start-Sleep -Milliseconds 100 }
    for ($i = 0; $i -lt 25; $i++) { Start-Sleep -Milliseconds 100; if ($i % 10 -eq 0) { Write-Snap } }
}
# the process's shown top-level windows, in physical pixels
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class BarWin {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public static List<int[]> Windows(int pid) {
        var all = new List<int[]>();
        var was = SetThreadDpiAwarenessContext(new IntPtr(-4));
        try {
            EnumWindows((h, l) => {
                uint p; RECT r;
                GetWindowThreadProcessId(h, out p);
                if (p == pid && IsWindowVisible(h) && GetWindowRect(h, out r))
                    all.Add(new[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top });
                return true;
            }, IntPtr.Zero);
        } finally { SetThreadDpiAwarenessContext(was); }
        return all;
    }
}
'@
$script:pass = 0; $script:fail = 0
function Check([string]$Name, [bool]$Ok, [string]$Detail) {
    if ($Ok) { $script:pass++; "PASS $Name : $Detail" } else { $script:fail++; "FAIL $Name : $Detail" }
}
function Format-Wins($Wins) { ($Wins | ForEach-Object { '[' + ($_ -join ',') + ']' }) -join ' ' }
# the stage's window at the panel's place; in Character view, the bar over it
function Test-Step([string]$Name) {
    $u = Get-Ui
    $at = @(@($u.drawn.pos)[0])
    $wins = @([BarWin]::Windows($script:p.Id))
    $stage = $wins | Where-Object { $_[0] -eq $at[0] -and $_[1] -eq $at[1] } | Select-Object -First 1
    Check $Name ([bool]$stage) "hud=$($u.drawn.hud) skin=$($u.drawn.skin) pos[PANEL]=$($at -join ',') windows: $(Format-Wins $wins)"
    if (-not $u.drawn.hud) { return }
    Send-Drive 'hover hud'
    $bar = @(@((Get-Ui).drawn.pos)[2])
    $wins = @([BarWin]::Windows($script:p.Id))
    $bw = $wins | Where-Object { $_[0] -eq $bar[0] -and $_[1] -eq $bar[1] } | Select-Object -First 1
    # the stage: the one window at least 300 x 250 (the gauges are shorter)
    $sw = $wins | Where-Object { $_[2] -ge 300 -and $_[3] -ge 250 } | Select-Object -First 1
    $in = $bw -and $sw -and $bw[0] -ge $sw[0] -and ($bw[0] + $bw[2]) -le ($sw[0] + $sw[2])
    Check "$Name - the bar inside the drawn stage" $in "bar $($bw -join ',') stage $($sw -join ',')"
    Send-Drive 'hover -'
}
$psi = [Diagnostics.ProcessStartInfo]::new($Exe, ('"' + $Data + '" --since ' + $since))
$psi.UseShellExecute = $false
$psi.RedirectStandardInput = $true
foreach ($k in 'CHATQ_CLOAK', 'CHATQ_NOTRAY', 'CHATQ_NOFRONT') { $psi.Environment[$k] = '1' }
$psi.Environment['CHATQ_PANEL_DRIVE'] = $drive
Write-Snap
$script:p = [Diagnostics.Process]::Start($psi)
try {
    $t = [Diagnostics.Stopwatch]::StartNew()
    while (-not ((Get-Ui).drawn) -and $t.ElapsedMilliseconds -lt 15000) { Start-Sleep -Milliseconds 200; Write-Snap }
    Start-Sleep -Milliseconds 1500
    $u = Get-Ui
    if (-not $u.drawn) { Check 'started: drawn' $false 'no overlay-ui.json drawn in 15 s'; exit $script:fail }
    if ($u.drawn.collapsed) { Send-Drive 'click collapse' }
    if ($u.drawn.hud) { Send-Drive 'menu panel-view' }
    Send-Drive 'menu character-view'
    Test-Step 'Character view entered (cross-fade)'
    Send-Drive "menu skin $($ids[0])"
    Test-Step "skin $($ids[0]) picked in Character view"
    Send-Drive 'menu panel-view'
    Test-Step 'back to Panel view'
    Send-Drive "menu skin $($ids[1])"
    Test-Step "skin $($ids[1]) picked from Panel view (Character view, no fade)"
    Send-Drive "menu skin $($ids[2])"
    Test-Step "skin $($ids[2]) picked in Character view"
    "pass $script:pass fail $script:fail"
}
finally {
    try { $script:p.StandardInput.Close() } catch { }
    if (-not $script:p.WaitForExit(5000)) { $script:p.Kill() }
}
exit $script:fail
