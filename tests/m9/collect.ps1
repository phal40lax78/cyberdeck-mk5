<#
The overlay's collector in a sandbox of its own:
Invoke-ChatOverlayCollectLoop against the real transcripts, read only,
saving (not -Peek) into the sandbox's own data/, with nothing able to act
on a real chat.

    powershell -NoProfile -ExecutionPolicy Bypass -File tests\m9\collect.ps1 -Root <folder> [-Variant a|b] [-Seconds N | -Passes N]

-Root gets a copy of the script and its src/ in tool/ (made once), whose
data/ follows the script. Its config.json is the safety config and nothing
else: autoContinue and autoContinueCrash off. An empty data root would read
autoContinue as ask (Get-ChatqAutoContinue), and an answer could start a
second watcher running real continues on the user's chats. And the panel's
two hotkeys, -Hotkey and -ConsoleHotkey, none unless given: a real panel
on this data/ with the defaults would take Ctrl+Alt+Shift+O and Q from the user's
own overlay, or find them taken by it. A safety config of an earlier run
with other hotkeys is written over; any other config.json is not.

Stubbed, each call logged to data/seam-calls.log: Request-ChatqWatcher,
Write-ChatReloadAnswer, the outbox's launch (Start-ChatqOutboxSender and
ChatqLiveSendSeam) and a watcher's launch (ChatqSpawn). Seamed: the three
usage fetches (no network, no gh, no codex app-server), the front calls
(CHATQ_NOFRONT), the show and stop calls.

-Variant a loads every part, as CHATQ_ALLPARTS does; b only the parts a
CHATQ_OVERLAY process loads (no overlay-mac).
Every 5 minutes the real compaction, Invoke-ChatOverlayHeapCompact, when
the part that holds it is loaded. -UsageJson: a recorded usage payload
(the endpoint's JSON) for the usage seam; without it, one 5h window.

This file is ASCII, for the reason tests/run-tests.ps1 gives.
#>
param(
    [Parameter(Mandatory)][string]$Root,
    [ValidateSet('a', 'b')][string]$Variant = 'a',
    [int]$IntervalMs = 2000,
    [int]$Passes = 0,
    [int]$Seconds = 0,
    [string]$UsageJson,
    [ValidatePattern('^[A-Za-z0-9+]+$')][string]$Hotkey = 'none',
    [ValidatePattern('^[A-Za-z0-9+]+$')][string]$ConsoleHotkey = 'none'
)

$ErrorActionPreference = 'Stop'
Set-Variable -Name MaximumVariableCount -Value 32768
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$checkout = Split-Path -Parent (Split-Path -Parent $here)
$Root = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Root)
$tool = Join-Path $Root 'tool'
$data = Join-Path $tool 'data'
$utf8 = New-Object System.Text.UTF8Encoding $false
$safety = '{"autoContinue":"off","autoContinueCrash":"off","overlay":{"hotkey":"' + $Hotkey + '","consoleHotkey":"' + $ConsoleHotkey + '","nextHotkey":"none"}}'
# what a safety config of any run looks like, hotkeys and all - before them too
$safetyRx = '^\{"autoContinue":"off","autoContinueCrash":"off"(,"overlay":\{"hotkey":"[A-Za-z0-9+]+","consoleHotkey":"[A-Za-z0-9+]+"(,"nextHotkey":"none")?\})?\}$'

if (-not (Test-Path -LiteralPath (Join-Path $tool 'Chat-Session-Agent-Mk5.ps1'))) {
    $null = New-Item -ItemType Directory -Path $tool -Force
    Copy-Item -LiteralPath (Join-Path $checkout 'Chat-Session-Agent-Mk5.ps1') -Destination $tool
    Copy-Item -LiteralPath (Join-Path $checkout 'src') -Destination $tool -Recurse
}
$null = New-Item -ItemType Directory -Path $data -Force
# A config.json not ours is never run on: it may be a real one, copied in.
$cfgPath = Join-Path $data 'config.json'
if ((Test-Path -LiteralPath $cfgPath) -and [IO.File]::ReadAllText($cfgPath) -cnotmatch $safetyRx) { throw "$cfgPath is not the safety config; not run" }
[IO.File]::WriteAllText($cfgPath, $safety, $utf8)

