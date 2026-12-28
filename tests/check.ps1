<#
The repo's checks from a console, headless: nothing to click, nothing on
screen, the exit code the verdict (TESTING.md "Running the checks").

  powershell -NoProfile -ExecutionPolicy Bypass -File tests\check.ps1 [step ...]

Steps, run in the order given, stopping at the first that fails (its exit
code is the script's; a suite's is its count of failed checks):
  ascii      every .ps1 pure ASCII: a non-ASCII byte breaks Windows
             PowerShell 5.1 on a non-English code page
  extension  node tests/extension-check.js
  reply      node tests/reply-page-check.js
  sw         node tests/sw-check.js: the reply page's service worker
  board      node tests/board-page-check.js
  mac        node tests/overlay-mac-check.js
  cites      node tests/cites-check.js: every citation in the docs and
             the comments still resolves (TESTING.md "Citations")
  byhand     node tests/byhand-check.js: docs/testing-by-hand.md keeps only
             what a person must still do (its "What stays here")
  quick      ascii, extension, reply, sw, board, mac, cites, byhand: CI's fast
             steps, seconds
  package    vsce packs extension/Chat-Session-Agent-Mk5.vsix as test.yml's
             Windows leg does, no exe asked for. Not for upload
  self       tests/run-tests.ps1 under Windows PowerShell 5.1
  self7      the same under PowerShell 7: -Pwsh, else data/pwsh/pwsh.exe
             where a portable copy is unpacked, else pwsh from PATH
  bar        tests/m9/hud-bar-skin.ps1, Character view's bar after a skin
             pick (TESTING.md, "Overlay panel"; Tier 1: a real overlay, cloaked)
  scene      py tests/scene-headless-check.py, Demo mode's headless
             controls, dry (no overlay)
  ci         quick, package, self: test.yml's Windows PowerShell leg
  live-page     node tests/live/page-live.js: the phone page in headless
                Edge, driven over DevTools (Tier 1)
  live-overlay  tests/live/overlay-*.ps1 in turn: cloaked overlays
                (CHATQ_CLOAK, NOFRONT, NOTRAY) on sandboxes under
                data/live, driven by CHATQ_PANEL_DRIVE (Tier 1, tens of
                minutes). Not overlay-real-input.ps1, which takes the real
                mouse and keyboard: run it by itself, the user away
  live-console  tests/live/console-*.ps1: the overlay's console, cloaked,
                driven by CHATQ_CONSOLE_DRIVE (Tier 1, about an hour)
  live-real     tests/live/real-*.ps1 without -Real: their stubbed and
                sandboxed halves only; the real CLIs need -Real by hand
  live-goldens  tests/live/goldens-look.ps1: every golden written fresh
                beside the kept one, the kept ones put back, and a sheet
                to look at in data/live/goldens-look (cargo, minutes)
  live          live-page, live-overlay, live-console, live-goldens
A live step's suite exits with its count of failed checks; its HAND lines
are what TESTING.md still leaves to a person.
No step given is quick.
#>
[CmdletBinding(PositionalBinding = $false)]
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Steps, [string]$Pwsh)
$root = Split-Path $PSScriptRoot
Set-Location -LiteralPath $root
$groups = @{ quick = 'ascii', 'extension', 'reply', 'sw', 'board', 'mac', 'cites', 'byhand'; ci = 'quick', 'package', 'self'; live = 'live-page', 'live-overlay', 'live-console', 'live-goldens' }
# each tests/live suite of a prefix in turn, its kit and smoke left out,
# and the one that takes the real mouse and keyboard (overlay-real-input);
# the sum of their failed checks is the step's exit code
function Invoke-Live([string]$Prefix) {
    $fails = 0
    foreach ($f in Get-ChildItem -LiteralPath tests\live -Filter "$Prefix-*.ps1" | Where-Object { $_.BaseName -notmatch '-(kit|smoke|real-input)$' } | Sort-Object Name) {
        "-- $($f.Name)"
        powershell -NoProfile -ExecutionPolicy Bypass -File $f.FullName
        $fails += $LASTEXITCODE
    }
    $global:LASTEXITCODE = $fails
}
function Expand([string[]]$Names) { foreach ($n in $Names) { if ($groups[$n]) { Expand $groups[$n] } else { $n } } }
if (-not $Steps) { $Steps = 'quick' }
$run = @(Expand $Steps)
foreach ($s in $run) {
    "--- $s"
    switch ($s) {
        'ascii' {
            # the repo's own .ps1, tracked or new; not what runs leave in the
            # ignored data/ (tests/live's sandboxes write .ps1 there)
            $bad = git ls-files -co --exclude-standard -- '*.ps1' | Where-Object { Test-Path -LiteralPath $_ } | Get-Item | Where-Object { [IO.File]::ReadAllText($_.FullName, [Text.Encoding]::GetEncoding(28591)) -match '[^\x00-\x7F]' }
            if ($bad) { $bad.FullName; exit 1 }
            'every .ps1 is ASCII'
        }
        'extension' { node tests/extension-check.js }
        'reply' { node tests/reply-page-check.js }
        'sw' { node tests/sw-check.js }
        'board' { node tests/board-page-check.js }
        'mac' { node tests/overlay-mac-check.js }
        'cites' { node tests/cites-check.js }
        'byhand' { node tests/byhand-check.js }
        'package' {
            Push-Location extension
            try { npx.cmd --yes '@vscode/vsce@3' package --out Chat-Session-Agent-Mk5.vsix } finally { Pop-Location }
        }
        'self' { powershell -NoProfile -ExecutionPolicy Bypass -File tests\run-tests.ps1 }
        'self7' {
            $p = $Pwsh
            if (-not $p) { $p = 'data\pwsh\pwsh.exe'; if (-not (Test-Path -LiteralPath $p)) { $p = 'pwsh' } }
            & $p -NoProfile -ExecutionPolicy Bypass -File tests\run-tests.ps1
        }
        'bar' { powershell -NoProfile -ExecutionPolicy Bypass -File tests\m9\hud-bar-skin.ps1 }
        'scene' { py -I -X utf8 tests/scene-headless-check.py }
        'live-page' { node tests/live/page-live.js }
        'live-overlay' { Invoke-Live overlay }
        'live-console' { Invoke-Live console }
        'live-real' { Invoke-Live real }
        'live-goldens' { powershell -NoProfile -ExecutionPolicy Bypass -File tests\live\goldens-look.ps1 }
        default { "no step '$s': ascii extension reply sw board mac cites byhand quick package self self7 bar scene ci live-page live-overlay live-console live-real live-goldens live"; exit 1 }
    }
    if ($LASTEXITCODE) { "--- $s failed ($LASTEXITCODE)"; exit $LASTEXITCODE }
}
"--- passed: $($run -join ' ')"
