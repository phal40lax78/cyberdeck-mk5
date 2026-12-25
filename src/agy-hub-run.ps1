# The bridge of a hub run: what the watcher starts in agy's place for a chat of
# the Antigravity sidebar's store while its hub runs (src/agyhub.ps1,
# Invoke-ChatAgyHubRun), as
#   <powershell> -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <this file>
#     -AgyHome <home> -Port <the hub's> -Id <the chat's>
# with the prompt on stdin (UTF-8). It writes agy's stream-json lines to stdout
# (UTF-8, one flushed line each) and exits as agy does. Not a part of the
# script: it loads agyhub.ps1 alone.
#
# With -Cancel it runs no turn: it sends the hub the cancel of the chat's turn and
# exits 0. chatqd starts it so after it has killed a bridge (a hard kill gives the
# bridge no code to run); the PowerShell watcher does the same in-process.
param([string]$AgyHome, [int]$Port, [string]$Id, [switch]$Cancel)
# Bypass was for the load, as native-step.ps1's
Remove-Item -LiteralPath 'env:PSExecutionPolicyPreference' -EA SilentlyContinue
. (Join-Path $PSScriptRoot 'agyhub.ps1')
if ($Cancel) { $null = Invoke-ChatAgyHubCancel -AgyHome $AgyHome -Port $Port -Id $Id; exit 0 }
$utf8 = [System.Text.UTF8Encoding]::new($false)
$in = [System.IO.StreamReader]::new([Console]::OpenStandardInput(), $utf8)
$prompt = try { $in.ReadToEnd() } finally { $in.Dispose() }
$out = [Console]::OpenStandardOutput()
exit (Invoke-ChatAgyHubRun -AgyHome $AgyHome -Port $Port -Id $Id -Prompt $prompt -Emit {
        param($Line)
        $b = $utf8.GetBytes($Line + "`n")
        $out.Write($b, 0, $b.Length)
        $out.Flush()
    })
