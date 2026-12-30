# tests/sections/no-ask.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# A question nobody can answer is a no. Under -NonInteractive the child has a
# console of its own to read keys from, and the shell alone knows not to ask.
# Each case is the real command in a child of this PowerShell, ended by its
# own id if it does not come back. Input at its end is
# native/overlay/cli/tests/id_pick.rs's.
Section 'a question nobody can answer'
# every check here drives chatq-cli
if (-not $suiteCli) { Write-Host '  skip  no-ask: every check runs chatq-cli - no -Cli <exe> given' -ForegroundColor Yellow }
else {

$naSeconds = 45
function Invoke-NaChild([string]$Name, [string]$Command) {
    $script = Join-Path $sb "$Name.ps1"
    $log = Join-Path $sb "$Name.log"
    $quote = { param($s) $s.Replace("'", "''") }
    $text = @"
Set-Location -LiteralPath '$(& $quote $projA)'
. '$(& $quote (Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1'))'
`$(
    "redirected=`$([Console]::IsInputRedirected) vt=`$(`$Host.UI.SupportsVirtualTerminal)"
    $Command
) *>&1 | Out-File -LiteralPath '$(& $quote $log)' -Width 400 -Encoding utf8
"@
    [System.IO.File]::WriteAllText($script, $text, [System.Text.UTF8Encoding]::new($true))
    $how = @{ FilePath = (Get-Process -Id $PID).Path; PassThru = $true; WindowStyle = 'Hidden'
        ArgumentList = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', "`"$script`"") }
    # no redirection: the child keeps a console of its own
    $p = Start-Process @how
    $null = $p.Handle
    $ended = $p.WaitForExit($naSeconds * 1000)
    if (-not $ended) { Stop-Process -Id $p.Id -Force -EA SilentlyContinue; $null = $p.WaitForExit(10000) }
    $said = if (Test-Path -LiteralPath $log) { ([string](Get-Content -LiteralPath $log -Raw -EA SilentlyContinue)) } else { '' }
    $seen = $said
    if ($said.Length -gt 900) { $seen = $said.Substring($said.Length - 900) }
    [pscustomobject]@{ Ended = $ended; Said = $said; Seen = $seen }
}

$naOld = 'fedcb100-0000-4000-8000-000000000001'
$naPart = 'fedcb200-0000-4000-8000-000000000001'
$naTwo = 'fedcb300-0000-4000-8000-000000000001', 'fedcb300-0000-4000-8000-000000000002'
try {
    $path = New-FakeChat $projA $naOld 'Noask idle probe' (40 * 24) @('noask idle')
    $r = Invoke-NaChild 'na-old' "chatarchive 'Noask idle probe' -OlderThan 25 -NoWait"
    Check "chatarchive -OlderThan under -NonInteractive: archives nothing, says ""nothing archived"", and ends" (
        $r.Ended -and (Test-Path -LiteralPath $path) -and $r.Said -like '*nothing archived*') "ended=$($r.Ended) kept=$(Test-Path -LiteralPath $path): $($r.Seen)"
    Remove-Item -LiteralPath $path -Force -EA SilentlyContinue

    $path = New-FakeChat $projA $naPart 'Noask partial title probe' 1 @('noask part')
    $r = Invoke-NaChild 'na-part' "chatrm 'Noask partial' -NoWait"
    Check "chatrm of part of one title under -NonInteractive: no, nothing deleted, and ends" (
        $r.Ended -and (Test-Path -LiteralPath $path) -and $r.Said -like '*nothing deleted*') "ended=$($r.Ended) kept=$(Test-Path -LiteralPath $path): $($r.Seen)"
    Remove-Item -LiteralPath $path -Force -EA SilentlyContinue

    $paths = @($naTwo | ForEach-Object { New-FakeChat $projA $_ "Noask pair $_" 1 @('noask pair') })
    $r = Invoke-NaChild 'na-two' 'chatrm fedcb3 -NoWait'
    $left = @($paths | Where-Object { Test-Path -LiteralPath $_ }).Count
    Check "chatrm with several to pick from under -NonInteractive: none taken, and ends" (
        $r.Ended -and $left -eq 2 -and $r.Said -like '*nothing deleted*') "ended=$($r.Ended) left=$($left): $($r.Seen)"
    # chatclean's ticking list is a third key loop
    $ghost = New-FakeChat $projA $naOld 'Noask ghost probe' 1 @()
    $r = Invoke-NaChild 'na-tick' 'chatclean -Provider claude'
    Check "chatclean's list under -NonInteractive: nothing ticked, and ends" (
        $r.Ended -and (Test-Path -LiteralPath $ghost) -and $r.Said -like '*ghost chats*' -and $r.Said -like '*nothing deleted*') "ended=$($r.Ended): $($r.Seen)"
    Remove-Item -LiteralPath $ghost -Force -EA SilentlyContinue
    Remove-Item -LiteralPath $paths -Force -EA SilentlyContinue
}
finally {
    Get-ChildItem -LiteralPath (Join-Path $claudeHome 'projects') -Recurse -File -Filter 'fedcb?00-*.jsonl' -EA SilentlyContinue | Remove-Item -Force
    $null = chatindex *> $null
}
}
