<#
Cyberdeck Mk.5 self-test. No Pester, no network, no model: every claude/codex call goes
to tests/fake-agent.ps1. The exit code is the number of failed checks.

    powershell -NoProfile -File tests\run-tests.ps1
    pwsh       -NoProfile -File tests/run-tests.ps1
    ... -Chatqd native\target\release\chatqd.exe
    ... -Overlay native\overlay\target\debug\chatq-overlay.exe
    ... -Cli native\overlay\target\release\chatq-cli.exe

What is left in PowerShell is checked here (the loader, the lazy shell,
install and uninstall, the commands that hand over to chatq-cli, the build's
scripts); the engine is Rust, and so are its tests.

It builds a sandbox in tests/.sandbox - fake Claude and Codex homes whose chats
are generated here with timestamps relative to now, so no fixture ever goes
stale - copies the script and its src/ into it (its data/ follows the script,
so the sandbox gets its own), and dot-sources that copy. -Keep leaves the
sandbox behind. -Chatqd stages that chatqd.exe in the sandbox's bin/, as an
install has it; without it the sandbox has none. -Overlay names a chatq-overlay.exe for
index-sync-exe alone, which copies it to a folder of its own, and
board-scan-exe, which runs it over one of its own; without it each says it
skipped the real exe. -Cli names a chatq-cli.exe, run where it is
(CHATQ_CLI) by the commands it has; without it every check that needs it
says it was skipped. The sandbox and the checks are in
tests/sections/, listed below.

This file is ASCII: Hangul is written as \uXXXX and decoded by U, because
Windows PowerShell 5.1 reads a BOM-less script in the ANSI code page.
#>
param([switch]$Keep, [string]$Chatqd, [string]$Overlay, [string]$Cli)

$ErrorActionPreference = 'Stop'
# Read once, under a name no section uses. A path with no file there ends the
# run here: passed over, it would be a PowerShell run that says it was native.
$suiteChatqd = if ($PSBoundParameters.ContainsKey('Chatqd')) {
    if (-not $Chatqd -or -not (Test-Path -LiteralPath $Chatqd -PathType Leaf)) { throw "-Chatqd: no file at '$Chatqd'" }
    (Resolve-Path -LiteralPath $Chatqd).ProviderPath
} else { $null }
$suiteOverlay = if ($PSBoundParameters.ContainsKey('Overlay')) {
    if (-not $Overlay -or -not (Test-Path -LiteralPath $Overlay -PathType Leaf)) { throw "-Overlay: no file at '$Overlay'" }
    (Resolve-Path -LiteralPath $Overlay).ProviderPath
} else { $null }
$suiteCli = if ($PSBoundParameters.ContainsKey('Cli')) {
    if (-not $Cli -or -not (Test-Path -LiteralPath $Cli -PathType Leaf)) { throw "-Cli: no file at '$Cli'" }
    (Resolve-Path -LiteralPath $Cli).ProviderPath
} else { $null }
# Every section's variables land in this one scope, and Windows PowerShell
# 5.1 holds a scope to 4096 of them unless told otherwise - the suite passed
# that on 2026-10-06. 32768 is the most it takes; pwsh has no such cap.
Set-Variable -Name MaximumVariableCount -Value 32768
# A check reads what a command said through Out-String, which wraps at the
# console's width: in a narrow terminal a line came back cut in two and the
# check's -like failed (auto-continue's, 2026-12-19); a run with no console
# (an agent's shell, CI) never saw it. One width for every run.
$PSDefaultParameterValues['Out-String:Width'] = 4096
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $here
# A sandbox of this run's own: two runs at once - two sessions in one tree -
# shared run/ and wiped each other's (FUTURE_WORK, 2026-10-26). A run that
# was killed leaves its folder; the next run sweeps any whose process is gone.
$sbRoot = Join-Path $here '.sandbox'
$sb = Join-Path $sbRoot "run-$PID"
foreach ($old in @(Get-ChildItem -LiteralPath $sbRoot -Directory -Filter 'run*' -EA SilentlyContinue)) {
    $owner = if ($old.Name -match '^run-(\d+)$') { Get-Process -Id ([int]$Matches[1]) -EA SilentlyContinue } else { $null }
    if (-not $owner -or $owner.Id -eq $PID) { Remove-Item -LiteralPath $old.FullName -Recurse -Force -EA SilentlyContinue }
}
$null = New-Item -ItemType Directory -Path $sb -Force
# chatq-cli for the whole run, and its test guard: a request naming a root or
# a Claude home outside the sandbox ends it. Both are put back at the end.
$suiteCliEnv = $env:CHATQ_CLI, $env:CHATQ_CLI_TEST_ROOT
if ($suiteCli) { $env:CHATQ_CLI = $suiteCli; $env:CHATQ_CLI_TEST_ROOT = $sb }
$utf8 = New-Object System.Text.UTF8Encoding $false