$env:CHATQ_OVERLAY = '1'
$env:CHATQ_NOFRONT = '1'
# no gh: Copilot's fetch is seamed too, this keeps any other caller off it
$env:CHATQ_GH = Join-Path $here 'no-such-gh.exe'
if ($Variant -eq 'a') { $env:CHATQ_ALLPARTS = '1' } else { Remove-Item 'env:CHATQ_ALLPARTS' -EA SilentlyContinue }
foreach ($n in 'CHATQ_ROLE', 'CHATQ_WATCHER', 'CHATQ_CODE', 'CHATQ_CHATQD', 'CHATQ_ENGINE', 'CHATQ_NATIVE_SEAMS') { Remove-Item "env:$n" -EA SilentlyContinue }
. (Join-Path $tool 'Chat-Session-Agent-Mk5.ps1')
Set-StrictMode -Off
if ($script:ChatqData -ne $data) { throw "the copy's data root is $($script:ChatqData), not $data" }

$seamLog = Join-Path $data 'seam-calls.log'
function Write-M9SeamCall([string]$What) { [IO.File]::AppendAllText($seamLog, (Microsoft.PowerShell.Utility\Get-Date).ToString('o') + " $What`n", $utf8) }
# the stubs: defined after the load, so they win
function Request-ChatqWatcher {
    param([string]$Wake = 'poke')
    Write-M9SeamCall "Request-ChatqWatcher $Wake"
    return [pscustomobject]@{ Alive = $false; Spawned = $false; Respawned = $false; At = (Get-Date) }
}
function Write-ChatReloadAnswer {
    param([int]$HostPid, [string]$Id, [string]$Answer)
    Write-M9SeamCall "Write-ChatReloadAnswer $HostPid $Answer"
}
function Start-ChatqOutboxSender { Write-M9SeamCall 'Start-ChatqOutboxSender'; return $true }
$script:ChatqLiveSendSeam = { param($o) Write-M9SeamCall "ChatqLiveSendSeam $($o.event)" }
$script:ChatqSpawn = { param($l) Write-M9SeamCall 'ChatqSpawn'; $true }
$script:ChatShowSpawnSeam = { param($c) Write-M9SeamCall 'ChatShowSpawnSeam'; $null }
$script:ChatStopSeam = { param($e) Write-M9SeamCall 'ChatStopSeam'; 'gone' }
$script:ChatqToastSeam = { param($t, $x) Write-M9SeamCall 'ChatqToastSeam' }
$script:ChatqNtfySeam = { param($server, $body, $headers) Write-M9SeamCall 'ChatqNtfySeam' }
$script:ChatqDownSeam = { param($m, $u, $h, $b) Write-M9SeamCall 'ChatqDownSeam'; $null }
$script:ChatNoGhostWatch = $true
# usage: no network
$script:M9Usage = if ($UsageJson) { [IO.File]::ReadAllText($UsageJson) } else { $null }
$script:ChatOverlayUsageSeam = {
    if ($script:M9Usage) { @{ Ok = $true; Status = 200; Windows = @(ConvertFrom-ChatqUtilization ($script:M9Usage | ConvertFrom-Json)) } }
    else { @{ Ok = $true; Status = 200; Windows = @([pscustomobject]@{ Label = '5h'; Percent = 10; ResetsAt = (Get-Date).AddHours(3); Severity = 'normal' }) } }
}
$script:ChatOverlayCopilotSeam = { @{ Ok = $false; Status = 0; Why = 'seamed for M9'; Quiet = $true } }
$script:ChatOverlayCodexUsageSeam = { param($h) @{ Ok = $false; Why = 'seamed for M9'; Quiet = $true } }
$script:ChatOverlayAgyUsageSeam = { @{ Ok = $false; Status = 0; Why = 'seamed for M9'; Quiet = $true } }

# the Windows host's context, as Start-ChatOverlayMacHost builds its own
$ctx = New-ChatOverlayContext
$ctx.WantAsk = $true
$ctx.WantAuto = $true
Restore-ChatOverlayUsage $ctx
# the compaction is in overlay-host.ps1, which both variants load
$script:M9Compact = [bool](Get-Command Invoke-ChatOverlayHeapCompact -EA SilentlyContinue)
$script:M9Started = Get-Date
$script:M9CompactAt = $script:M9Started
Write-Output "m9 collect: pid $PID, variant $Variant, root $Root, compaction $($script:M9Compact)"
$why = Invoke-ChatOverlayCollectLoop $ctx -IntervalMs $IntervalMs -MaxCycles $Passes -OnCycle {
    param($snap)
    $now = Get-Date
    if ($script:M9Compact -and ($now - $script:M9CompactAt).TotalMinutes -ge 5) { $null = Invoke-ChatOverlayHeapCompact; $script:M9CompactAt = $now }
    if ($Seconds -gt 0 -and ($now - $script:M9Started).TotalSeconds -ge $Seconds) { return 'seconds' }
    return $null
}
Write-Output "m9 collect: ended ($why) after $($ctx.Cycle) passes"
