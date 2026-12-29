# tests/sections/id-pick.ps1: dot-sourced by tests/run-tests.ps1 in its turn,
# never on its own - it uses what the runner and the sections before it set.

# Part of an id that several chats hold asks which, as a title does: chatrm and
# chatarchive used to take every one of them. The picker is chatq-cli's: with
# no console it lists and takes none; an answer is typed into a pseudo-console.
Section 'part of an id'
# every check here drives chatq-cli
if (-not $suiteCli) { Write-Host '  skip  id pick: every check runs chatq-cli - no -Cli <exe> given' -ForegroundColor Yellow }
else {

. (Join-Path $here 'pty.ps1')
function Invoke-IdTake([string]$Cmd, [object[]]$Ids, [string]$Answer = '', [switch]$Force) {
    if (-not $Answer) {
        $said = (& $Cmd @Ids -Force:$Force -NoWait *>&1 | Out-String)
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
    $ipOut = Invoke-IdTake chatrm 'abcde1'
    Check 'chatrm of part of two chats'' id, nothing picked: asked once, both kept, "nothing deleted"' (
        (Get-IdLeft $ipPair) -eq 2 -and $script:IdAsked -eq 1 -and $ipOut -like '*nothing deleted*') "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"

    # no input at all, in a child of this PowerShell: the real Read-Host
    $ipPair = @((New-IdClaude $ipA), (New-IdClaude $ipB))
    $ipExe = (Get-Process -Id $PID).Path
    $ipCmd = ". '$((Join-Path $sb 'tool\Chat-Session-Agent-Mk5.ps1').Replace("'", "''"))'; chatrm abcde1 -NoWait"
    $ipEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $ipEmpty = ('' | & $ipExe -NoProfile -ExecutionPolicy Bypass -Command $ipCmd 2>&1 | Out-String)
        $ipNone = ('' | & $ipExe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command $ipCmd 2>&1 | Out-String)
    }
    finally { $ErrorActionPreference = $ipEap }
    Check 'with empty input, and under -NonInteractive, chatrm of part of an id deletes nothing' (
        (Get-IdLeft $ipPair) -eq 2 -and $ipEmpty -like '*nothing deleted*' -and $ipNone -like '*nothing deleted*') "$(Get-IdLeft $ipPair) left: $ipEmpty | $ipNone"

    $ipPair = @((New-IdClaude $ipA), (New-IdClaude $ipB))
    $ipOut = Invoke-IdTake chatrm 'abcde1' '1'
    Check 'picking one of the two deletes that one alone' ((Get-IdLeft $ipPair) -eq 1 -and $script:IdAsked -eq 1) "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"

    $ipPair = @((New-IdClaude $ipA), (New-IdClaude $ipB))
    $ipOut = Invoke-IdTake chatrm 'abcde1' -Force
    Check 'chatrm -Force of part of an id takes both, unasked' ((Get-IdLeft $ipPair) -eq 0 -and $script:IdAsked -eq 0) "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"

    # one chat of each of two providers
    $ipX = 'abcde200-0000-4000-8000-000000000001'
    $ipY = 'abcde200-0000-7000-8000-000000000002'
    $ipPair = @((New-IdClaude $ipX), (New-IdCodex $ipY))
    $ipOut = Invoke-IdTake chatrm 'abcde2'
    Check 'part of a Claude chat''s id and a Codex one''s: nothing picked keeps both' (
        (Get-IdLeft $ipPair) -eq 2 -and $script:IdAsked -eq 1) "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"
    $ipPair = @((New-IdClaude $ipX), (New-IdCodex $ipY))
    $ipOut = Invoke-IdTake chatrm 'abcde2' '2'
    Check 'and one picked goes alone' ((Get-IdLeft $ipPair) -eq 1 -and $script:IdAsked -eq 1) "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"
    Remove-Item -LiteralPath $ipPair -Force -EA SilentlyContinue

    $ipOne = New-IdClaude 'abcde300-0000-4000-8000-000000000001'
    $ipOut = Invoke-IdTake chatrm 'abcde3'
    Check 'part of one chat''s id deletes it, unasked' (-not (Test-Path -LiteralPath $ipOne) -and $script:IdAsked -eq 0) "asked $($script:IdAsked): $ipOut"

    $ipW = 'abcde400-0000-4000-8000-000000000001'
    $ipPair = @((New-IdClaude $ipW), (New-IdClaude 'abcde400-0000-4000-8000-000000000002'))
    $ipOut = Invoke-IdTake chatrm $ipW
    Check 'a whole id deletes its chat, unasked' (-not (Test-Path -LiteralPath $ipPair[0]) -and (Test-Path -LiteralPath $ipPair[1]) -and $script:IdAsked -eq 0) "asked $($script:IdAsked): $ipOut"
    Remove-Item -LiteralPath $ipPair[1] -Force -EA SilentlyContinue

    $ipD = 'abcde500-0000-4000-8000-000000000001'
    $ipPair = @((New-IdClaude $ipD), (New-IdClaude $ipD $projM))
    $ipOut = Invoke-IdTake chatrm $ipD
    Check 'a whole id in two project folders is one chat: both files go, unasked' ((Get-IdLeft $ipPair) -eq 0 -and $script:IdAsked -eq 0) "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"
    $ipPair = @((New-IdClaude $ipD), (New-IdClaude $ipD $projM))
    $ipOut = Invoke-IdTake chatrm 'abcde5'
    Check 'and part of that id is still one chat' ((Get-IdLeft $ipPair) -eq 0 -and $script:IdAsked -eq 0) "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"

    $ipOut = Invoke-IdTake chatrm 'abcde9'
    Check 'part of no chat''s id: the warning, unasked' ($ipOut -like '*no transcript for abcde9*' -and $script:IdAsked -eq 0) $ipOut

    # several targets: each against the chats as they were, none taken twice
    $ipE = 'abcde600-0000-4000-8000-000000000001'
    $ipPair = @((New-IdClaude $ipE), (New-IdClaude 'abcde600-0000-4000-8000-000000000002'))
    $script:IdRows = @()
    $ipOut = Invoke-IdTake chatrm $ipE, 'abcde6' ''
    Check 'a whole id then part of it and another''s: the whole one goes, the other is still asked about and kept' (
        -not (Test-Path -LiteralPath $ipPair[0]) -and (Test-Path -LiteralPath $ipPair[1]) -and $script:IdAsked -eq 1 -and
        $ipOut -notlike '*nothing deleted*') "asked $($script:IdAsked): $ipOut"
    $ipPair = @((New-IdClaude $ipE), $ipPair[1])
    $ipOut = Invoke-IdTake chatrm $ipE, $ipE
    Check 'one id twice takes its chat once, with no warning' (
        -not (Test-Path -LiteralPath $ipPair[0]) -and ([regex]::Matches($ipOut, '(?m)^\s+deleted ')).Count -eq 1 -and $ipOut -notlike '*no transcript*') $ipOut
    Remove-Item -LiteralPath $ipPair[1] -Force -EA SilentlyContinue

    # a chat that cannot be read - held here with no sharing - still counts:
    # skipped, it left one match, which went unasked
    $ipU = 'abcde900-0000-4000-8000-000000000001'
    $ipPair = @((New-IdClaude $ipU), (New-IdClaude 'abcde900-0000-4000-8000-000000000002'))
    $ipHold = [System.IO.File]::Open($ipPair[0], [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::None)
    try {
        $ipOut = Invoke-IdTake chatrm 'abcde9'
        Check 'part of two chats'' id, one unreadable: that file named, both kept, "nothing deleted"' (
            (Get-IdLeft $ipPair) -eq 2 -and $script:IdAsked -eq 0 -and $ipOut -like '*cannot read*000000000001.jsonl*' -and
            $ipOut -like '*nothing deleted*' -and $ipOut -notlike '*no transcript*') "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"
        $ipOut = Invoke-IdTake chatrm 'abcde9' -Force
        Check 'and -Force takes the one it can read, and names the other' (
            (Test-Path -LiteralPath $ipPair[0]) -and -not (Test-Path -LiteralPath $ipPair[1]) -and $ipOut -like '*cannot read*000000000001.jsonl*') $ipOut
    }
    finally { $ipHold.Dispose() }
    Remove-Item -LiteralPath $ipPair[0] -Force -EA SilentlyContinue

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
    $ipOut = Invoke-IdTake chatarchive 'abcde7'
    Check 'chatarchive of part of two chats'' id, nothing picked: both kept, "nothing archived"' (
        (Get-IdLeft $ipPair) -eq 2 -and $script:IdAsked -eq 1 -and $ipOut -like '*nothing archived*') "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"
    $ipOut = Invoke-IdTake chatarchive 'abcde7' '1'
    Check 'chatarchive: one picked is archived alone' ((Get-IdLeft $ipPair) -eq 1 -and $script:IdAsked -eq 1) "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"
    $ipPair = @((New-IdClaude 'abcde800-0000-4000-8000-000000000001'), (New-IdClaude 'abcde800-0000-4000-8000-000000000002'))
    $ipOut = Invoke-IdTake chatarchive 'abcde8' -Force
    Check 'chatarchive -Force of part of an id archives both' ((Get-IdLeft $ipPair) -eq 0 -and $script:IdAsked -eq 0) "$(Get-IdLeft $ipPair) left, asked $($script:IdAsked): $ipOut"
}
finally {
    Get-ChildItem -LiteralPath (Join-Path $claudeHome 'projects'), (Join-Path $codexHome 'sessions') -Recurse -File -Filter '*abcde?00-*.jsonl' -EA SilentlyContinue | Remove-Item -Force
    $null = chatindex *> $null
}
}
