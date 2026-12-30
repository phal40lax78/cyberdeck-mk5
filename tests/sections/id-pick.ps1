# tests/sections/id-pick.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# Part of an id that several chats hold asks which, as a title does: here the
# answer typed into a pseudo-console. With no console the picker takes none:
# native/overlay/cli/tests/id_pick.rs.
Section 'part of an id'
# every check here drives chatq-cli
if (-not $suiteCli) { Write-Host '  skip  id pick: every check runs chatq-cli - no -Cli <exe> given' -ForegroundColor Yellow }
else {

. (Join-Path $here 'pty.ps1')
function Invoke-IdTake([string]$Cmd, [object[]]$Ids, [string]$Answer = '') {
    if (-not $Answer) {
        $said = (& $Cmd @Ids -NoWait *>&1 | Out-String)
        $script:IdAsked = [regex]::Matches($said, 'which one\? not asked').Count
        return $said
    }
    $how = @(Get-ChatCliArgs (ConvertTo-ChatCliRequest $Cmd @{ Target = [string[]]$Ids; NoWait = [switch]$true }))
    $pty = [ChatqTestPty]::new("`"$suiteCli`" $($how[0]) `"$($how[1])`"", $sb)
    try {
        $script:IdAsked = [int]$pty.WaitFor('1/2', 15000)
        if ($Answer -eq '2') { $pty.Send("$([char]27)[B") }
        $pty.Send("`r")
        $null = $pty.Exit(30000)
        return $pty.Text
    }
    finally { $pty.Dispose() }
}
function New-IdClaude([string]$Id, [string]$Proj = $projA) { New-FakeChat $Proj $Id "Id pick $Id" 1 @("id pick $Id") }
function New-IdCodex([string]$Id) {
    $path = Join-Path $codexHome "sessions\2026\09\20\rollout-2026-09-20T10-00-00-$Id.jsonl"
    $lines = @(
        ([ordered]@{ timestamp = $now.AddHours(-1).ToString('o'); type = 'session_meta'; payload = [ordered]@{ id = $Id; cwd = $projA } } | ConvertTo-Json -Compress -Depth 6)
        ([ordered]@{ timestamp = $now.AddHours(-1).ToString('o'); type = 'response_item'; payload = [ordered]@{ type = 'message'; role = 'user'; content = @([ordered]@{ type = 'input_text'; text = "id pick $Id" }) } } | ConvertTo-Json -Compress -Depth 6)
    )
    [System.IO.File]::WriteAllText($path, ($lines -join "`n") + "`n", $utf8)
    # not one written a moment ago, which a delete keeps
    [System.IO.File]::SetLastWriteTimeUtc($path, [datetime]::UtcNow.AddHours(-1))
    return $path
}
function Get-IdLeft([string[]]$Paths) { @($Paths | Where-Object { Test-Path -LiteralPath $_ }).Count }

try {
    $ipA = 'abcde100-0000-4000-8000-000000000001'
    $ipB = 'abcde100-0000-4000-8000-000000000002'
    $ipPair = @((New-IdClaude $ipA), (New-IdClaude $ipB))
    $ipOut = Invoke-IdTake chatrm 'abcde1' '1'
    Check 'picking one of the two deletes that one alone' ((Get-IdLeft $ipPair) -eq 1 -and $script:IdAsked -eq 1) "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"

    # one chat of each of two providers
    $ipX = 'abcde200-0000-4000-8000-000000000001'
    $ipY = 'abcde200-0000-7000-8000-000000000002'
    $ipPair = @((New-IdClaude $ipX), (New-IdCodex $ipY))
    $ipOut = Invoke-IdTake chatrm 'abcde2' '2'
    Check 'part of a Claude chat''s id and a Codex one''s: the one picked goes alone' ((Get-IdLeft $ipPair) -eq 1 -and $script:IdAsked -eq 1) "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"
    Remove-Item -LiteralPath $ipPair -Force -EA SilentlyContinue

    # the sandbox's killed Antigravity chat is left out on purpose, not unread
    $ipOne = New-IdClaude '00000000-0000-4000-8000-dddddddddd04'
    $ipOut = Invoke-IdTake chatrm 'dddddddd04'
    Check 'an Antigravity chat hidden as killed does not count: the one other goes, unasked' (
        (Test-Path -LiteralPath $agPathK) -and -not (Test-Path -LiteralPath $ipOne) -and
        $script:IdAsked -eq 0 -and $ipOut -notlike '*cannot read*') "asked $($script:IdAsked): $ipOut"
    Remove-Item -LiteralPath $ipOne -Force -EA SilentlyContinue

    # chatarchive, the same
    $ipF = 'abcde700-0000-4000-8000-000000000001'
    $ipG = 'abcde700-0000-4000-8000-000000000002'
    $ipPair = @((New-IdClaude $ipF), (New-IdClaude $ipG))
    $ipOut = Invoke-IdTake chatarchive 'abcde7' '1'
    Check 'chatarchive: one picked is archived alone' ((Get-IdLeft $ipPair) -eq 1 -and $script:IdAsked -eq 1) "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"
}
finally {
    Get-ChildItem -LiteralPath (Join-Path $claudeHome 'projects'), (Join-Path $codexHome 'sessions') -Recurse -File -Filter '*abcde?00-*.jsonl' -EA SilentlyContinue | Remove-Item -Force
    $null = chatindex *> $null
}
}
