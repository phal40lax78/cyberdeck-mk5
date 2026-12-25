<#
chatinstall and chatuninstall typed into Windows PowerShell 5.1 and
PowerShell 7 for real, each in a fresh process (TESTING.md "Installing,
setup and maintenance"). A copy of the tool goes into
tests/.sandbox/uninstall-editions/ with a Documents folder of its own -
WindowsPowerShell\ and PowerShell\,
as Get-ChatUninstallProfiles finds them beside $PROFILE - and its own
Claude and Codex homes, so the real profiles, data/ and Claude plugins are
never touched. Checks: a chatuninstall in either edition takes the line
out of both profiles, each backed up, the rest kept; one with no line
anywhere says so and makes no file; the extension's -All -ByExtension
-Preflight leaves both profiles and the folder; chatinstall in each edition
and then chatuninstall in one clears both; VS Code's PowerShell host
profile is cleared with both console ones; -All's refusal (and -Force) for
an import's backups and for the chat history mirror. Windows only. -Pwsh names
PowerShell 7 (default: data/pwsh/pwsh.exe, else pwsh on the PATH). The exit
code is the number of failed checks.
#>
param([string]$Pwsh)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not $Pwsh) {
    $Pwsh = Join-Path $root 'data\pwsh\pwsh.exe'
    if (-not (Test-Path -LiteralPath $Pwsh)) { $Pwsh = (Get-Command pwsh -EA Stop).Source }
}
$sb = Join-Path $root 'tests\.sandbox\uninstall-editions'
if (Test-Path -LiteralPath $sb) { Remove-Item -LiteralPath $sb -Recurse -Force }
$tool = Join-Path $sb 'tool'
$null = New-Item -ItemType Directory -Path $tool, (Join-Path $sb 'claude'), (Join-Path $sb 'codex') -Force
Copy-Item -LiteralPath (Join-Path $root 'Chat-Session-Agent-Mk5.ps1') -Destination $tool
Copy-Item -LiteralPath (Join-Path $root 'src') -Destination $tool -Recurse
$loader = Join-Path $tool 'Chat-Session-Agent-Mk5.ps1'
$script:ld = $loader
$docs = Join-Path $sb 'Documents'
$win = Join-Path $docs 'WindowsPowerShell\Microsoft.PowerShell_profile.ps1'
$core = Join-Path $docs 'PowerShell\Microsoft.PowerShell_profile.ps1'
$vsc = Join-Path $docs 'PowerShell\Microsoft.VSCode_profile.ps1'
foreach ($f in $win, $core) { $null = New-Item -ItemType Directory -Path (Split-Path $f -Parent) -Force }
$line = ". `"$loader`""
$exes = @{ '5.1' = (Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'); '7' = $Pwsh }

function Put($f, [string[]]$lines) {
    Remove-Item -LiteralPath "$f.bak" -Force -EA SilentlyContinue
    if ($null -eq $lines) { Remove-Item -LiteralPath $f -Force -EA SilentlyContinue; return }
    [System.IO.File]::WriteAllLines($f, $lines)
}
function Lines($f) { if (Test-Path -LiteralPath $f) { (@(Get-Content -LiteralPath $f) -join ' | ') } else { '<no file>' } }
function Run($ed, $prof, $cmd) {
    # CHATQ_OVERLAY, as the extension's own runs: no key bindings, no
    # watches, no overlay started by the load
    $env:CHATQ_OVERLAY = '1'; $env:CLAUDE_CONFIG_DIR = (Join-Path $sb 'claude'); $env:CODEX_HOME = (Join-Path $sb 'codex'); $env:GEMINI_CLI_HOME = (Join-Path $sb 'gemini-cli')
    $s = "Set-Variable -Name PROFILE -Value '$prof' -Scope Global; . '$script:ld'; $cmd *>&1 | Out-String -Width 200"
    return ((& $exes[$ed] -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command $s 2>&1 | Out-String).Trim())
}
$script:fail = 0
function Check($name, [bool]$ok, $detail) {
    if ($ok) { Write-Host "  ok    $name" }
    else { $script:fail++; Write-Host "  FAIL  $name" -ForegroundColor Red; Write-Host "        $($detail -replace "`n", "`n        ")" -ForegroundColor DarkGray }
}

foreach ($ed in '5.1', '7') {
    $own = if ($ed -eq '5.1') { $win } else { $core }
    $other = if ($ed -eq '5.1') { $core } else { $win }

    Put $win @('Set-Alias a b', $line); Put $core @($line, 'Set-Alias c d')
    $o = Run $ed $own 'chatuninstall'
    Check "[$ed] both profiles carry the line: both cleared, a .bak each, both named" (
        (Lines $win) -eq 'Set-Alias a b' -and (Lines $core) -eq 'Set-Alias c d' -and
        (Test-Path -LiteralPath "$win.bak") -and (Test-Path -LiteralPath "$core.bak") -and
        $o.Contains($win) -and $o.Contains($core) -and $o -notmatch 'nothing in the profile') $o

    Put $own @('Set-Alias a b'); Put $other @($line)
    $o = Run $ed $own 'chatuninstall'
    Check "[$ed] only the other edition's profile has it: that one cleared, its own left with no .bak" (
        (Lines $own) -eq 'Set-Alias a b' -and (Lines $other) -eq '' -and
        -not (Test-Path -LiteralPath "$own.bak") -and (Test-Path -LiteralPath "$other.bak") -and $o.Contains($other)) $o

    Put $own @('Set-Alias a b'); Put $other $null
    $o = Run $ed $own 'chatuninstall'
    Check "[$ed] no line anywhere, the other's file missing: nothing to remove, no file made" (
        $o -match 'nothing in the profile to remove' -and -not (Test-Path -LiteralPath $other) -and (Lines $own) -eq 'Set-Alias a b') $o

    Put $win @($line); Put $core @($line)
    $o = Run $ed $own 'chatuninstall -All -ByExtension -Preflight'
    Check "[$ed] -All -ByExtension -Preflight: preflight ok, no question hook removed, both profiles and the folder kept" (
        $o -match '(?m)^preflight ok\s*$' -and $o -notmatch 'removed the question hook' -and
        (Lines $win) -eq $line -and (Lines $core) -eq $line -and (Test-Path -LiteralPath $loader)) $o

    # an import's backups (Maintenance, data/backups/import-<stamp>/) are what
    # Undo import needs: -All refuses while one exists, -Preflight the same
    $bk = Join-Path $tool 'data\backups\import-20261211-101500'
    $null = New-Item -ItemType Directory -Path $bk -Force
    $o = Run $ed $own 'chatuninstall -All -ByExtension'
    Check "[$ed] -All with an import backup: refused, naming it, nothing deleted" (
        $o -match '1 import backup is in data/backups/' -and (Test-Path -LiteralPath $bk) -and (Test-Path -LiteralPath $loader) -and (Lines $win) -eq $line) $o
    $o = Run $ed $own 'chatuninstall -All -ByExtension -Preflight'
    Check "[$ed] -All -Preflight with an import backup: refused the same, no 'preflight ok'" (
        $o -match '1 import backup is in data/backups/' -and $o -notmatch 'preflight ok' -and (Test-Path -LiteralPath $loader)) $o
    $o = Run $ed $own 'chatuninstall'
    Check "[$ed] a plain chatuninstall is not held back by it" (
        $o -notmatch 'import backup' -and (Test-Path -LiteralPath $bk) -and (Test-Path -LiteralPath $loader)) $o
    Remove-Item -LiteralPath (Join-Path $tool 'data') -Recurse -Force

    # the chat history mirror (data/backups/history/, Maintenance's Back up
    # now) is the only copy of a chat Claude has since deleted: the same
    # refusal, counted in transcripts - not its manifest or its lock
    $hist = Join-Path $tool 'data\backups\history'
    $null = New-Item -ItemType Directory -Path (Join-Path $hist 'claude\projects\c---app') -Force
    Set-Content -LiteralPath (Join-Path $hist 'backup.json') -Value '{"format":1,"chats":[]}'
    Set-Content -LiteralPath (Join-Path $hist '.backup.lock') -Value ''
    $o = Run $ed $own 'chatuninstall -All -ByExtension -Preflight'
    Check "[$ed] -All -Preflight with a chat history mirror holding no transcript: not held back" (
        $o -match '(?m)^preflight ok\s*$' -and $o -notmatch 'chat backup') $o
    # a mirror with no transcript but a memory file in it is not empty: the
    # same refusal (spec 8.4: any file, but not the manifest or the lock)
    $mem = Join-Path $hist 'claude\projects\c---app\memory\MEMORY.md'
    $null = New-Item -ItemType Directory -Path (Split-Path $mem) -Force
    Set-Content -LiteralPath $mem -Value 'm'
    $o = Run $ed $own 'chatuninstall -All -ByExtension'
    Check "[$ed] -All with a chat history mirror holding only a memory file: refused, nothing deleted" (
        $o -match '1 chat history backup with no transcript in it is in data/backups/' -and $o -match 'move them out' -and
        (Test-Path -LiteralPath $mem) -and (Test-Path -LiteralPath $loader)) $o
    Remove-Item -LiteralPath (Split-Path $mem) -Recurse -Force
    foreach ($n in 'a', 'b') { Set-Content -LiteralPath (Join-Path $hist "claude\projects\c---app\$n.jsonl") -Value '{"a":1}' }
    $o = Run $ed $own 'chatuninstall -All -ByExtension'
    Check "[$ed] -All with a chat history mirror: refused, counting its chats, nothing deleted" (
        $o -match '2 chat backups are in data/backups/' -and $o -match 'move them out' -and $o -notmatch 'import backup' -and
        (Test-Path -LiteralPath $hist) -and (Test-Path -LiteralPath $loader)) $o
    $o = Run $ed $own 'chatuninstall -All -ByExtension -Preflight'
    Check "[$ed] -All -Preflight with a chat history mirror: refused the same, no 'preflight ok'" (
        $o -match '2 chat backups are in data/backups/' -and $o -notmatch 'preflight ok' -and (Test-Path -LiteralPath $loader)) $o
    $null = New-Item -ItemType Directory -Path (Join-Path $tool 'data\backups\import-20261211-101500') -Force
    $o = Run $ed $own 'chatuninstall -All -ByExtension'
    Check "[$ed] -All with a chat history mirror and an import backup: one line counts both" (
        $o -match '2 chat backups and 1 import backup are in data/backups/' -and (Test-Path -LiteralPath $hist)) $o
    $o = Run $ed $own 'chatuninstall'
    Check "[$ed] a plain chatuninstall is not held back by the mirror" (
        $o -notmatch 'chat backup' -and (Test-Path -LiteralPath $hist) -and (Test-Path -LiteralPath $loader)) $o
    Remove-Item -LiteralPath (Join-Path $tool 'data') -Recurse -Force

    # -Force deletes them with the rest: on a second copy, the folder goes
    $tool2 = Join-Path $sb "tool-force-$ed"
    Copy-Item -LiteralPath $tool -Destination $tool2 -Recurse
    $null = New-Item -ItemType Directory -Path (Join-Path $tool2 'data\backups\import-20261211-101500') -Force
    $script:ld = Join-Path $tool2 'Chat-Session-Agent-Mk5.ps1'
    Put $win @($line); Put $core @($line)
    $o = Run $ed $own 'chatuninstall -All -Force -ByExtension'
    $script:ld = $loader
    Check "[$ed] -All -Force with an import backup: the folder and the backups deleted" (
        -not (Test-Path -LiteralPath $tool2) -and $o -match 'deleted') $o

    # and the mirror goes the same way
    $tool3 = Join-Path $sb "tool-force-hist-$ed"
    Copy-Item -LiteralPath $tool -Destination $tool3 -Recurse
    $null = New-Item -ItemType Directory -Path (Join-Path $tool3 'data\backups\history\claude\projects\c---app') -Force
    Set-Content -LiteralPath (Join-Path $tool3 'data\backups\history\claude\projects\c---app\a.jsonl') -Value '{"a":1}'
    $script:ld = Join-Path $tool3 'Chat-Session-Agent-Mk5.ps1'
    Put $win @($line); Put $core @($line)
    $o = Run $ed $own 'chatuninstall -All -Force -ByExtension'
    $script:ld = $loader
    Check "[$ed] -All -Force with a chat history mirror: the folder and the mirror deleted" (
        -not (Test-Path -LiteralPath $tool3) -and $o -match 'deleted') $o
}

Put $win @('Set-Alias a b'); Put $core $null
$i1 = Run '5.1' $win 'chatinstall -NoRestart'
$i2 = Run '7' $core 'chatinstall -NoRestart'
$both = (Lines $win) -like "*$loader*" -and (Lines $core) -like "*$loader*"
$o = Run '5.1' $win 'chatuninstall'
Check '[5.1, 7, 5.1] chatinstall in each edition, then chatuninstall in 5.1 clears both' (
    $both -and (Lines $win) -eq 'Set-Alias a b' -and (Lines $core) -eq '') "$i1`n---`n$i2`n---`n$o"

Put $win @($line); Put $core @($line); Put $vsc @('Set-Alias v w', $line)
$o = Run '7' $vsc 'chatuninstall'
Check '[7, VS Code host profile] its own profile and both console profiles cleared' (
    (Lines $vsc) -eq 'Set-Alias v w' -and (Lines $win) -eq '' -and (Lines $core) -eq '') $o

Check 'a plain chatuninstall keeps the tool folder' (Test-Path -LiteralPath $loader) ''
Write-Host "  $script:fail failed"
exit $script:fail
