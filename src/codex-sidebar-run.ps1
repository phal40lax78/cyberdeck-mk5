# The bridge of a Codex sidebar run: what the watcher starts in codex's place
# for a thread the VS Code Codex sidebar has loaded (Invoke-ChatCodexSidebarRun,
# src/codex-appserver.ps1), as
#   <powershell> -NoProfile -NonInteractive -ExecutionPolicy Bypass -File <this file>
#     -Thread <id> -Rollout <path> -MsgId <the queue item's> -Exe <codex>
#     -ArgLine64 <base64 of the UTF-8 bytes of the headless run's command line>
# with the prompt on stdin (UTF-8). It writes codex exec --json's lines to
# stdout (UTF-8, one flushed line each) and exits as codex does; not taken
# by the sidebar, it runs the headless codex itself and copies its output
# through. Loads the whole script, as native-step.ps1 does; a load that fails
# is exit 3.
#
# With -Cancel it runs no turn: it takes the prompt's queue item back (when
# the sidebar has not) and exits 0. chatqd starts it so after it has killed a
# bridge (a hard kill gives the bridge no code to run); the PowerShell watcher
# does the same in-process (Stop-ChatCodexSidebarRun).
param([string]$Thread, [string]$Rollout, [string]$MsgId, [string]$Exe, [string]$ArgLine64, [switch]$Cancel)
try { . (Join-Path (Split-Path -Parent $PSScriptRoot) 'Chat-Session-Agent-Mk5.ps1') }
catch { exit 3 }
# Bypass was for the load: the run itself is under the user's own policy
Remove-Item -LiteralPath 'env:PSExecutionPolicyPreference' -EA SilentlyContinue
# the tests' waits (the seams file of the native harness, native/SPEC.md 6.5)
if ($env:CHATQ_NATIVE_SEAMS) {
    $seams = try { Get-Content -LiteralPath $env:CHATQ_NATIVE_SEAMS -Raw -Encoding UTF8 | ConvertFrom-Json } catch { $null }
    foreach ($n in 'TakeSec', 'PollSec', 'GoneSec', 'RpcSec') {
        if ($seams -and $seams.PSObject.Properties["codex$n"]) { Set-Variable -Scope Script -Name "ChatCodexSidebar$n" -Value ([double]$seams."codex$n") }
    }
}
if ($Cancel) {
    $h = Get-ChatCodexHomeOf $Rollout
    $null = Remove-ChatCodexQueued -Thread $Thread -MsgId $MsgId -CodexHome $(if ($h) { $h } else { $script:ChatCodexHome })
    exit 0
}
$utf8 = [System.Text.UTF8Encoding]::new($false)
$in = [System.IO.StreamReader]::new([Console]::OpenStandardInput(), $utf8)
$prompt = try { $in.ReadToEnd() } finally { $in.Dispose() }
$out = [Console]::OpenStandardOutput()
exit (Invoke-ChatCodexSidebarRun -Thread $Thread -Rollout $Rollout -MsgId $MsgId -Exe $Exe -ArgLine $utf8.GetString([Convert]::FromBase64String($ArgLine64)) -Prompt $prompt -Emit {
        param($Line)
        $b = $utf8.GetBytes($Line + "`n")
        $out.Write($b, 0, $b.Length)
        $out.Flush()
    })
