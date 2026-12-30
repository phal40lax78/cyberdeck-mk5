<#
Headless stand-ins for docs/testing-by-hand.md's "S58, the overlay in Slint, by hand" items 1
and 2 (the chord held; a 128-unit tooltip). Built on
tests/live/overlay-kit.ps1 (dot-sourced at the top).

Run:   powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\overlay-tray.ps1 [-Only tray.1] [-List] [-Exe <chatq-overlay.exe>] [-NoCargo] [-CargoTimeoutMin <n, default 40>]
       pwsh -NoProfile -File tests/live/overlay-tray.ps1

tray.1  a held chord is one press. Who holds the guard: the live
        overlay registers its chords in [Tray.register](native/overlay/src/trayicon/win.rs)
        with MOD_NOREPEAT and has NO debounce of its own: WM_HOTKEY becomes
        trayicon::Ev::Hotkey, which [App.tray](native/overlay/src/app.rs) hands to
        App.act("hotkey") (a plain toggle of the panel's hidden flag). So the guard is
        the OS flag, and what is asserted is (a) the source passes MOD_NOREPEAT with
        the chord's modifiers (a source-text check, printed TIER0, never PASS: it is
        not behaviour and no cargo test covers the flag, so HAND), and (b) on a real
        cloaked overlay two Hotkey events in a row, sent by the drive verb "hotkey",
        toggle twice. The drive verb enters at App.tray's Ev::Hotkey arm and so App.act,
        NOT through WM_HOTKEY or the window procedure; so (b) proves the app has no
        debounce of its own, nothing of the OS path:
        hidden false -> false, then one event -> true, one more -> false. (b) fails
        the day the app grows its own debounce; then the step should drive repeated
        events and assert one press instead. The overlay's chord is never registered
        here (CHATQ_NOTRAY: no tray, no hotkey window), so nothing of this PC's
        keyboard is touched.
tray.2  the tray tooltip with 128 units set. The live tooltip is
        [clock.tooltip](native/overlay/src/clock.rs), cut to 127 UTF-16 units (126 and
        an ellipsis); the spike's own 128-unit set (tray.rs set_tooltip) and
        gate::tray::cut_tip are the spike's, a real tray icon (not run). Under
        CHATQ_NOTRAY the overlay sets no icon and logs no tooltip text, so there is
        no seam to read it live: TIER0. Asserted: the kept vector
        native/vectors/overlay-clock.json case "tooltip cut to 127" expects exactly
        127 UTF-16 units ending in the ellipsis. The vector-only lines are TIER0
        (they read a kept file, not the product), naming
        `cargo test every_clock_case_says_what_powershell_said`; when cargo runs, that
        test's result is the PASS (it runs the case through clock::tooltip), in the
        kit's own target dir. -NoCargo skips the cargo run (tray.2 then prints a HAND line, no PASS for the
        tooltip cut); without it the cargo step has a timeout (-CargoTimeoutMin,
        default 40): on expiry it prints FAIL and kills only the cargo process
        tree this script started.

Stays by hand: whether Windows delivers auto-repeat through RegisterHotKey at a
real keyboard (MOD_NOREPEAT is an OS behaviour); what Windows' tooltip shows
for 128 units on a real tray icon (eyes only, and moot: the port cuts at 127).
No cargo test covers the NOREPEAT flag or the spike's cut_tip. Artifacts:
data/live/overlay-tray/<name>/. Exit code = the number of FAIL lines.
#>
param([string[]]$Only, [switch]$List, [string]$Exe, [switch]$NoCargo, [int]$CargoTimeoutMin = 40)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'overlay-kit.ps1')

$script:TrRoot = Get-LiveRoot

$sc = [ordered]@{}

function Tier0 { param([string]$Id, [string]$Text) Write-Host "TIER0 $Id : $Text" }