function U([string]$s) { [regex]::Unescape($s) }

$script:Pass = 0
$script:Fail = 0
function Check([string]$Name, [bool]$Ok, $Detail) {
    if ($Ok) { $script:Pass++; Write-Host "  ok    $Name" -ForegroundColor Green }
    else { $script:Fail++; Write-Host "  FAIL  $Name  $Detail" -ForegroundColor Red }
}
function Section([string]$Name) { Write-Host ''; Write-Host "  $Name" -ForegroundColor Cyan }
# A file as a section found it - $null when there was none - and put back
# just so: written again, or removed again. $Text stays untyped: [string]
# would turn none into '' and write an empty file.
function Read-TestFile([string]$Path) { if (Test-Path -LiteralPath $Path) { [System.IO.File]::ReadAllText($Path, $utf8) } else { $null } }
function Restore-TestFile([string]$Path, $Text) { if ($null -ne $Text) { [System.IO.File]::WriteAllText($Path, $Text, $utf8) } else { Remove-Item -LiteralPath $Path -Force -EA SilentlyContinue } }

# What chatq-cli sees of this machine under CHATQ_CLI_TEST_ROOT: the
# processes procs.json lists, a Claude chat's being its registry file and a
# "claude" of that pid. Set-CliProcs takes VS Code's: the pids of its windows
$script:CliClaude = @{}
$script:CliCode = @()
function Save-CliProcs {
    $all = @($script:CliCode | ForEach-Object { @{ pid = $_; name = 'Code' } }) +
    @($script:CliClaude.Keys | ForEach-Object { @{ pid = $_; name = 'claude' } })
    [System.IO.File]::WriteAllText((Join-Path $sb 'procs.json'), (ConvertTo-Json @($all) -Compress), $utf8)
}
function Set-CliCode([int[]]$Pids) { $script:CliCode = @($Pids); Save-CliProcs }
function Set-CliChat([int]$ProcessId, [string]$Sid, [string]$Status = 'idle', [string]$Entrypoint = 'claude-vscode', [string]$Kind = 'interactive') {
    $dir = Join-Path $claudeHome 'sessions'
    $null = New-Item -ItemType Directory -Path $dir -Force
    $o = [ordered]@{ pid = $ProcessId; sessionId = $Sid; status = $Status; kind = $Kind }
    if ($Entrypoint) { $o.entrypoint = $Entrypoint }
    [System.IO.File]::WriteAllText((Join-Path $dir "$ProcessId.json"), ($o | ConvertTo-Json -Compress), $utf8)
    $script:CliClaude[$ProcessId] = $true
    Save-CliProcs
}
function Clear-CliChat {
    foreach ($p in @($script:CliClaude.Keys)) { Remove-Item -LiteralPath (Join-Path $claudeHome "sessions\$p.json") -Force -EA SilentlyContinue }
    $script:CliClaude = @{}
    Save-CliProcs
}

