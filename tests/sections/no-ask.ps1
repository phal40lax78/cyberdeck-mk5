# tests/sections/no-ask.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# A question nobody can answer is a no. Each case is the real command in a
# child of this PowerShell, ended by its own id if it does not come back: a
# failed Read-Host used to fall through to the next statement - the archive
# of chatarchive -OlderThan, or the key picker, which then spun.
Section 'a question nobody can answer'
# every check here drives chatq-cli
if (-not $suiteCli) { Write-Host '  skip  no-ask: every check runs chatq-cli - no -Cli <exe> given' -ForegroundColor Yellow }
else {

$naSeconds = 45
function Invoke-NaChild([string]$Name, [string]$Command, [string[]]$Switches = @(), [switch]$EmptyInput) {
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
        ArgumentList = @('-NoProfile') + $Switches + @('-ExecutionPolicy', 'Bypass', '-File', "`"$script`"") }
    # no redirection at all leaves the child a console of its own to read keys
    # from; -EmptyInput gives it a file already at its end instead
    if ($EmptyInput) {
        $none = Join-Path $sb "$Name.in"
        [System.IO.File]::WriteAllText($none, '', $utf8)
        $how.Remove('WindowStyle')
        $how.NoNewWindow = $true
        $how.RedirectStandardInput = $none
        $how.RedirectStandardOutput = Join-Path $sb "$Name.out"
        $how.RedirectStandardError = Join-Path $sb "$Name.err"
    }
    $p = Start-Process @how
    $null = $p.Handle
    $ended = $p.WaitForExit($naSeconds * 1000)
    if (-not $ended) { Stop-Process -Id $p.Id -Force -EA SilentlyContinue; $null = $p.WaitForExit(10000) }
    $said = if (Test-Path -LiteralPath $log) { ([string](Get-Content -LiteralPath $log -Raw -EA SilentlyContinue)) } else { '' }
    $seen = $said
    if ($said.Length -gt 900) { $seen = $said.Substring($said.Length - 900) }
    [pscustomobject]@{ Ended = $ended; Said = $said; Seen = $seen }
}
$naKinds = @(
    @{ Key = 'noni'; As = 'under -NonInteractive'; Switches = @('-NonInteractive'); EmptyInput = $false }
    @{ Key = 'eof'; As = 'with input at its end'; Switches = @(); EmptyInput = $true }
    @{ Key = 'both'; As = 'with both'; Switches = @('-NonInteractive'); EmptyInput = $true }
)

$naOld = 'fedcb100-0000-4000-8000-000000000001'
$naPart = 'fedcb200-0000-4000-8000-000000000001'
$naTwo = 'fedcb300-0000-4000-8000-000000000001', 'fedcb300-0000-4000-8000-000000000002'
try {
    foreach ($k in $naKinds) {
        $path = New-FakeChat $projA $naOld 'Noask idle probe' (40 * 24) @('noask idle')
        $r = Invoke-NaChild "na-old-$($k.Key)" "chatarchive 'Noask idle probe' -OlderThan 25 -NoWait" $k.Switches -EmptyInput:$k.EmptyInput
        Check "chatarchive -OlderThan $($k.As): archives nothing, says ""nothing archived"", and ends" (
            $r.Ended -and (Test-Path -LiteralPath $path) -and $r.Said -like '*nothing archived*') "ended=$($r.Ended) kept=$(Test-Path -LiteralPath $path): $($r.Seen)"
        Remove-Item -LiteralPath $path -Force -EA SilentlyContinue

        $path = New-FakeChat $projA $naPart 'Noask partial title probe' 1 @('noask part')
        $r = Invoke-NaChild "na-part-$($k.Key)" "chatrm 'Noask partial' -NoWait" $k.Switches -EmptyInput:$k.EmptyInput
        Check "chatrm of part of one title $($k.As): no, nothing deleted, and ends" (
            $r.Ended -and (Test-Path -LiteralPath $path) -and $r.Said -like '*nothing deleted*') "ended=$($r.Ended) kept=$(Test-Path -LiteralPath $path): $($r.Seen)"
        Remove-Item -LiteralPath $path -Force -EA SilentlyContinue

        $paths = @($naTwo | ForEach-Object { New-FakeChat $projA $_ "Noask pair $_" 1 @('noask pair') })
        $r = Invoke-NaChild "na-two-$($k.Key)" 'chatrm fedcb3 -NoWait' $k.Switches -EmptyInput:$k.EmptyInput
        $left = @($paths | Where-Object { Test-Path -LiteralPath $_ }).Count
        Check "chatrm with several to pick from $($k.As): none taken, and ends" (
            $r.Ended -and $left -eq 2 -and $r.Said -like '*nothing deleted*') "ended=$($r.Ended) left=$($left): $($r.Seen)"
        # chatclean's ticking list is a third key loop
        $ghost = New-FakeChat $projA $naOld 'Noask ghost probe' 1 @()
        $r = Invoke-NaChild "na-tick-$($k.Key)" 'chatclean -Provider claude' $k.Switches -EmptyInput:$k.EmptyInput
        Check "chatclean's list $($k.As): nothing ticked, and ends" (
            $r.Ended -and (Test-Path -LiteralPath $ghost) -and $r.Said -like '*ghost chats*' -and $r.Said -like '*nothing deleted*') "ended=$($r.Ended): $($r.Seen)"
        Remove-Item -LiteralPath $ghost -Force -EA SilentlyContinue
        Remove-Item -LiteralPath $paths -Force -EA SilentlyContinue
    }
}
finally {
    Get-ChildItem -LiteralPath (Join-Path $claudeHome 'projects') -Recurse -File -Filter 'fedcb?00-*.jsonl' -EA SilentlyContinue | Remove-Item -Force
    $null = chatindex *> $null
}
}