$sc['tray.1'] = @{ What = 'a held chord is one press - MOD_NOREPEAT passed at registration, and no debounce of the app''s own (two hotkey events toggle twice)'; Run = {
        $id = 'tray.1'
        $src = [IO.File]::ReadAllText((Join-Path $script:TrRoot 'native\overlay\src\trayicon\win.rs'))
        $reg = [regex]::Match($src, 'RegisterHotKey\(\s*Some\(self\.hwnd\),\s*id,\s*HOT_KEY_MODIFIERS\(k\.mods \| MOD_NOREPEAT\.0\),\s*k\.vk,')
        if ($reg.Success) { Tier0 $id 'source text of trayicon/win.rs Tray::register: RegisterHotKey is called with k.mods | MOD_NOREPEAT (a regex over the source, not behaviour; no cargo test covers the flag)' }
        else { Check $id $false 'trayicon/win.rs Tray::register no longer matches the MOD_NOREPEAT RegisterHotKey call this check reads (source changed: re-read it)' }
        $ev = [regex]::Match($src, 'WM_HOTKEY => push\(hwnd, Ev::Hotkey\(wparam\.0 as i32\)\)')
        if ($ev.Success) { Tier0 $id 'source text of the window procedure: WM_HOTKEY => push Ev::Hotkey with no filter (a regex over the source, not behaviour; no cargo test covers it)' }
        else { Check $id $false 'trayicon/win.rs window procedure no longer matches the WM_HOTKEY push this check reads (source changed: re-read it)' }

        $sb = New-LiveSandbox 'tray'
        Write-LiveSnap $sb -Rows @((New-LiveRow -Title 'tray idle' -Status 'idle' -Project 'alpha'))
        $ov = Start-LiveOverlay -Sandbox $sb -Exe $script:Exe -State @{ hidden = $false; collapsed = $false }
        $u = Get-LiveUi $ov
        # fixture precondition (the script seeded hidden = false): setup, not a PASS; a fixture that did not take is a FAIL
        if ([bool]$u.drawn.hidden) { Check $id $false "setup: the seeded panel did not start shown (drawn.hidden $($u.drawn.hidden))" }
        else { Write-Host "     setup: the seeded panel starts shown (drawn.hidden $($u.drawn.hidden))" }
        $null = Send-LiveDrive $ov @('hotkey', 'hotkey') -SettleMs 800
        $u = Get-LiveUi $ov
        Check $id (-not [bool]$u.drawn.hidden) "two drive 'hotkey' events (entering at App.tray -> App.act, NOT via WM_HOTKEY): toggled twice, back to shown (drawn.hidden $($u.drawn.hidden)) - the app has no debounce of its own"
        $null = Send-LiveDrive $ov 'hotkey' -SettleMs 800
        $u = Wait-LiveUi $ov { param($u) $u.drawn.hidden } -Timeout 4000
        Check $id ([bool]$u) 'one drive hotkey event (App.act, not WM_HOTKEY): the panel hidden'
        $null = Send-LiveDrive $ov 'hotkey' -SettleMs 800
        $u = Wait-LiveUi $ov { param($u) -not $u.drawn.hidden } -Timeout 4000
        Check $id ([bool]$u) 'one more drive hotkey event (App.act, not WM_HOTKEY): the panel shown again'
        $r = Stop-LiveOverlay $ov
        Check $id ($r.Exited -and -not $r.Killed) "the overlay quit by its stdin (exit $($r.ExitCode), killed $($r.Killed))"
        Hand $id 'no cargo test covers MOD_NOREPEAT or the WM_HOTKEY path; hold the spare chord at this PC''s own keyboard: whether Windows delivers the auto-repeat through RegisterHotKey is the OS (MOD_NOREPEAT); the log shows one press'
    } }