# The real chatqd the sections that run one use: a developer's build, where
# cargo puts it for the host (native\target\release) or, built with
# --target x86_64-pc-windows-msvc as native/stage.ps1's Try build does,
# native\target\x86_64-pc-windows-msvc\release. The first there is the
# answer; with neither, the first path, which the skip messages name.
function Get-RealChatqd {
    $first = Join-Path $root 'native\target\release\chatqd.exe'
    foreach ($p in @($first, (Join-Path $root 'native\target\x86_64-pc-windows-msvc\release\chatqd.exe'))) {
        if (Test-Path -LiteralPath $p) { return $p }
    }
    return $first
}

# A load check runs in an STA Windows PowerShell of its own, and gives back the
# last line it prints. Its script goes in a file, never on the command line:
# -EncodedCommand doubles it as UTF-16 base64 around the sandbox's own paths,
# and from a long enough checkout path that passed the 32,767 characters a
# command line holds, aborting the whole run. The BOM makes 5.1 read it as UTF-8.
# Its stderr is caught as text: under 'Stop' one stray line of it was a
# NativeCommandError that ended the whole run. Now it fails one check, by
# name, and the line it gives back is still its last on stdout.
function Invoke-Sta([string]$Name, [string]$Script) {
    $f = Join-Path $sb "$Name.ps1"
    [IO.File]::WriteAllText($f, $Script, [System.Text.UTF8Encoding]::new($true))
    $eap = $ErrorActionPreference
    try {
        $ErrorActionPreference = 'Continue'
        $o = @(& (Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe') -NoProfile -NonInteractive -STA -ExecutionPolicy Bypass -File $f 2>&1)
        $ErrorActionPreference = $eap
        # an empty line reads as its exception's type name on 5.1, '' on pwsh
        $err = @($o | Where-Object { $_ -is [System.Management.Automation.ErrorRecord] } | ForEach-Object { if ("$_" -in '', 'System.Management.Automation.RemoteException') { '(an empty line)' } else { "$_" } })
        if ($err.Count) { Check "the STA child $Name writes nothing to stderr" $false ($err -join ' | ') }
        return ($o | Where-Object { $_ -isnot [System.Management.Automation.ErrorRecord] } | Select-Object -Last 1)
    }
    finally { $ErrorActionPreference = $eap; Remove-Item -LiteralPath $f -Force -EA SilentlyContinue }
}
# The sandbox, then every section, from tests/sections/ in this order: one
# scope, as the one file had, so a later section uses what an earlier one
# built - the sandbox's chats, the script it loaded, helpers and seams.
$testSections = 'sandbox', 'help', 'native', 'native-step', 'find-delete', 'id-pick', 'no-ask', 'index-sync-exe', 'board-scan-exe', 'job-exe', 'lazy-shell', 'usage', 'archive', 'reload-safety', 'overlay', 'public-split', 'runs', 'deploy', 'versions', 'thin', 'words'
# Each one's time goes out after it, so a slow or hung section shows by name.
$suiteClock = [Diagnostics.Stopwatch]::StartNew()
foreach ($testSection in $testSections) {
    $sectionClock = [Diagnostics.Stopwatch]::StartNew()
    . (Join-Path (Join-Path $here 'sections') "$testSection.ps1")
    Write-Host ("  [{0}: {1:n0} s]" -f $testSection, $sectionClock.Elapsed.TotalSeconds) -ForegroundColor DarkGray
}

Set-Location -LiteralPath $here
Write-Host ''
$color = if ($script:Fail) { 'Red' } else { 'Green' }
Write-Host ("  [all: {0:n0} min]" -f $suiteClock.Elapsed.TotalMinutes) -ForegroundColor DarkGray
Write-Host "  $($script:Pass) passed, $($script:Fail) failed" -ForegroundColor $color
# its own folder only: another run's, or extension-check.js's, may be in use
if (-not $Keep) { Remove-Item -LiteralPath $sb -Recurse -Force -EA SilentlyContinue }
$env:CHATQ_CLI = $suiteCliEnv[0]
$env:CHATQ_CLI_TEST_ROOT = $suiteCliEnv[1]
exit $script:Fail