$sc['tray.2'] = @{ What = 'the tray tooltip cut at 127 UTF-16 units - the kept vector and cargo test of clock::tooltip (TIER0: no seam reads the live text under CHATQ_NOTRAY)'; Run = {
        $id = 'tray.2'
        $raw = [IO.File]::ReadAllText((Join-Path $script:TrRoot 'native\vectors\overlay-clock.json'))
        $j = $raw.TrimStart([char]0xFEFF) | ConvertFrom-Json
        $case = @($j.cases | Where-Object { $_.name -eq 'tooltip cut to 127' })
        if ($case.Count -ne 1) { Check $id $false 'the vector has no single case "tooltip cut to 127" (the file changed)' }
        else {
            $want = [string]$case[0].expect
            if ($want.Length -eq 127 -and $want[126] -eq [char]0x2026) { Tier0 $id "vector-only: the kept case's expected text is $($want.Length) UTF-16 units, 126 and the ellipsis - reads the vector file, not the product; the cargo test every_clock_case_says_what_powershell_said is what runs it" }
            else { Check $id $false "the vector's expected text is $($want.Length) units, not 127 ending in the ellipsis" }
        }
        if ($NoCargo) { Hand $id '-NoCargo: cargo test every_clock_case_says_what_powershell_said not run here'; }
        else {
            $log = Join-Path $script:TrRoot 'data\live\overlay-tray\clock-test.log'
            $elog = $log + '.err'
            New-Item -ItemType Directory -Force (Split-Path $log) | Out-Null
            $cargo = Get-Command cargo -ErrorAction SilentlyContinue
            if (-not $cargo) { Check $id $false 'cargo is not on PATH: cannot run every_clock_case_says_what_powershell_said (use -NoCargo to skip)' }
            else {
                $root = $script:TrRoot
                $argl = 'test --release --manifest-path "{0}" --config "{1}" --target-dir "{2}" -p chatq-overlay -j 4 every_clock_case_says_what_powershell_said' -f (Join-Path $root 'native\overlay\Cargo.toml'), (Join-Path $root 'native\.cargo\config.toml'), (Join-Path $root 'native\overlay\target\live')
                $p = Start-Process -FilePath $cargo.Source -ArgumentList $argl -NoNewWindow -PassThru -RedirectStandardOutput $log -RedirectStandardError $elog
                $null = $p.Handle  # keeps the exit code readable on PS 5.1
                $done = $p.WaitForExit($CargoTimeoutMin * 60 * 1000)
                if (-not $done) {
                    # kill only the tree this script started
                    & taskkill.exe /T /F /PID $p.Id 2>&1 | Out-Null
                    Check $id $false "cargo test every_clock_case_says_what_powershell_said timed out after $CargoTimeoutMin min; killed its own process tree (pid $($p.Id)); log $log"
                } else {
                    $p.WaitForExit()
                    $code = $p.ExitCode
                    $txt = [IO.File]::ReadAllText($log) + [IO.File]::ReadAllText($elog)
                    [IO.File]::WriteAllText($log, $txt, [Text.Encoding]::ASCII)
                    $np = 0; $nf = 0; $nm = 0
                    foreach ($m in [regex]::Matches($txt, 'test result: ok\. (\d+) passed; (\d+) failed')) { $nm++; $np += [int]$m.Groups[1].Value; $nf += [int]$m.Groups[2].Value }
                    Check $id ($code -eq 0 -and $nm -ge 1 -and $np -ge 1 -and $nf -eq 0) "cargo test every_clock_case_says_what_powershell_said (clock::tooltip over every vector incl. the 127 cut): exit $code, passed $np, failed $nf, summed over $nm result lines (log $log)"
                }
            }
        }
        Tier0 $id "no seam exposes the tooltip the overlay sets (CHATQ_NOTRAY adds no icon and nothing is logged); covered by cargo test every_clock_case_says_what_powershell_said; the spike's gate::tray::cut_tip has no test of its own"
        Hand $id 'with 128 units set, hover the tray icon: what Windows shows is eyes only on a real icon, and moot as the port cuts at 127'
    } }

$script:Exe = $Exe
exit (Invoke-LiveScenarios -Script 'overlay-tray' -Scenarios $sc -Only $Only -List:$List)
